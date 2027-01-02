#![allow(clippy::disallowed_methods)]
// tests/cluster.rs
//
// Cluster mode, end to end: real `kividb` processes, each in its own working
// directory, talking over real sockets. Processes rather than in-process
// servers because the interesting cases involve a node *dying* — failover,
// rejoining after an outage, restarting as a replica — and a thread cannot be
// killed.
//
// Every node runs with a short `cluster-node-timeout` so failure detection
// and elections finish in a few seconds.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::{Started, confirm, port_is_free};

const NODE_TIMEOUT_MS: u64 = 2000;

// ── Minimal RESP client ───────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum Resp {
    Simple(String),
    Error(String),
    Int(i64),
    Bulk(Vec<u8>),
    Array(Vec<Resp>),
    Map(Vec<(Resp, Resp)>),
    Nil,
}

impl Resp {
    fn text(&self) -> String {
        match self {
            Resp::Simple(s) | Resp::Error(s) => s.clone(),
            Resp::Bulk(b) => String::from_utf8_lossy(b).into_owned(),
            Resp::Int(n) => n.to_string(),
            other => panic!("not text: {other:?}"),
        }
    }
    fn int(&self) -> i64 {
        match self {
            Resp::Int(n) => *n,
            other => panic!("not an integer: {other:?}"),
        }
    }
    fn array(&self) -> &[Resp] {
        match self {
            Resp::Array(v) => v,
            other => panic!("not an array: {other:?}"),
        }
    }
    fn map(&self) -> &[(Resp, Resp)] {
        match self {
            Resp::Map(v) => v,
            other => panic!("not a map: {other:?}"),
        }
    }
    fn is_ok(&self) -> bool {
        matches!(self, Resp::Simple(s) if s == "OK")
    }
    fn err(&self) -> Option<&str> {
        match self {
            Resp::Error(e) => Some(e),
            _ => None,
        }
    }
}

struct Conn {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Conn {
    /// A connection over IPv6 loopback, to a node listening on `::`.
    fn connect_v6(port: u16) -> Self {
        let stream = TcpStream::connect(("::1", port)).expect("connect to [::1]");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }

    fn try_connect(port: u16) -> Option<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .ok()?;
        let reader = BufReader::new(stream.try_clone().ok()?);
        Some(Self { stream, reader })
    }

    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(c) = Self::try_connect(port) {
                return c;
            }
            assert!(
                Instant::now() < deadline,
                "could not connect to node on {port}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn try_cmd(&mut self, args: &[&str]) -> std::io::Result<Resp> {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a.as_bytes());
            buf.extend_from_slice(b"\r\n");
        }
        self.stream.write_all(&buf)?;
        self.read()
    }

    /// A command whose arguments need not be text.
    fn cmd_bytes(&mut self, args: &[&[u8]]) -> Resp {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            buf.extend_from_slice(a);
            buf.extend_from_slice(b"\r\n");
        }
        self.stream.write_all(&buf).unwrap();
        self.read().unwrap()
    }

    fn cmd(&mut self, args: &[&str]) -> Resp {
        self.try_cmd(args)
            .unwrap_or_else(|e| panic!("{args:?} failed: {e}"))
    }

    /// Several commands in one write, so a timeout test can fill an index
    /// without a round trip per document.
    fn pipeline(&mut self, commands: &[Vec<&str>]) -> Vec<Resp> {
        let mut buf = Vec::new();
        for args in commands {
            buf.extend(format!("*{}\r\n", args.len()).into_bytes());
            for a in args {
                buf.extend(format!("${}\r\n", a.len()).as_bytes());
                buf.extend(a.as_bytes());
                buf.extend(b"\r\n");
            }
        }
        self.stream.write_all(&buf).unwrap();
        commands
            .iter()
            .map(|_| self.read().unwrap_or_else(|e| panic!("pipeline: {e}")))
            .collect()
    }

    fn read(&mut self) -> std::io::Result<Resp> {
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        let line = line.trim_end_matches(['\r', '\n']);
        let (kind, rest) = line.split_at(1);
        Ok(match kind {
            "+" => Resp::Simple(rest.to_string()),
            "-" => Resp::Error(rest.to_string()),
            ":" => Resp::Int(rest.parse().unwrap()),
            "$" => {
                let len: i64 = rest.parse().unwrap();
                if len < 0 {
                    Resp::Nil
                } else {
                    let mut data = vec![0u8; len as usize + 2];
                    self.reader.read_exact(&mut data)?;
                    data.truncate(len as usize);
                    Resp::Bulk(data)
                }
            }
            "*" | ">" => {
                let n: i64 = rest.parse().unwrap();
                if n < 0 {
                    Resp::Nil
                } else {
                    let mut items = Vec::with_capacity(n as usize);
                    for _ in 0..n {
                        items.push(self.read()?);
                    }
                    Resp::Array(items)
                }
            }
            "%" => {
                let n: i64 = rest.parse().unwrap();
                let mut pairs = Vec::with_capacity(n.max(0) as usize);
                for _ in 0..n.max(0) {
                    pairs.push((self.read()?, self.read()?));
                }
                Resp::Map(pairs)
            }
            "," => Resp::Simple(rest.to_string()),
            "_" => Resp::Nil,
            other => panic!("unexpected RESP type {other:?} in {line:?}"),
        })
    }
}

// ── Node fixture ──────────────────────────────────────────────────────────────

/// A port whose bus port (`+10000`) is also free — and neither of them one
/// the system hands out to outgoing connections. The wait for a node to come
/// up dials both ports over and over; were either in the ephemeral range, one
/// of those dials could be given the port itself as its own end, connect to
/// itself, and hold the port against the node that is about to bind it.
/// (Linux hands out 32768 and up; Windows 49152 and up.)
fn cluster_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let from = (std::process::id() as u16).wrapping_mul(31);
    loop {
        let step = NEXT.fetch_add(1, Ordering::Relaxed);
        // 10000–19999, so the bus is 20000–29999.
        let port = 10_000 + from.wrapping_add(step) % 10_000;
        let both_free = port_is_free(port) && port_is_free(port + 10_000);
        if both_free {
            return port;
        }
    }
}

struct Node {
    port: u16,
    dir: PathBuf,
    child: Option<Child>,
    extra: Vec<String>,
    /// Environment variables of its process, besides the test's own.
    env: Vec<(String, String)>,
}

impl Node {
    fn start(extra: &[&str]) -> Self {
        Self::start_with_env(extra, &[])
    }

    fn start_with_env(extra: &[&str], env: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap().keep();
        let mut node = Node {
            port: cluster_port(),
            dir,
            child: None,
            extra: extra.iter().map(|s| s.to_string()).collect(),
            env: env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        // A new node is not known to any other yet, so if its port was taken
        // between the pick and the bind (by another test's server), it can
        // be started on another: see `try_spawn`.
        for _ in 0..10 {
            match node.try_spawn() {
                Ok(()) => return node,
                Err(why) => {
                    assert!(why.contains("taken by another process"), "{why}");
                    eprintln!("{why}");
                    node.kill();
                    let _ = std::fs::remove_file(node.dir.join("nodes.conf"));
                    node.port = cluster_port();
                }
            }
        }
        panic!("no port could be had for the node");
    }

    /// Start the node on its port, and wait for it. Panics if another
    /// process has the port: see `try_spawn`.
    fn spawn(&mut self) {
        if let Err(why) = self.try_spawn() {
            panic!("{why}");
        }
    }

    /// Start the node on its port (its own address, in its `nodes.conf` and
    /// in its peers', so a restarted node cannot move to another), and wait
    /// until it is up. `Err` if the node's port is not its own: another
    /// process (a server of another test, started on the port in the gap
    /// between this node's exit and its restart) answers on it, or the node
    /// could not listen. Reading that process as the node would show an empty
    /// or foreign dataset and report a loss that never happened.
    fn try_spawn(&mut self) -> Result<(), String> {
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("node.log"))
            .unwrap();
        // Loopback, unless the test gives an address of its own.
        let bind: &[&str] = if self.extra.iter().any(|a| a == "--bind") {
            &[]
        } else {
            &["--bind", "127.0.0.1"]
        };
        // Started from a config file, if empty, so that `CONFIG REWRITE` has
        // one to write (#442).
        let conf = self.dir.join("kividb.conf");
        if !conf.exists() {
            std::fs::write(&conf, "").unwrap();
        }
        // A test can run another release's binary (`KIVIDB_TEST_NODE_BIN`).
        let bin = self
            .env
            .iter()
            .find(|(k, _)| k == "KIVIDB_TEST_NODE_BIN")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_kividb").to_string());
        // Releases before 1.3 have no `--enable-debug-command` flag.
        let debug: &[&str] = if self.env.iter().any(|(k, _)| k == "KIVIDB_TEST_NODE_BIN") {
            &[]
        } else {
            &["--enable-debug-command", "yes"]
        };
        let child = Command::new(bin)
            .current_dir(&self.dir)
            .args(bind)
            .args(debug)
            .args([
                "--port",
                &self.port.to_string(),
                "--io-model",
                "tokio",
                "--threads",
                "2",
                "--cluster-enabled",
                "yes",
                "--cluster-node-timeout",
                &NODE_TIMEOUT_MS.to_string(),
                "--configfile",
                "kividb.conf",
            ])
            .args(&self.extra)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .expect("could not start kividb");
        self.child = Some(child);
        // Wait for both the client port and the bus. A new node writes its
        // nodes.conf durably before it listens, and on a disk every other
        // test is also syncing to (a container's overlay filesystem, the
        // whole suite at once) that has been seen to take 9 s.
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(status) = self.child.as_mut().unwrap().try_wait().unwrap() {
                let log = self.log();
                return Err(if log.contains("Can't listen on") {
                    format!(
                        "port {} taken by another process during restart: the node could not listen ({status}):\n{log}",
                        self.port
                    )
                } else {
                    format!("the node on {} exited ({status}):\n{log}", self.port)
                });
            }
            let up = TcpStream::connect(("127.0.0.1", self.port)).is_ok()
                && TcpStream::connect(("127.0.0.1", self.port + 10_000)).is_ok();
            if up {
                // Whose is the client port? A node that does not say who it
                // is (INFO refused) is taken for the one started.
                let child = self.child.as_mut().unwrap();
                let own = child.id();
                return match confirm(child, self.port, Duration::from_secs(60)) {
                    Started::Ours => Ok(()),
                    Started::Foreign(pid) => Err(format!(
                        "port {} taken by another process during restart: process {pid} answers on it, not the node started on it (process {own})",
                        self.port
                    )),
                    Started::Exited => Err(format!(
                        "port {} taken by another process during restart, or the node failed to start:\n{}",
                        self.port,
                        self.log()
                    )),
                };
            }
            assert!(
                Instant::now() < deadline,
                "node on {} did not come up:\n{}",
                self.port,
                self.log()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Kill the process outright — no shutdown, no final snapshot.
    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn restart(&mut self) {
        self.kill();
        self.spawn();
    }

    fn conn(&self) -> Conn {
        Conn::connect(self.port)
    }

    fn id(&self) -> String {
        self.conn().cmd(&["CLUSTER", "MYID"]).text()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("node.log")).unwrap_or_default()
    }

    /// One field of `CLUSTER INFO`.
    fn cluster_info(&self, field: &str) -> String {
        info_field(&self.conn().cmd(&["CLUSTER", "INFO"]).text(), field)
            .unwrap_or_else(|| panic!("no {field} in CLUSTER INFO"))
    }

    /// One field of `INFO replication`, if present.
    fn repl_info(&self, field: &str) -> Option<String> {
        info_field(&self.conn().cmd(&["INFO", "replication"]).text(), field)
    }

    /// This node's own row of `CLUSTER NODES`, split on spaces.
    fn my_row(&self) -> Vec<String> {
        let nodes = self.conn().cmd(&["CLUSTER", "NODES"]).text();
        nodes
            .lines()
            .find(|l| l.split(' ').nth(2).is_some_and(|f| f.contains("myself")))
            .unwrap_or_else(|| panic!("no myself row in:\n{nodes}"))
            .split(' ')
            .map(String::from)
            .collect()
    }

    fn is_master(&self) -> bool {
        self.my_row()[2].contains("master")
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.kill();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn info_field(text: &str, field: &str) -> Option<String> {
    text.lines().find_map(|l| {
        l.strip_prefix(field)
            .and_then(|rest| rest.strip_prefix(':'))
            .map(|v| v.trim().to_string())
    })
}

fn wait_until(what: &str, timeout: Duration, mut pred: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out after {timeout:?} waiting for: {what}");
}

/// `args` on `conn`, sent again for as long as the node answers
/// `CLUSTERDOWN`: a node that has just seen another die, or one die and
/// another be promoted, is down for a moment, whatever `cluster_state`
/// said a moment before. The first answer that is anything else is returned.
fn cmd_when_serving(conn: &mut Conn, args: &[&str]) -> Resp {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let reply = conn.cmd(args);
        if !reply.err().is_some_and(|e| e.starts_with("CLUSTERDOWN")) {
            return reply;
        }
        assert!(
            Instant::now() < deadline,
            "{args:?} still answered CLUSTERDOWN after 60 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// CRC16/XMODEM, as used for hash slots.
fn slot_of(key: &str) -> u16 {
    let mut crc: u16 = 0;
    for &b in key.as_bytes() {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc % 16384
}

/// A key (of the form `prefix:N`) that hashes into `range`.
fn key_in(range: std::ops::RangeInclusive<u16>, prefix: &str) -> String {
    (0..100_000)
        .map(|i| format!("{prefix}:{i}"))
        .find(|k| range.contains(&slot_of(k)))
        .expect("a key in the slot range")
}

/// `masters` nodes sharing the slot space evenly, all introduced to each
/// other and agreeing the cluster is up. Returns the nodes and each one's
/// inclusive slot range.
fn form_cluster(masters: usize) -> (Vec<Node>, Vec<(u16, u16)>) {
    form_cluster_with_env(masters, &[])
}

/// [`form_cluster`], each node's process given `env` as well.
fn form_cluster_with_env(masters: usize, env: &[(&str, &str)]) -> (Vec<Node>, Vec<(u16, u16)>) {
    form_cluster_of(
        (0..masters)
            .map(|_| Node::start_with_env(&[], env))
            .collect(),
    )
}

/// [`form_cluster`], of nodes already started: each its share of the slots,
/// in order.
fn form_cluster_of(nodes: Vec<Node>) -> (Vec<Node>, Vec<(u16, u16)>) {
    let masters = nodes.len();
    let per = 16384 / masters;
    let mut ranges = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let start = (i * per) as u16;
        let end = if i == masters - 1 {
            16383
        } else {
            ((i + 1) * per - 1) as u16
        };
        let r = node.conn().cmd(&[
            "CLUSTER",
            "ADDSLOTSRANGE",
            &start.to_string(),
            &end.to_string(),
        ]);
        assert!(r.is_ok(), "ADDSLOTSRANGE: {r:?}");
        ranges.push((start, end));
    }
    for node in &nodes[1..] {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &node.port.to_string()]);
        assert!(r.is_ok(), "MEET: {r:?}");
    }
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), masters);
    (nodes, ranges)
}

/// [`form_cluster`], in the order `redis-cli --cluster create` forms one:
/// each node takes its share of the slots while its config epoch is 0
/// (`ADDSLOTSRANGE`), then an epoch of its own (`SET-CONFIG-EPOCH`: 1 for
/// the first node, 2 for the second, and so on), and only then do the
/// nodes meet. [`form_cluster_of`] gives no node an epoch: the nodes take
/// theirs on the collisions.
fn form_cluster_as_redis_cli_does(masters: usize) -> (Vec<Node>, Vec<(u16, u16)>) {
    let nodes: Vec<Node> = (0..masters).map(|_| Node::start(&[])).collect();
    let per = 16384 / masters;
    let mut ranges = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let start = (i * per) as u16;
        let end = if i == masters - 1 {
            16383
        } else {
            ((i + 1) * per - 1) as u16
        };
        let mut c = node.conn();
        let r = c.cmd(&[
            "CLUSTER",
            "ADDSLOTSRANGE",
            &start.to_string(),
            &end.to_string(),
        ]);
        assert!(r.is_ok(), "ADDSLOTSRANGE: {r:?}");
        let r = c.cmd(&["CLUSTER", "SET-CONFIG-EPOCH", &(i + 1).to_string()]);
        assert!(r.is_ok(), "SET-CONFIG-EPOCH: {r:?}");
        ranges.push((start, end));
    }
    for node in &nodes[1..] {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &node.port.to_string()]);
        assert!(r.is_ok(), "MEET: {r:?}");
    }
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), masters);
    (nodes, ranges)
}

/// Wait until every node in `nodes` knows `known` nodes and reports the
/// cluster as up. On a timeout, says what each node sees.
fn wait_cluster_ok(nodes: &[&Node], known: usize) {
    let converged = || {
        nodes.iter().all(|n| {
            n.cluster_info("cluster_state") == "ok"
                && n.cluster_info("cluster_known_nodes") == known.to_string()
        })
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if converged() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let seen: String = nodes
        .iter()
        .map(|n| {
            let state = n.cluster_info("cluster_state");
            let nodes = n.conn().cmd(&["CLUSTER", "NODES"]).text();
            format!("node {} ({state}):\n{nodes}", n.port)
        })
        .collect();
    panic!("timed out after 30s waiting for: cluster to converge\n{seen}");
}

/// Wait until the config epochs of a cluster formed by [`form_cluster_of`]
/// (every node at 0, each epoch taken on a collision) are settled: every
/// node in `nodes` lists the same nodes, each as a master or a replica
/// alike, and the same config epoch for each master, and no two masters
/// share one. A collision can come no more then: a fresh node that joins as
/// a master at epoch 0 and then becomes a replica (`add_replica`) can still
/// move a master at 0 to a new epoch, unannounced until its next heartbeat.
fn wait_epochs_settled(nodes: &[&Node]) {
    let view = |n: &Node| -> Vec<(String, bool, String)> {
        let mut rows: Vec<(String, bool, String)> = n
            .conn()
            .cmd(&["CLUSTER", "NODES"])
            .text()
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split(' ').collect();
                let master = f.get(2)?.split(',').any(|x| x == "master");
                let epoch = if master {
                    f.get(6)?.to_string()
                } else {
                    String::new()
                };
                Some((f[0].to_string(), master, epoch))
            })
            .collect();
        rows.sort();
        rows
    };
    wait_until(
        "every node to list the same distinct config epochs",
        Duration::from_secs(30),
        || {
            let first = view(nodes[0]);
            let mut epochs: Vec<&String> = first.iter().filter(|r| r.1).map(|r| &r.2).collect();
            let masters = epochs.len();
            epochs.sort();
            epochs.dedup();
            epochs.len() == masters
                && first.len() == nodes.len()
                && nodes[1..].iter().all(|n| view(n) == first)
        },
    );
}

/// Attach a fresh node as a replica of `master` and wait for it to sync.
fn add_replica(cluster: &[Node], master: &Node) -> Node {
    add_replica_with_env(cluster, master, &[])
}

/// [`add_replica`], its process given `env` as well.
fn add_replica_with_env(cluster: &[Node], master: &Node, env: &[(&str, &str)]) -> Node {
    add_replica_with(cluster, master, &[], env)
}

/// [`add_replica`], started with `extra` and its process given `env`.
fn add_replica_with(cluster: &[Node], master: &Node, extra: &[&str], env: &[(&str, &str)]) -> Node {
    let replica = Node::start_with_env(extra, env);
    let r = cluster[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &replica.port.to_string()]);
    assert!(r.is_ok(), "MEET: {r:?}");
    let master_id = master.id();
    wait_until(
        "replica to learn of its master",
        Duration::from_secs(15),
        || {
            // The master's id is also in its other replicas' rows, as their
            // master, so look for the row that starts with it.
            replica
                .conn()
                .cmd(&["CLUSTER", "NODES"])
                .text()
                .lines()
                .any(|l| l.starts_with(&master_id))
        },
    );
    let r = replica.conn().cmd(&["CLUSTER", "REPLICATE", &master_id]);
    assert!(r.is_ok(), "REPLICATE: {r:?}");
    wait_until("replica to sync", Duration::from_secs(20), || {
        replica.repl_info("master_link_status").as_deref() == Some("up")
    });
    // And its master to know it as its replica (from its heartbeats): a test
    // that has the master wait for its replicas counts on it.
    let replica_id = replica.id();
    wait_until(
        "the master to know the replica as its own",
        Duration::from_secs(20),
        || {
            row_of(master, &replica_id)
                .is_some_and(|row| row[2].split(',').any(|f| f == "slave") && row[3] == master_id)
        },
    );
    replica
}

// ── Formation and routing ─────────────────────────────────────────────────────

/// A cluster node serves database 0 alone. Started on a dataset with keys
/// in another, from a snapshot or from its AOF, it refuses to start, as
/// Redis does. It used to load them where no client could reach them, and
/// slot accounting and migration never saw them (#484). The refusal says
/// how to recover, and leaves the data on disk as it was: started again
/// without `cluster-enabled`, the node has every key, in both databases.
#[test]
fn a_cluster_node_refuses_to_start_with_keys_outside_database_0() {
    for aof in [false, true] {
        let dir = tempfile::tempdir().unwrap().keep();
        let persistence: &[&str] = if aof {
            &["--aof", "--appendfsync", "always"]
        } else {
            &[]
        };
        let start_plain = |port: u16| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .current_dir(&dir)
                .args(["--bind", "127.0.0.1", "--port", &port.to_string()])
                .args(persistence)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };
        let port = cluster_port();
        let mut plain = start_plain(port);
        let mut c = Conn::connect(port);
        assert!(c.cmd(&["SET", "in0", "v"]).is_ok());
        assert!(c.cmd(&["SELECT", "1"]).is_ok());
        assert!(c.cmd(&["SET", "in1", "v"]).is_ok());
        if !aof {
            assert!(c.cmd(&["SAVE"]).is_ok());
        }
        drop(c);
        let _ = plain.kill();
        let _ = plain.wait();

        let log = dir.join("cluster.log");
        let mut node = Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(&dir)
            .args(["--bind", "127.0.0.1", "--port", &cluster_port().to_string()])
            .args(["--cluster-enabled", "yes"])
            .args(persistence)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(std::fs::File::create(&log).unwrap()))
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let status = loop {
            if let Some(status) = node.try_wait().unwrap() {
                break Some(status);
            }
            if Instant::now() > deadline {
                let _ = node.kill();
                let _ = node.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let log = std::fs::read_to_string(&log).unwrap_or_default();
        assert!(
            status.is_some_and(|s| !s.success()),
            "aof {aof}: the cluster node started on keys in database 1:\n{log}"
        );
        assert!(
            log.contains("can't have keys in a DB different than DB 0 when in Cluster mode"),
            "aof {aof}: {log}"
        );
        assert!(
            log.contains("start this node once without cluster-enabled"),
            "aof {aof}: the refusal does not say how to recover:\n{log}"
        );

        // Nothing was lost: without cluster-enabled, every key is back.
        let port = cluster_port();
        let mut plain = start_plain(port);
        let mut c = Conn::connect(port);
        wait_until(
            "the plain server to load its data again",
            Duration::from_secs(30),
            || c.cmd(&["GET", "in0"]) == Resp::Bulk(b"v".to_vec()),
        );
        assert!(c.cmd(&["SELECT", "1"]).is_ok());
        assert_eq!(
            c.cmd(&["GET", "in1"]),
            Resp::Bulk(b"v".to_vec()),
            "aof {aof}: the key in database 1 was lost"
        );
        assert_eq!(c.cmd(&["DBSIZE"]), Resp::Int(1), "aof {aof}");
        assert!(c.cmd(&["SELECT", "0"]).is_ok());
        assert_eq!(c.cmd(&["DBSIZE"]), Resp::Int(1), "aof {aof}");
        drop(c);
        let _ = plain.kill();
        let _ = plain.wait();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A cluster node has database 0 alone, and nothing puts a key in another:
/// `MOVE` and `SWAPDB` are refused, and `COPY ... DB n` to any database
/// but 0 is out of range, with Redis 8.10.2's errors. They used to put keys
/// where no client could reach them, and the node would then refuse to
/// start (#484).
#[test]
fn move_swapdb_and_copy_to_another_database_are_refused_in_cluster_mode() {
    let (nodes, _) = form_cluster(1);
    let mut c = nodes[0].conn();
    assert!(c.cmd(&["SET", "{k}a", "v"]).is_ok());
    let refused = |c: &mut Conn, args: &[&str], error: &str| {
        assert_eq!(c.cmd(args), Resp::Error(error.to_string()), "{args:?}");
    };
    for args in [
        &["MOVE", "{k}a", "1"][..],
        &["MOVE", "{k}a", "0"],
        &["MOVE", "{k}missing", "1"],
        &["MOVE", "{k}a", "x"],
    ] {
        refused(&mut c, args, "ERR MOVE is not allowed in cluster mode");
    }
    for args in [
        &["SWAPDB", "0", "1"][..],
        &["SWAPDB", "0", "0"],
        &["SWAPDB", "x", "1"],
    ] {
        refused(&mut c, args, "ERR SWAPDB is not allowed in cluster mode");
    }
    for args in [
        &["COPY", "{k}a", "{k}b", "DB", "1"][..],
        &["COPY", "{k}a", "{k}b", "DB", "15", "REPLACE"],
        &["COPY", "{k}a", "{k}b", "DB", "99"],
        &["COPY", "{k}a", "{k}b", "DB", "-1"],
        &["COPY", "{k}a", "{k}b", "DB", "1", "BOGUS"],
    ] {
        refused(&mut c, args, "ERR DB index is out of range");
    }
    // A key's slot is checked first, as in Redis.
    assert!(
        c.cmd(&["COPY", "{k}a", "{j}b", "DB", "1"])
            .err()
            .is_some_and(|e| e.starts_with("CROSSSLOT")),
    );
    // In database 0 it copies.
    assert_eq!(c.cmd(&["COPY", "{k}a", "{k}b", "DB", "0"]), Resp::Int(1));
    assert_eq!(c.cmd(&["COPY", "{k}a", "{k}c"]), Resp::Int(1));
    // In a transaction, each is refused as it runs.
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["MOVE", "{k}a", "1"]).text(), "QUEUED");
    assert_eq!(c.cmd(&["SWAPDB", "0", "1"]).text(), "QUEUED");
    assert_eq!(c.cmd(&["COPY", "{k}a", "{k}d", "DB", "1"]).text(), "QUEUED");
    assert_eq!(
        c.cmd(&["EXEC"]),
        Resp::Array(vec![
            Resp::Error("ERR MOVE is not allowed in cluster mode".into()),
            Resp::Error("ERR SWAPDB is not allowed in cluster mode".into()),
            Resp::Error("ERR DB index is out of range".into()),
        ])
    );
    // Every key is still in database 0.
    assert_eq!(c.cmd(&["GET", "{k}a"]), Resp::Bulk(b"v".to_vec()));
    assert_eq!(c.cmd(&["DBSIZE"]), Resp::Int(3));
}

/// A cluster replica whose master sends a full sync with keys outside
/// database 0 refuses it before it touches its own dataset, and says why
/// and what to do. The master here is one that let `MOVE` put a key in
/// database 1, as KiviDB did before #484 (`KIVIDB_TEST_FAILPOINTS`).
#[test]
fn a_cluster_replica_refuses_a_full_sync_with_keys_outside_database_0() {
    let (nodes, _) = form_cluster_with_env(1, &[("KIVIDB_TEST_FAILPOINTS", "cluster-move")]);
    let master = &nodes[0];
    let mut m = master.conn();
    assert!(m.cmd(&["SET", "{k}kept", "v"]).is_ok());
    assert!(m.cmd(&["SET", "{k}moved", "v"]).is_ok());
    assert_eq!(m.cmd(&["MOVE", "{k}moved", "1"]), Resp::Int(1));

    // A node with keys of its own, and no slots, to be the replica: the
    // refusal must leave its keys where they are.
    let replica = Node::start(&[]);
    let mut r = replica.conn();
    assert!(r.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]).is_ok());
    wait_cluster_ok(&[&replica], 1);
    for key in ["{r}1", "{r}2", "{r}3"] {
        assert!(r.cmd(&["SET", key, "local"]).is_ok());
    }
    assert!(r.cmd(&["CLUSTER", "DELSLOTSRANGE", "0", "16383"]).is_ok());
    assert_eq!(r.cmd(&["DBSIZE"]), Resp::Int(3));

    let meet = m.cmd(&["CLUSTER", "MEET", "127.0.0.1", &replica.port.to_string()]);
    assert!(meet.is_ok(), "MEET: {meet:?}");
    let master_id = master.id();
    wait_until(
        "replica to learn of its master",
        Duration::from_secs(15),
        || {
            r.cmd(&["CLUSTER", "NODES"])
                .text()
                .lines()
                .any(|l| l.starts_with(&master_id))
        },
    );
    let rep = r.cmd(&["CLUSTER", "REPLICATE", &master_id]);
    assert!(rep.is_ok(), "REPLICATE: {rep:?}");
    wait_until(
        "the replica to refuse the full sync",
        Duration::from_secs(30),
        || {
            replica
                .repl_info("replica_last_sync_refusal")
                .is_some_and(|why| {
                    why.contains("can't have keys in a DB different than DB 0 when in Cluster mode")
                })
        },
    );
    let why = replica.repl_info("replica_last_sync_refusal").unwrap();
    assert!(
        why.contains("Move them into database 0 on the master"),
        "the refusal does not say what to do: {why}"
    );
    assert_ne!(
        replica.repl_info("master_link_status").as_deref(),
        Some("up")
    );
    // Its own keys are untouched, and none of the master's came in.
    assert_eq!(r.cmd(&["DBSIZE"]), Resp::Int(3), "{}", replica.log());
}

/// `cluster-port` sets the port the bus listens on, from a config file (as
/// LiteLLM's tests start a node) or the command line, in place of `port` +
/// 10000; `CONFIG GET` and `CLUSTER NODES` say it. A config file with it
/// was refused, and the node did not start. And the node says in its log
/// when the cluster's state changes, as Redis does: a test waits for
/// `Cluster state changed: ok` (#430).
#[test]
fn cluster_port_sets_the_bus_port() {
    let dir = tempfile::tempdir().unwrap().keep();
    let port = cluster_port();
    // A port of its own, not `port` + 10000, and outside 10000-29999, where
    // the other tests' nodes and their buses are: `port + 1` was often the
    // next node's port, which then could not start. Below Linux's ephemeral
    // range (32768 and up), so no client's own port can take it.
    let bus = (30_000 + port % 2_000..32_768)
        .find(|p| port_is_free(*p))
        .unwrap();
    let conf = [
        "bind 127.0.0.1".to_string(),
        format!("port {port}"),
        format!("cluster-port {bus}"),
        "cluster-enabled yes".to_string(),
        "cluster-config-file nodes.conf".to_string(),
        "appendonly no".to_string(),
    ];
    std::fs::write(dir.join("kividb.conf"), conf.join("\n")).unwrap();
    let log = dir.join("node.log");
    let mut node = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(&dir)
        .args(["--configfile", "kividb.conf"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(std::fs::File::create(&log).unwrap()))
        .spawn()
        .unwrap();
    let read_log = || std::fs::read_to_string(&log).unwrap_or_default();
    let deadline = Instant::now() + Duration::from_secs(30);
    while TcpStream::connect(("127.0.0.1", bus)).is_err() {
        assert!(
            node.try_wait().unwrap().is_none(),
            "the node exited:\n{}",
            read_log()
        );
        assert!(
            Instant::now() < deadline,
            "no bus on {bus}:\n{}",
            read_log()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        TcpStream::connect(("127.0.0.1", port + 10_000)).is_err(),
        "a bus on port + 10000 too"
    );
    let mut c = Conn::connect(port);
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "cluster-port"]),
        Resp::Array(vec![
            Resp::Bulk(b"cluster-port".to_vec()),
            Resp::Bulk(bus.to_string().into_bytes()),
        ])
    );
    let nodes = c.cmd(&["CLUSTER", "NODES"]).text();
    assert!(
        nodes.contains(&format!(":{port}@{bus}")),
        "CLUSTER NODES: {nodes}"
    );
    assert!(!read_log().contains("Cluster state changed: ok"));
    assert!(c.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]).is_ok());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !read_log().contains("Cluster state changed: ok") {
        assert!(
            Instant::now() < deadline,
            "no state change in:\n{}",
            read_log()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = node.kill();
    let _ = node.wait();
}

#[test]
fn cluster_forms_and_routes_by_slot() {
    let (nodes, ranges) = form_cluster(3);

    for node in &nodes {
        assert_eq!(node.cluster_info("cluster_slots_assigned"), "16384");
        assert_eq!(node.cluster_info("cluster_slots_ok"), "16384");
        assert_eq!(node.cluster_info("cluster_slots_fail"), "0");
        assert_eq!(node.cluster_info("cluster_size"), "3");
        // As Redis: INFO has a Cluster section, in the default sections
        // and on its own; redis-cli --cluster refuses a node without it.
        for info in [
            node.conn().cmd(&["INFO", "cluster"]).text(),
            node.conn().cmd(&["INFO"]).text(),
        ] {
            assert!(info.contains("# Cluster\r\n"), "{info}");
            assert_eq!(info_field(&info, "cluster_enabled").as_deref(), Some("1"));
        }
    }

    // A key owned by node 1, asked of node 0, is redirected to node 1 — by
    // address, so the client can follow it.
    let key = key_in(ranges[1].0..=ranges[1].1, "k");
    let reply = nodes[0].conn().cmd(&["SET", &key, "v"]);
    let moved = reply.err().expect("a redirect");
    assert_eq!(
        moved,
        format!("MOVED {} 127.0.0.1:{}", slot_of(&key), nodes[1].port)
    );
    assert!(nodes[1].conn().cmd(&["SET", &key, "v"]).is_ok());
    assert_eq!(nodes[1].conn().cmd(&["GET", &key]).text(), "v");

    // Keys in different slots cannot share a command.
    let other = key_in(ranges[0].0..=ranges[0].1, "k");
    let reply = nodes[1].conn().cmd(&["MGET", &key, &other]);
    assert!(reply.err().is_some_and(|e| e.starts_with("CROSSSLOT")));
    // So cannot the two keys of a sorted-set move.
    for cmd in [
        vec!["ZMOVE", &key, &other, "MIN"],
        vec!["BZMOVE", &key, &other, "MIN", "0"],
        vec!["ZMOVEMEMBER", &key, &other, "MEMBERS", "1", "m"],
    ] {
        let reply = nodes[1].conn().cmd(&cmd);
        assert!(
            reply.err().is_some_and(|e| e.starts_with("CROSSSLOT")),
            "{cmd:?}"
        );
    }

    // SELECT has nothing to select in a cluster.
    let reply = nodes[0].conn().cmd(&["SELECT", "1"]);
    assert!(reply.err().is_some());
    assert!(nodes[0].conn().cmd(&["SELECT", "0"]).is_ok());
}

/// Commands whose key is not the first argument, and commands the routing
/// table did not know, were routed by the wrong argument or not at all.
#[test]
fn routing_uses_the_real_key_positions() {
    let (nodes, ranges) = form_cluster(2);
    let key = key_in(ranges[1].0..=ranges[1].1, "q");
    let owner = &nodes[1];
    let stranger = &nodes[0];

    let moved = |reply: Resp| reply.err().is_some_and(|e| e.starts_with("MOVED"));

    // Served by the owner...
    assert_eq!(owner.conn().cmd(&["RPUSH", &key, "a", "b", "c"]).int(), 3);
    let popped = owner.conn().cmd(&["LMPOP", "1", &key, "LEFT"]);
    assert_eq!(popped.array()[0].text(), key);
    // ...and redirected by anyone else, whatever the first argument is.
    assert!(moved(stranger.conn().cmd(&["LMPOP", "1", &key, "LEFT"])));
    assert!(moved(stranger.conn().cmd(&["OBJECT", "ENCODING", &key])));
    assert!(moved(stranger.conn().cmd(&["DELEX", &key])));
    assert!(moved(
        stranger.conn().cmd(&["MSETEX", "1", &key, "v", "EX", "10"])
    ));
    assert!(moved(stranger.conn().cmd(&[
        "ZREMRANGEBYSCORE",
        &key,
        "0",
        "1"
    ])));
    assert!(moved(stranger.conn().cmd(&["EVAL", "return 1", "1", &key])));

    let stream = key_in(ranges[1].0..=ranges[1].1, "stream");
    assert!(moved(
        stranger
            .conn()
            .cmd(&["XGROUP", "CREATE", &stream, "g", "$", "MKSTREAM"])
    ));
    assert!(
        owner
            .conn()
            .cmd(&["XGROUP", "CREATE", &stream, "g", "$", "MKSTREAM"])
            .is_ok()
    );
}

/// A script may use only the keys this node serves, and, unless it is
/// flagged `allow-cross-slot-keys`, only those in its own slot: one that
/// wrote a key of another node's slot left it here, where no client would
/// find it (#153).
#[cfg(feature = "lua")]
#[test]
fn a_script_uses_only_keys_this_node_serves() {
    let (nodes, ranges) = form_cluster(2);
    let here = &nodes[0];
    let mine = key_in(ranges[0].0..=ranges[0].1, "mine");
    let also_mine = (0..100_000)
        .map(|i| format!("also:{i}"))
        .find(|k| (ranges[0].0..=ranges[0].1).contains(&slot_of(k)) && slot_of(k) != slot_of(&mine))
        .expect("another key of node 0");
    let theirs = key_in(ranges[1].0..=ranges[1].1, "theirs");
    let write = |key: &str| format!("return redis.call('SET', '{key}', 'v')");
    let non_local = |reply: &Resp| {
        reply.err().is_some_and(|e| {
            e.contains("Script attempted to access a non local key in a cluster node")
        })
    };
    let same_slot = |reply: &Resp| {
        reply.err().is_some_and(|e| {
            e.contains("Script attempted to access keys that do not hash to the same slot")
        })
    };

    // Its own slot: fine, declared or not.
    assert!(
        here.conn()
            .cmd(&["EVAL", &write(&mine), "1", &mine])
            .is_ok()
    );
    assert!(here.conn().cmd(&["EVAL", &write(&mine), "0"]).is_ok());

    // Another node's key, with keys of its own or none: refused, and not stored.
    let r = here.conn().cmd(&["EVAL", &write(&theirs), "1", &mine]);
    assert!(same_slot(&r), "{r:?}");
    let r = here.conn().cmd(&["EVAL", &write(&theirs), "0"]);
    assert!(non_local(&r), "{r:?}");
    let slot = slot_of(&theirs).to_string();
    assert_eq!(
        here.conn()
            .cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot])
            .int(),
        0
    );

    // A key of this node in another slot: refused, unless the script says it
    // may; another node's key is refused all the same.
    let r = here.conn().cmd(&["EVAL", &write(&also_mine), "1", &mine]);
    assert!(same_slot(&r), "{r:?}");
    let flagged = |body: String| format!("#!lua flags=allow-cross-slot-keys\n{body}");
    assert!(
        here.conn()
            .cmd(&["EVAL", &flagged(write(&also_mine)), "1", &mine])
            .is_ok()
    );
    let r = here
        .conn()
        .cmd(&["EVAL", &flagged(write(&theirs)), "1", &mine]);
    assert!(non_local(&r), "{r:?}");

    // A script with no keys takes the slot of the first one it uses.
    let two =
        format!("redis.call('SET', '{mine}', 'v') return redis.call('SET', '{also_mine}', 'v')");
    let r = here.conn().cmd(&["EVAL", &two, "0"]);
    assert!(same_slot(&r), "{r:?}");

    // A function is held to the same, by its flags.
    let library = format!(
        "#!lua name=lib\n\
         redis.register_function('strict', function(keys) return redis.call('SET', '{theirs}', 'v') end)\n\
         redis.register_function{{function_name='loose', callback=function(keys) return redis.call('SET', '{also_mine}', 'v') end, flags={{'allow-cross-slot-keys'}}}}"
    );
    assert_eq!(
        here.conn().cmd(&["FUNCTION", "LOAD", &library]).text(),
        "lib"
    );
    let r = here.conn().cmd(&["FCALL", "strict", "1", &mine]);
    assert!(same_slot(&r), "{r:?}");
    assert!(here.conn().cmd(&["FCALL", "loose", "1", &mine]).is_ok());
}

/// A script that runs alone, sent with `ASKING` for a key of a slot this
/// node imports, while a script runs beside others here: it waits for that
/// script, asleep, and then runs here, as `ASKING` says, rather than being
/// sent to the slot's owner. On both I/O loops.
#[cfg(feature = "lua")]
fn asking_script_waits_for_scripts_beside(io: &str) {
    let start = || {
        Node::start_with_env(
            &["--io-model", io, "--threads", "4"],
            &[("KIVIDB_TEST_KEEP_FAST_SCRIPTS", "1")],
        )
    };
    let (nodes, ranges) = form_cluster_of(vec![start(), start()]);
    let (a, b) = (&nodes[0], &nodes[1]);
    let imported = key_in(ranges[0].0..=ranges[0].1, "imported");
    let slot = slot_of(&imported).to_string();
    let r = b
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &a.id()]);
    assert!(r.is_ok(), "{r:?}");
    // Counts to ARGV[1], then writes its key: beside others, as it keeps to it.
    let counts = "local n = 0 for i = 1, tonumber(ARGV[1]) do n = n + 1 end \
                  redis.call('SET', KEYS[1], n) return n";
    let long_key = key_in(ranges[1].0..=ranges[1].1, "long");
    let mut c = b.conn();
    let sha = c.cmd(&["SCRIPT", "LOAD", counts]).text();
    for _ in 0..4 {
        assert_eq!(c.cmd(&["EVALSHA", &sha, "1", &long_key, "1"]), Resp::Int(1));
    }
    let port = b.port;
    let long = {
        let (sha, key) = (sha.clone(), long_key.clone());
        std::thread::spawn(move || {
            Conn::connect(port).cmd(&["EVALSHA", &sha, "1", &key, "100000000000"])
        })
    };
    std::thread::sleep(Duration::from_millis(300));
    // A connection on a worker the long script leaves free: the first of
    // several to answer.
    let (tx, rx) = std::sync::mpsc::channel();
    for _ in 0..16 {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut s = Conn::connect(port);
            if s.cmd(&["PING"]) == Resp::Simple("PONG".into()) {
                let _ = tx.send(s);
            }
        });
    }
    let mut asker = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("a connection answered");
    assert_eq!(asker.cmd(&["ASKING"]), Resp::Simple("OK".into()));
    // Runs alone: its key is not one it names as `KEYS[n]` where it uses it.
    let alone = "local k = KEYS[1] redis.call('SET', k, ARGV[1]) return 1";
    let sent = {
        let imported = imported.clone();
        std::thread::spawn(move || {
            let reply = asker.cmd(&["EVAL", alone, "1", &imported, "here"]);
            (reply, Instant::now())
        })
    };
    std::thread::sleep(Duration::from_millis(300));
    let killed_at = Instant::now();
    let mut killed = false;
    for _ in 0..64 {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Conn::connect(port).cmd(&["SCRIPT", "KILL"]));
        });
        if rx.recv_timeout(Duration::from_millis(500)) == Ok(Resp::Simple("OK".into())) {
            killed = true;
            break;
        }
    }
    assert!(killed, "{io}: SCRIPT KILL never answered OK");
    let reply = long.join().unwrap();
    assert!(
        reply.err().is_some_and(|e| e.contains("killed")),
        "{reply:?}"
    );
    let (reply, at) = sent.join().unwrap();
    assert_eq!(
        reply,
        Resp::Int(1),
        "{io}: ASKING was not kept for the script"
    );
    assert!(
        at >= killed_at,
        "{io}: the script did not wait for the long one"
    );
    let mut check = b.conn();
    assert_eq!(check.cmd(&["ASKING"]), Resp::Simple("OK".into()));
    assert_eq!(check.cmd(&["GET", &imported]), Resp::Bulk(b"here".to_vec()));
}

#[cfg(feature = "lua")]
#[test]
fn an_asking_script_runs_here_after_waiting_for_scripts_beside() {
    asking_script_waits_for_scripts_beside("tokio");
}

#[cfg(feature = "lua")]
#[test]
fn an_asking_script_runs_here_after_waiting_for_scripts_beside_uring() {
    asking_script_waits_for_scripts_beside("uring");
}

/// A script whose `KEYS` carry several hash tags (#871): on a cluster node,
/// tags of different slots are refused with `CROSSSLOT` before the script
/// runs, as any command's keys are; tags of one slot are let through, run
/// beside others once the script has been seen to be quick, and hold the
/// script to them.
#[cfg(feature = "lua")]
#[test]
fn a_script_of_several_tags_runs_when_they_share_a_slot() {
    let (nodes, ranges) = form_cluster(2);
    let here = &nodes[0];
    let mine = ranges[0].0..=ranges[0].1;
    // Two tags of one slot of this node, and a third of another slot here.
    let mut seen = std::collections::HashMap::new();
    let (a, b) = (0..1_000_000)
        .map(|i| format!("t{i}"))
        .filter(|tag| mine.contains(&slot_of(tag)))
        .find_map(|tag| {
            seen.insert(slot_of(&tag), tag.clone())
                .map(|earlier| (earlier, tag))
        })
        .expect("two tags of one slot");
    let c = (0..100_000)
        .map(|i| format!("u{i}"))
        .find(|tag| mine.contains(&slot_of(tag)) && slot_of(tag) != slot_of(&a))
        .unwrap();
    let (ka, kb, kc) = (
        format!("{{{a}}}:k"),
        format!("{{{b}}}:k"),
        format!("{{{c}}}:k"),
    );
    const BOTH: &str = "redis.call('SET', KEYS[1], ARGV[1]) redis.call('SET', KEYS[2], ARGV[1]) \
                        return redis.call('GET', ARGV[2])";
    let mut conn = here.conn();
    for run in 0..6 {
        let r = conn.cmd(&["EVAL", BOTH, "2", &ka, &kc, "v", &ka]);
        assert!(
            r.err().is_some_and(|e| e.starts_with("CROSSSLOT")),
            "run {run}: {r:?}"
        );
        assert_eq!(conn.cmd(&["EXISTS", &kc]).int(), 0, "run {run}");
        let derived = format!("{{{b}}}:derived");
        assert!(conn.cmd(&["SET", &derived, "d"]).is_ok());
        let r = conn.cmd(&["EVAL", BOTH, "2", &ka, &kb, "v", &derived]);
        assert_eq!(r, Resp::Bulk(b"d".to_vec()), "run {run}");
        let r = conn.cmd(&["EVAL", BOTH, "2", &ka, &kb, "v", "plain"]);
        assert!(
            r.err().is_some_and(|e| e.contains("outside the hash tags")),
            "run {run}: a key outside its tags was read: {r:?}"
        );
    }
    assert_eq!(conn.cmd(&["GET", &kb]), Resp::Bulk(b"v".to_vec()));
}

/// Six masters, introduced only to the first: each has to learn of the other
/// four through gossip. (They did not, where the clock was coarse: gossip
/// kept mentioning the same three nodes.)
#[test]
fn a_cluster_forms_when_only_one_node_is_introduced_to_the_rest() {
    let (nodes, _) = form_cluster(6);
    let ids: Vec<String> = nodes.iter().map(|n| n.id()).collect();
    for node in &nodes {
        let table = node.conn().cmd(&["CLUSTER", "NODES"]).text();
        for id in &ids {
            assert!(
                table.contains(id.as_str()),
                "{} does not know {id}",
                node.id()
            );
        }
        assert_eq!(node.cluster_info("cluster_size"), "6");
    }
    // And every node routes to every other.
    let mut c = nodes[5].conn();
    let key = key_in(0..=100, "far");
    let reply = c.cmd(&["SET", &key, "v"]);
    assert_eq!(
        reply.err().expect("a redirect"),
        format!("MOVED {} 127.0.0.1:{}", slot_of(&key), nodes[0].port)
    );
}

/// `COMMAND` tells a client where each command's keys are. redis-py's cluster
/// client routes by nothing else: with an empty reply it could not send a
/// single command.
#[test]
fn command_describes_where_each_commands_keys_are() {
    let node = Node::start(&[]);
    let mut c = node.conn();

    // [name, arity, flags, first-key, last-key, key-step, categories, …]
    let describe = |c: &mut Conn, name: &str| -> (String, Vec<String>, [i64; 3]) {
        let reply = c.cmd(&["COMMAND", "INFO", name]);
        let entry = reply.array()[0].array().to_vec();
        assert_eq!(entry.len(), 10, "{name}: {entry:?}");
        let flags = entry[2].array().iter().map(|f| f.text()).collect();
        (
            entry[0].text(),
            flags,
            [entry[3].int(), entry[4].int(), entry[5].int()],
        )
    };
    let has = |flags: &[String], flag: &str| flags.iter().any(|f| f == flag);

    let (name, flags, keys) = describe(&mut c, "get");
    assert_eq!((name.as_str(), keys), ("get", [1, 1, 1]));
    assert!(
        has(&flags, "readonly") && !has(&flags, "write"),
        "{flags:?}"
    );
    let (_, flags, keys) = describe(&mut c, "SET");
    assert_eq!(keys, [1, 1, 1]);
    assert!(has(&flags, "write"), "{flags:?}");
    assert_eq!(describe(&mut c, "MGET").2, [1, -1, 1]);
    assert_eq!(describe(&mut c, "RENAME").2, [1, 2, 1]);
    assert_eq!(describe(&mut c, "PING").2, [0, 0, 0]);
    // Applied to an invocation, the numbers give the keys: MSET k1 v1 k2 v2.
    let [first, last, step] = describe(&mut c, "MSET").2;
    let last = 5 + last;
    let keys: Vec<i64> = (first..=last).step_by(step as usize).collect();
    assert_eq!(keys, [1, 3]);
    // Keys that follow a count or an option cannot be described that way: the
    // flag sends the client to COMMAND GETKEYS, which can.
    for movable in ["EVAL", "ZUNIONSTORE", "XREAD", "LMPOP", "SORT"] {
        let (_, flags, _) = describe(&mut c, movable);
        assert!(has(&flags, "movablekeys"), "{movable}: {flags:?}");
    }
    let keys = c.cmd(&["COMMAND", "GETKEYS", "ZUNIONSTORE", "dst", "2", "a", "b"]);
    let keys: Vec<String> = keys.array().iter().map(|k| k.text()).collect();
    assert_eq!(keys, ["dst", "a", "b"]);
    assert!(has(&describe(&mut c, "PUBLISH").1, "pubsub"));
    assert!(has(&describe(&mut c, "BLPOP").1, "blocking"));

    // The whole table, and names that are not commands.
    let all = c.cmd(&["COMMAND"]);
    let count = c.cmd(&["COMMAND", "COUNT"]).int();
    assert_eq!(all.array().len() as i64, count);
    assert!(count > 300, "{count}");
    assert_eq!(c.cmd(&["COMMAND", "INFO"]).array().len() as i64, count);
    let mixed = c.cmd(&["COMMAND", "INFO", "get", "nosuchcommand"]);
    assert_eq!(mixed.array().len(), 2);
    assert_eq!(mixed.array()[1], Resp::Nil);
    // Listed with no command behind it, and not Redis's (#126).
    let gone = c.cmd(&["COMMAND", "INFO", "geodelbymember"]);
    assert_eq!(gone.array(), [Resp::Nil]);
}

/// A transaction is routed command by command as it is queued. One that
/// names another node's slot is refused there and then, and EXEC runs
/// nothing — not the commands that were fine, and not on the wrong node.
#[test]
fn a_transaction_is_routed_when_it_is_queued() {
    let (nodes, ranges) = form_cluster(2);
    let mine = key_in(ranges[0].0..=ranges[0].1, "mine");
    let also_mine = (0..100_000)
        .map(|i| format!("also:{i}"))
        .find(|k| slot_of(k) <= ranges[0].1 && slot_of(k) != slot_of(&mine))
        .unwrap();
    let theirs = key_in(ranges[1].0..=ranges[1].1, "theirs");
    let mut c = nodes[0].conn();

    // A command for the other node: refused at once, and EXEC aborts.
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["SET", &mine, "1"]).text(), "QUEUED");
    let refused = c.cmd(&["SET", &theirs, "1"]);
    assert_eq!(
        refused.err().expect("a redirect"),
        format!("MOVED {} 127.0.0.1:{}", slot_of(&theirs), nodes[1].port)
    );
    let exec = c.cmd(&["EXEC"]);
    assert!(
        exec.err().is_some_and(|e| e.starts_with("EXECABORT")),
        "{exec:?}"
    );
    assert_eq!(c.cmd(&["EXISTS", &mine]).int(), 0, "nothing may have run");
    assert_eq!(nodes[0].conn().cmd(&["DBSIZE"]).int(), 0);
    assert_eq!(nodes[1].conn().cmd(&["DBSIZE"]).int(), 0);

    // The connection is out of the transaction and usable.
    assert!(c.cmd(&["SET", &mine, "plain"]).is_ok());

    // Keys in one slot: the transaction runs.
    let tagged = format!("{{{mine}}}:other");
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["SET", &mine, "2"]).text(), "QUEUED");
    assert_eq!(c.cmd(&["SET", &tagged, "3"]).text(), "QUEUED");
    assert_eq!(c.cmd(&["PING"]).text(), "QUEUED");
    assert_eq!(c.cmd(&["EXEC"]).array().len(), 3);
    assert_eq!(c.cmd(&["GET", &tagged]).text(), "3");

    // Two slots, both served here: each command is fine on its own, the
    // transaction as a whole is not.
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["SET", &mine, "4"]).text(), "QUEUED");
    assert_eq!(c.cmd(&["SET", &also_mine, "4"]).text(), "QUEUED");
    let exec = c.cmd(&["EXEC"]);
    assert!(
        exec.err().is_some_and(|e| e.starts_with("CROSSSLOT")),
        "{exec:?}"
    );
    assert_eq!(c.cmd(&["GET", &mine]).text(), "2");
    assert_eq!(c.cmd(&["EXISTS", &also_mine]).int(), 0);

    // A cross-slot command is refused when queued, like any other error.
    assert!(c.cmd(&["MULTI"]).is_ok());
    let cross = c.cmd(&["MSET", &mine, "5", &also_mine, "5"]);
    assert!(
        cross.err().is_some_and(|e| e.starts_with("CROSSSLOT")),
        "{cross:?}"
    );
    assert!(c.cmd(&["DISCARD"]).is_ok());
    // DISCARD clears the abort: the next transaction starts clean.
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["INCR", &also_mine]).text(), "QUEUED");
    assert_eq!(c.cmd(&["EXEC"]).array()[0].int(), 1);
}

// ── Replication inside a cluster ──────────────────────────────────────────────

#[test]
fn replica_follows_its_master_and_serves_reads_after_readonly() {
    let (nodes, ranges) = form_cluster(2);
    let master = &nodes[0];
    let key = key_in(ranges[0].0..=ranges[0].1, "r");
    assert!(master.conn().cmd(&["SET", &key, "v"]).is_ok());

    let replica = add_replica(&nodes, master);
    let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
    wait_cluster_ok(&all, 3);
    assert_eq!(replica.repl_info("role").as_deref(), Some("slave"));
    assert!(!replica.is_master());

    // Replicas do not count toward the cluster's size.
    assert_eq!(master.cluster_info("cluster_size"), "2");

    // An array with a `CLUSTER NODES` line per replica, as in Redis; it was
    // one string (#138). A master without replicas has an empty one.
    let replicas = master.conn().cmd(&["CLUSTER", "REPLICAS", &master.id()]);
    assert_eq!(replicas.array().len(), 1, "{replicas:?}");
    let line = replicas.array()[0].text();
    assert!(
        line.starts_with(&replica.id()) && !line.ends_with('\n'),
        "{line:?}"
    );
    let none = master.conn().cmd(&["CLUSTER", "SLAVES", &nodes[1].id()]);
    assert!(none.array().is_empty(), "{none:?}");

    // Busiest slot first by default, as in Redis; it was the emptiest (#139).
    let stats = master.conn().cmd(&[
        "CLUSTER",
        "SLOT-STATS",
        "ORDERBY",
        "key-count",
        "LIMIT",
        "1",
    ]);
    let top = &stats.array()[0].array();
    assert_eq!(top[0].int(), slot_of(&key) as i64, "{stats:?}");

    // Without READONLY, the replica redirects to its master.
    let mut c = replica.conn();
    let reply = c.cmd(&["GET", &key]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
    // With it, it serves the read itself...
    assert!(c.cmd(&["READONLY"]).is_ok());
    assert_eq!(c.cmd(&["GET", &key]).text(), "v");
    // ...but never a write.
    let reply = c.cmd(&["SET", &key, "x"]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
    // READWRITE turns it back off.
    assert!(c.cmd(&["READWRITE"]).is_ok());
    assert!(c.cmd(&["GET", &key]).err().is_some());

    // REPLICAOF would change the topology behind the cluster's back.
    let reply = replica.conn().cmd(&["REPLICAOF", "NO", "ONE"]);
    assert!(reply.err().is_some_and(|e| e.contains("cluster mode")));
}

/// A cluster replica that restarts resumes following its master. On the
/// default I/O model this used to panic at startup.
#[test]
fn cluster_replica_survives_a_restart() {
    let (nodes, ranges) = form_cluster(2);
    let master = &nodes[0];
    let mut replica = add_replica(&nodes, master);
    let key = key_in(ranges[0].0..=ranges[0].1, "s");

    replica.restart();
    wait_until(
        "replica to resync after restart",
        Duration::from_secs(20),
        || replica.repl_info("master_link_status").as_deref() == Some("up"),
    );
    assert!(!replica.is_master());

    assert!(master.conn().cmd(&["SET", &key, "after-restart"]).is_ok());
    let mut c = replica.conn();
    assert!(c.cmd(&["READONLY"]).is_ok());
    wait_until(
        "the write to reach the restarted replica",
        Duration::from_secs(10),
        || matches!(c.cmd(&["GET", &key]), Resp::Bulk(v) if v == b"after-restart"),
    );
}

/// The whole cluster stopped and started again, after longer than the node
/// timeout: nobody is failed and nobody fails over. The last-heard times in
/// nodes.conf are from before the stop; a node used to judge its peers by
/// them, suspect every one of them at once, and with the others doing the
/// same, fail a master that was only starting up. Its replica then took
/// over, and the old master rejoined as a replica and resynced in full.
#[test]
fn a_cluster_restarted_whole_does_not_fail_anyone_over() {
    let (mut nodes, _) = form_cluster(3);
    let replica = add_replica(&nodes, &nodes[0]);
    nodes.push(replica);
    // Killed only once every node has saved the replica, as a replica of
    // node 0, to its nodes.conf. A node saves it on a thread of its own,
    // some time after it learns it (the other masters, by gossip, up to a
    // heartbeat later); killed before that, on a busy machine, the masters
    // came back without the replica, would not hear from a node they did
    // not know, and the cluster never converged on 4 nodes. A node does
    // not join by announcing itself: it would have to be met again.
    let master_id = nodes[0].id();
    let replica_id = nodes[3].id();
    for node in &nodes {
        let conf = node.dir.join("nodes.conf");
        wait_until(
            "every node to save the replica to its nodes.conf",
            Duration::from_secs(15),
            || {
                std::fs::read_to_string(&conf)
                    .unwrap_or_default()
                    .lines()
                    .any(|l| {
                        let f: Vec<&str> = l.split(' ').collect();
                        f.len() > 3
                            && f[0] == replica_id
                            && f[2].contains("slave")
                            && f[3] == master_id
                    })
            },
        );
    }
    for node in &mut nodes {
        node.kill();
    }
    std::thread::sleep(Duration::from_millis(NODE_TIMEOUT_MS + 1000));
    // The replica first: it is the one that would run for election.
    for node in nodes.iter_mut().rev() {
        node.spawn();
    }
    let all: Vec<&Node> = nodes.iter().collect();
    wait_cluster_ok(&all, 4);
    // Long enough for a wrong verdict to be reached and acted on.
    std::thread::sleep(Duration::from_millis(3 * NODE_TIMEOUT_MS));
    for node in &nodes {
        let log = node.log();
        assert!(!log.contains("marked FAIL"), "{log}");
        let row = node.my_row();
        assert!(!row[2].contains("fail"), "{row:?}");
    }
    assert!(nodes[0].is_master() && !nodes[3].is_master());
}

// ── Membership across a restart of the whole cluster (#808) ─────────────────

/// How a test stops a node: SIGKILL, or SIGTERM and its shutdown.
#[derive(Clone, Copy, Debug)]
enum Stop {
    Kill,
    /// SIGTERM; on Windows, which has none, a kill.
    Term,
}

/// Stop every node in `nodes` at once, as `how` says, and wait for each to
/// exit.
fn stop_all(nodes: &mut [Node], how: Stop) {
    let mut children: Vec<Child> = nodes.iter_mut().filter_map(|n| n.child.take()).collect();
    for child in &mut children {
        match how {
            Stop::Kill => {
                let _ = child.kill();
            }
            #[cfg(unix)]
            Stop::Term => unsafe {
                libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
            },
            #[cfg(not(unix))]
            Stop::Term => {
                let _ = child.kill();
            }
        }
    }
    for mut child in children {
        let _ = child.wait();
    }
}

/// `node`'s row for `id` in its `CLUSTER NODES`, split on spaces.
fn row_of(node: &Node, id: &str) -> Option<Vec<String>> {
    node.conn()
        .cmd(&["CLUSTER", "NODES"])
        .text()
        .lines()
        .find(|l| l.starts_with(id))
        .map(|l| l.split(' ').map(String::from).collect())
}

/// Whether `node`'s nodes.conf has a line for `id`.
fn saved_in(node: &Node, id: &str) -> bool {
    std::fs::read_to_string(node.dir.join("nodes.conf"))
        .unwrap_or_default()
        .lines()
        .any(|l| l.starts_with(id))
}

/// Remove `id`'s line from `node`'s nodes.conf (the node stopped).
fn unsave(node: &Node, id: &str) {
    let conf = node.dir.join("nodes.conf");
    let text: String = std::fs::read_to_string(&conf)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with(id))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&conf, text).unwrap();
}

/// Three masters with three quarters of the slots, and a fourth node, not
/// yet met, with the last quarter: the cluster is whole only with it.
/// Returns the four (the new node last) and the new node's slot range.
fn three_masters_and_a_newcomer() -> (Vec<Node>, (u16, u16)) {
    let nodes: Vec<Node> = (0..4).map(|_| Node::start(&[])).collect();
    for (i, node) in nodes.iter().enumerate() {
        let (start, end) = (i * 4096, i * 4096 + 4095);
        let r = node.conn().cmd(&[
            "CLUSTER",
            "ADDSLOTSRANGE",
            &start.to_string(),
            &end.to_string(),
        ]);
        assert!(r.is_ok(), "ADDSLOTSRANGE: {r:?}");
    }
    for node in &nodes[1..3] {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &node.port.to_string()]);
        assert!(r.is_ok(), "MEET: {r:?}");
    }
    wait_until("the three masters to meet", Duration::from_secs(30), || {
        nodes[..3]
            .iter()
            .all(|n| n.cluster_info("cluster_known_nodes") == "3")
    });
    (nodes, (12288, 16383))
}

/// Meet `nodes[3]` from `nodes[0]`, and return as soon as `nodes[0]` shows
/// it as a member: from then on it has it in its nodes.conf, and so has the
/// new node `nodes[0]` (#808). With `gate` (`nodes[0]` started with
/// [`FAILPOINT_SAVES`]), `nodes[0]`'s save of the new node is held first,
/// and the new node is checked to be shown only in `handshake` meanwhile.
fn meet_the_newcomer(nodes: &[Node], gate: Option<&SaveGate>) -> String {
    let id = nodes[3].id();
    if let Some(gate) = gate {
        let held_id = id.clone();
        gate.set_hold(move |file| file.contains(&held_id));
    }
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &nodes[3].port.to_string()]);
    assert!(r.is_ok(), "MEET: {r:?}");
    if let Some(gate) = gate {
        let held = gate.wait_held(Duration::from_secs(15));
        // The MEET answered (the new node has saved node 0), and node 0's
        // save of it held: still a handshake.
        assert!(saved_in(&nodes[3], &nodes[0].id()));
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            row_of(&nodes[0], &id).is_none(),
            "a member before it is saved"
        );
        let address = format!("127.0.0.1:{}@", nodes[3].port);
        let shown = nodes[0].conn().cmd(&["CLUSTER", "NODES"]).text();
        assert!(
            shown
                .lines()
                .any(|l| l.contains(&address) && l.contains("handshake")),
            "{shown}"
        );
        // Every save held, not the first alone: a save that is synced
        // without the lock reaches the failpoint beside another, and one
        // left held would keep node 0 from showing the new node.
        gate.set_hold(|_| false);
        drop(held);
        gate.release_all();
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        // A tight loop: the point is to stop the cluster at the first moment
        // the new node is shown.
        if row_of(&nodes[0], &id).is_some_and(|row| !row[2].contains("handshake")) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "node 0 never showed the new node"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(saved_in(&nodes[0], &id), "shown before it was saved");
    assert!(
        saved_in(&nodes[3], &nodes[0].id()),
        "the new node shown before it saved the node that met it"
    );
    id
}

/// Every node in `nodes` knows the new node, the cluster is whole (so the
/// new node's slots are served), and a key of them is written through it.
fn assert_newcomer_kept(nodes: &[Node], id: &str, range: (u16, u16)) {
    let all: Vec<&Node> = nodes.iter().collect();
    wait_cluster_ok(&all, 4);
    for node in nodes {
        let row = row_of(node, id).unwrap_or_else(|| panic!("node {} forgot it", node.port));
        assert!(row[2].contains("master"), "{row:?}");
    }
    let key = key_in(range.0..=range.1, "kept");
    let moved = nodes[0].conn().cmd(&["SET", &key, "v"]);
    assert!(
        moved
            .err()
            .is_some_and(|e| e.starts_with("MOVED") && e.ends_with(&format!(":{}", nodes[3].port))),
        "{moved:?}"
    );
    let mut c = nodes[3].conn();
    assert!(cmd_when_serving(&mut c, &["SET", &key, "v"]).is_ok());
}

/// A node met just before the whole cluster stops — the moment the node
/// that met it shows it, before the others have heard of it — is still a
/// member when the cluster starts again, on every node, and serves its
/// slots: both ends of the MEET have saved the other before it is shown,
/// and a node that is not a member cannot join by sending heartbeats, so
/// that is what keeps it (#808). Killed, and stopped cleanly. Node 0's save
/// of the new node is held for a moment first: until it is saved, it is
/// shown only as a handshake.
#[test]
fn a_node_met_just_before_the_whole_cluster_stops_is_still_a_member() {
    for how in [Stop::Kill, Stop::Term] {
        let (mut nodes, range) = three_masters_and_a_newcomer();
        nodes[0].kill();
        nodes[0]
            .env
            .push((FAILPOINT_SAVES.0.to_string(), FAILPOINT_SAVES.1.to_string()));
        let gate = SaveGate::new(&nodes[0].dir, |_| false);
        nodes[0].spawn();
        wait_until(
            "node 0 to know the masters",
            Duration::from_secs(30),
            || {
                nodes[..3]
                    .iter()
                    .all(|n| n.cluster_info("cluster_known_nodes") == "3")
            },
        );
        let id = meet_the_newcomer(&nodes, Some(&gate));
        stop_all(&mut nodes, how);
        gate.finish();
        nodes[0].env.clear();
        for entry in std::fs::read_dir(&nodes[0].dir).unwrap().flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("failpoint.")
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        // Started the other way round: the new node first, and the one that
        // met it last.
        for node in nodes.iter_mut().rev() {
            node.spawn();
        }
        assert_newcomer_kept(&nodes, &id, range);
    }
}

/// A member only one other node has in its nodes.conf — the cluster stopped
/// before the others had saved it — is learnt again by them all from that
/// one, by gossip, after a restart; the member, which has only that node in
/// its own nodes.conf, learns the others the same way, from the address it
/// has kept. Either can be the one: the node that met it, or another.
#[test]
fn a_member_one_node_remembers_is_learnt_again_by_all_after_a_restart() {
    for keeper in [0, 2] {
        let (mut nodes, range) = three_masters_and_a_newcomer();
        let id = meet_the_newcomer(&nodes, None);
        wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 4);
        for node in &nodes[..3] {
            wait_until("every master to save it", Duration::from_secs(15), || {
                saved_in(node, &id)
            });
        }
        wait_until(
            "the new node to save every master",
            Duration::from_secs(15),
            || nodes[..3].iter().all(|n| saved_in(&nodes[3], &n.id())),
        );
        let ids: Vec<String> = nodes[..3].iter().map(Node::id).collect();
        stop_all(&mut nodes, Stop::Kill);
        // As if stopped before the others had saved it, and before it had
        // saved them.
        for (i, node) in nodes[..3].iter().enumerate() {
            if i != keeper {
                unsave(node, &id);
            }
        }
        for (i, other) in ids.iter().enumerate() {
            if i != keeper {
                unsave(&nodes[3], other);
            }
        }
        for node in nodes.iter_mut() {
            node.spawn();
        }
        assert_newcomer_kept(&nodes, &id, range);
    }
}

/// The rule that keeps a stranger out stands: a node no member has in its
/// nodes.conf does not get back in by heartbeats, however well it knows the
/// cluster (it has every member in its own nodes.conf, and was one). Only a
/// `CLUSTER MEET` brings it back.
#[test]
fn a_node_no_member_remembers_needs_a_new_meet() {
    let (mut nodes, range) = three_masters_and_a_newcomer();
    let id = meet_the_newcomer(&nodes, None);
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 4);
    for node in &nodes[..3] {
        wait_until("every master to save it", Duration::from_secs(15), || {
            saved_in(node, &id)
        });
    }
    stop_all(&mut nodes, Stop::Kill);
    for node in &nodes[..3] {
        unsave(node, &id);
    }
    for node in nodes.iter_mut() {
        node.spawn();
    }
    // Several heartbeats, and gossip rounds, of it calling on them.
    std::thread::sleep(Duration::from_millis(3 * NODE_TIMEOUT_MS));
    for node in &nodes[..3] {
        assert!(row_of(node, &id).is_none(), "node {} let it in", node.port);
        assert_eq!(node.cluster_info("cluster_known_nodes"), "3");
        assert_eq!(node.cluster_info("cluster_state"), "fail");
    }
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &nodes[3].port.to_string()]);
    assert!(r.is_ok(), "MEET: {r:?}");
    assert_newcomer_kept(&nodes, &id, range);
}

/// nodes.conf is replaced whole or not at all: killed between writing the
/// new one and putting it in place (the failpoint `nodes-conf-written`,
/// reached once the new file is written and synced), the node starts again
/// from the old one, which it finds complete, as the same node, with the
/// slots it had; the change it never acknowledged is not there, and nor is
/// the unfinished file.
#[test]
fn a_node_killed_while_saving_its_nodes_conf_starts_from_the_old_one() {
    let mut node = Node::start(&[]);
    let id = node.id();
    assert!(
        node.conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "99"])
            .is_ok()
    );
    let conf = node.dir.join("nodes.conf");
    node.kill();
    let before = std::fs::read_to_string(&conf).unwrap();

    // Started with the failpoint: every save goes past it, but the one that
    // has the slots added below.
    node.env
        .push((FAILPOINT_SAVES.0.to_string(), FAILPOINT_SAVES.1.to_string()));
    let gate = SaveGate::new(&node.dir, |file| file.contains(" 0-199\n"));
    node.spawn();
    let saved = std::fs::read_to_string(&conf).unwrap();

    let port = node.port;
    let adding = std::thread::spawn(move || {
        Conn::connect(port).try_cmd(&["CLUSTER", "ADDSLOTSRANGE", "100", "199"])
    });
    let held = gate.wait_held(Duration::from_secs(30));
    // The new file is written, beside the old one, which is untouched.
    let written =
        std::fs::read_to_string(node.dir.join(std::fs::read_to_string(&held).unwrap())).unwrap();
    assert!(written.contains(" 0-199\n"), "{written}");
    assert_eq!(std::fs::read_to_string(&conf).unwrap(), saved);

    node.kill();
    gate.finish();
    // Never acknowledged.
    assert!(adding.join().unwrap().is_err());
    for entry in std::fs::read_dir(&node.dir).unwrap().flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("failpoint.")
        {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    node.env.clear();
    node.spawn();
    assert_eq!(node.id(), id);
    let row = node.my_row();
    assert_eq!(row[8..], ["0-99".to_string()], "{row:?}");
    let left: Vec<String> = std::fs::read_dir(&node.dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("nodes.conf.tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    assert!(
        before
            .lines()
            .any(|l| l.starts_with(&id) && l.ends_with(" 0-99"))
    );
}

/// The text of the newer copy in `<cluster-config-file>.came-at`, a file of
/// two copies of the same size (`came_at`), each a line
/// `came-at <number> <region> <length> <sum>` and the text. Panics on a
/// file of another layout.
fn came_at_newer_copy(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    let half = bytes.len() / 2;
    assert!(
        half > 0 && bytes.len() == 2 * half && half.is_multiple_of(4096),
        "{} is {} bytes",
        path.display(),
        bytes.len()
    );
    let copy = |i: usize| -> (u64, String) {
        let region = &bytes[i * half..(i + 1) * half];
        let end = region.iter().position(|&b| b == b'\n').unwrap();
        let line = std::str::from_utf8(&region[..end]).unwrap();
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words.len(), 5, "{line}");
        assert_eq!(words[0], "came-at", "{line}");
        assert_eq!(words[2].parse::<usize>().unwrap(), half, "{line}");
        let len: usize = words[3].parse().unwrap();
        let text = String::from_utf8(region[end + 1..end + 1 + len].to_vec()).unwrap();
        (words[1].parse().unwrap(), text)
    };
    let (a, b) = (copy(0), copy(1));
    if a.0 >= b.0 { a.1 } else { b.1 }
}

/// `<cluster-config-file>.came-at` is saved in place, over the older of its
/// two copies, before nodes.conf is put in place: a node killed just before that write
/// (the failpoint `came-at-copy-writing`) or just after it, before the save
/// of nodes.conf (`came-at-copy-written`), finds a whole copy at start-up,
/// the one before or the one written, and starts again as the same node
/// with the slots nodes.conf has; its next save of the file is in place, a
/// whole copy of what it has then.
#[test]
fn a_node_killed_around_a_save_of_its_came_at_file_starts_from_a_whole_copy() {
    for (point, written) in [
        ("came-at-copy-writing", false),
        ("came-at-copy-written", true),
    ] {
        let mut node = Node::start(&[]);
        let id = node.id();
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "99"])
                .is_ok()
        );
        let file = node.dir.join("nodes.conf.came-at");
        node.kill();
        node.env
            .push(("KIVIDB_TEST_FAILPOINTS".to_string(), point.to_string()));
        node.spawn();
        let before = std::fs::read(&file).unwrap();
        assert!(came_at_newer_copy(&file).starts_with("0-99 "), "{point}");

        // Every save goes past the failpoint, but the one that has the
        // slots added below: held there, and the node killed.
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let held = std::sync::Arc::new(parking_lot::Mutex::new(None::<PathBuf>));
        let gate = {
            let (dir, stop, held) = (
                node.dir.clone(),
                std::sync::Arc::clone(&stop),
                std::sync::Arc::clone(&held),
            );
            let prefix = format!("failpoint.{point}.");
            std::thread::spawn(move || {
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !name.starts_with(&prefix) || held.lock().as_ref() == Some(&entry.path())
                        {
                            continue;
                        }
                        // Not yet written, the next time round.
                        let note = std::fs::read_to_string(entry.path()).unwrap_or_default();
                        if note.is_empty() {
                            continue;
                        }
                        if note.contains("-199 ") {
                            held.lock().get_or_insert(entry.path());
                        } else {
                            let _ = std::fs::remove_file(entry.path());
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        };
        let port = node.port;
        let adding = std::thread::spawn(move || {
            Conn::connect(port).try_cmd(&["CLUSTER", "ADDSLOTSRANGE", "100", "199"])
        });
        wait_until(
            &format!("the save to be held at {point}"),
            Duration::from_secs(30),
            || held.lock().is_some(),
        );
        // nodes.conf is not put in place before the save of the file is
        // done, though written beside it meanwhile.
        std::thread::sleep(Duration::from_millis(500));
        let conf = std::fs::read_to_string(node.dir.join("nodes.conf")).unwrap();
        assert!(
            conf.lines()
                .any(|l| l.starts_with(&id) && l.ends_with(" 0-99")),
            "{point}: {conf}"
        );
        // The file on disk as the kill leaves it: whole, the copy before or
        // the one written.
        let newer = came_at_newer_copy(&file);
        if written {
            assert!(newer.contains("-199 "), "{point}: {newer}");
        } else {
            assert_eq!(std::fs::read(&file).unwrap(), before, "{point}");
        }
        node.kill();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        gate.join().unwrap();
        // Never acknowledged.
        assert!(adding.join().unwrap().is_err(), "{point}");
        for entry in std::fs::read_dir(&node.dir).unwrap().flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("failpoint.")
            {
                std::fs::remove_file(entry.path()).unwrap();
            }
        }
        node.env.clear();
        node.spawn();
        assert_eq!(node.id(), id, "{point}");
        let row = node.my_row();
        assert_eq!(row[8..], ["0-99".to_string()], "{point}: {row:?}");
        // Its next save writes the file in place, as the node has it now;
        // nothing else is left beside it.
        assert!(
            node.conn().cmd(&["CLUSTER", "SAVECONFIG"]).is_ok(),
            "{point}"
        );
        let newer = came_at_newer_copy(&file);
        assert!(
            newer.starts_with("0-99 ") && !newer.contains("-199 "),
            "{point}: {newer}"
        );
        // Read back from the file, not taken from the owner's epoch for want
        // of one that reads.
        assert!(!newer.contains(" fallback"), "{point}: {newer}");
        assert_eq!(std::fs::read(&file).unwrap().len(), before.len(), "{point}");
        let left: Vec<String> = std::fs::read_dir(&node.dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("nodes.conf.came-at."))
            .collect();
        assert!(left.is_empty(), "{point}: {left:?}");
    }
}

/// `KIVIDB_TEST_FAILPOINTS` for the failpoint `nodes-conf-written`: every
/// save of nodes.conf stops once its temporary file is written and synced,
/// before it is put in place (the failpoint's file names the temporary one).
const FAILPOINT_SAVES: (&str, &str) = ("KIVIDB_TEST_FAILPOINTS", "nodes-conf-written");

type Holds = dyn Fn(&str) -> bool + Send + Sync;

/// Lets the saves of a node started with [`FAILPOINT_SAVES`] go on past the
/// failpoint, as they reach it, except those whose file `hold` accepts:
/// those are held there, until [`SaveGate::release`].
struct SaveGate {
    hold: std::sync::Arc<parking_lot::Mutex<Box<Holds>>>,
    held: std::sync::Arc<parking_lot::Mutex<Vec<PathBuf>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SaveGate {
    fn new(dir: &std::path::Path, hold: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        let hold: std::sync::Arc<parking_lot::Mutex<Box<Holds>>> =
            std::sync::Arc::new(parking_lot::Mutex::new(Box::new(hold)));
        let held = std::sync::Arc::new(parking_lot::Mutex::new(Vec::<PathBuf>::new()));
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread = {
            let (dir, hold, held, stop) = (
                dir.to_path_buf(),
                std::sync::Arc::clone(&hold),
                std::sync::Arc::clone(&held),
                std::sync::Arc::clone(&stop),
            );
            std::thread::spawn(move || {
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                        let path = entry.path();
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !name.starts_with("failpoint.nodes-conf-written.")
                            || held.lock().contains(&path)
                        {
                            continue;
                        }
                        // Not yet written, the next time round.
                        let Ok(file) = std::fs::read_to_string(&path) else {
                            continue;
                        };
                        let Ok(saving) = std::fs::read_to_string(dir.join(file.trim())) else {
                            continue;
                        };
                        if file.trim().is_empty() {
                            continue;
                        }
                        if (hold.lock())(&saving) {
                            held.lock().push(path);
                        } else {
                            let _ = std::fs::remove_file(&path);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        };
        Self {
            hold,
            held,
            stop,
            thread: Some(thread),
        }
    }

    /// Hold, from now on, the saves `hold` accepts.
    fn set_hold(&self, hold: impl Fn(&str) -> bool + Send + Sync + 'static) {
        *self.hold.lock() = Box::new(hold);
    }

    /// The failpoint file of the first save held, once there is one.
    fn wait_held(&self, timeout: Duration) -> PathBuf {
        let mut first = None;
        wait_until("a save to be held", timeout, || {
            first = self.held.lock().first().cloned();
            first.is_some()
        });
        first.unwrap()
    }

    /// Let the save held at `failpoint` go on.
    fn release(&self, failpoint: &std::path::Path) {
        // The file first, and only then off the list: once it is off the
        // list the gate's thread may take the file away itself (when `hold`
        // has changed since), so it may be gone already.
        match std::fs::remove_file(failpoint) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("removing {}: {e}", failpoint.display()),
        }
        self.held.lock().retain(|p| p != failpoint);
    }

    /// Let every save held go on.
    fn release_all(&self) {
        let held: Vec<PathBuf> = self.held.lock().clone();
        for failpoint in held {
            self.release(&failpoint);
        }
    }

    fn finish(mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

/// The temporary files of saves under way in `node`'s directory.
fn saves_under_way(node: &Node) -> Vec<String> {
    std::fs::read_dir(&node.dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("nodes.conf.tmp"))
        .collect()
}

/// A `CLUSTER FORGET` made while an earlier save of the node it forgets is
/// still on its way to the file (written, being synced) is not undone by
/// that save. Saves are synced without the save lock; a save whose
/// topology is that of the file in place is skipped only when no other is
/// still on its way to the file, so the FORGET's own save is made, and is
/// the one that stands.
#[test]
fn a_forget_during_an_earlier_save_is_not_undone_by_it() {
    let mut a = Node::start(&[]);
    a.kill();
    a.env
        .push((FAILPOINT_SAVES.0.to_string(), FAILPOINT_SAVES.1.to_string()));
    let gate = SaveGate::new(&a.dir, |_| false);
    a.spawn();
    let (mut nodes, _) = form_cluster_of(vec![a, Node::start(&[])]);
    let x = Node::start(&[]);
    let x_id = x.id();
    let held_id = x_id.clone();
    gate.set_hold(move |file| file.contains(&held_id));
    // Node 0 learns of it from node 1, by gossip, and saves it: held.
    let r = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &x.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    let held = gate.wait_held(Duration::from_secs(30));
    assert!(row_of(&nodes[0], &x_id).is_some());
    assert!(!saved_in(&nodes[0], &x_id));
    // Saved, through the failpoint, before it is answered.
    let r = nodes[0].conn().cmd(&["CLUSTER", "FORGET", &x_id]);
    assert!(r.is_ok(), "{r:?}");
    gate.release(&held);
    wait_until("the held save to end", Duration::from_secs(15), || {
        saves_under_way(&nodes[0]).is_empty()
    });
    drop(x);
    stop_all(&mut nodes, Stop::Kill);
    gate.finish();
    assert!(
        !saved_in(&nodes[0], &x_id),
        "{}",
        std::fs::read_to_string(nodes[0].dir.join("nodes.conf")).unwrap()
    );
    nodes[0].env.clear();
    nodes[0].spawn();
    assert!(row_of(&nodes[0], &x_id).is_none());
}

/// The owner of `slot` in `node`'s `CLUSTER NODES`, by id.
fn owner_of(node: &Node, slot: u16) -> Option<String> {
    let nodes = node.conn().cmd(&["CLUSTER", "NODES"]).text();
    nodes.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(' ').collect();
        let owns = fields.get(8..)?.iter().any(|range| owns_in(range, slot));
        owns.then(|| fields[0].to_string())
    })
}

/// Whether `range`, a slot range of `CLUSTER NODES` or nodes.conf (`N` or
/// `N-M`), has `slot`.
fn owns_in(range: &str, slot: u16) -> bool {
    match range.split_once('-') {
        _ if range.starts_with('[') => false,
        Some((a, b)) => {
            a.parse::<u16>().is_ok_and(|a| a <= slot) && b.parse::<u16>().is_ok_and(|b| slot <= b)
        }
        None => range.parse::<u16>().is_ok_and(|n| n == slot),
    }
}

/// Whether `node`'s nodes.conf has `id` owning `slot`.
fn saved_owning(node: &Node, id: &str, slot: u16) -> bool {
    std::fs::read_to_string(node.dir.join("nodes.conf"))
        .unwrap_or_default()
        .lines()
        .any(|l| l.starts_with(id) && l.split(' ').skip(8).any(|r| owns_in(r, slot)))
}

/// `args`, sent to the node on `port` from a thread of its own: its answer
/// comes on the channel returned, once there is one.
fn send_off(port: u16, args: &[&str]) -> std::sync::mpsc::Receiver<std::io::Result<Resp>> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let _ = tx.send(Conn::connect(port).try_cmd(&args));
    });
    rx
}

/// `SETSLOT ... IMPORTING`, `MIGRATING` and `STABLE` change nothing
/// nodes.conf holds (no owner, node or epoch): they are answered at once,
/// even with a save under way that is not on disk yet. `SETSLOT ... NODE`
/// changes an owner, and is answered only once a save that has it is
/// synced: here, not before the saves held are let go.
#[test]
fn setslot_node_waits_for_its_save_and_the_migration_states_do_not() {
    let mut a = Node::start(&[]);
    a.kill();
    a.env
        .push((FAILPOINT_SAVES.0.to_string(), FAILPOINT_SAVES.1.to_string()));
    let gate = SaveGate::new(&a.dir, |_| false);
    a.spawn();
    let (nodes, ranges) = form_cluster_of(vec![a, Node::start(&[])]);
    let (a_id, b_id) = (nodes[0].id(), nodes[1].id());
    let (theirs, next) = (ranges[1].0, (ranges[1].0 + 1).to_string());
    gate.set_hold(|_| true);
    // A slot of B's taken by A, by hand: its save is held.
    let taking = send_off(
        nodes[0].port,
        &["CLUSTER", "SETSLOT", &theirs.to_string(), "NODE", &a_id],
    );
    gate.wait_held(Duration::from_secs(30));
    for args in [
        vec!["CLUSTER", "SETSLOT", "1", "MIGRATING", b_id.as_str()],
        vec!["CLUSTER", "SETSLOT", "1", "STABLE"],
        vec![
            "CLUSTER",
            "SETSLOT",
            next.as_str(),
            "IMPORTING",
            b_id.as_str(),
        ],
        vec!["CLUSTER", "SETSLOT", next.as_str(), "STABLE"],
    ] {
        let answer = send_off(nodes[0].port, &args).recv_timeout(Duration::from_secs(5));
        assert!(
            answer
                .as_ref()
                .is_ok_and(|r| r.as_ref().is_ok_and(Resp::is_ok)),
            "{args:?}: {answer:?}"
        );
    }
    // The owner's change is not answered while its save is held.
    assert!(
        taking.recv_timeout(Duration::from_secs(1)).is_err(),
        "SETSLOT NODE answered before its save was on disk"
    );
    assert!(!saved_owning(&nodes[0], &a_id, theirs));
    gate.set_hold(|_| false);
    let held: Vec<PathBuf> = gate.held.lock().clone();
    for failpoint in held {
        gate.release(&failpoint);
    }
    let r = taking
        .recv_timeout(Duration::from_secs(9))
        .unwrap()
        .unwrap();
    assert!(r.is_ok(), "{r:?}");
    assert!(saved_owning(&nodes[0], &a_id, theirs));
    gate.finish();
}

/// A slot moved by hand as `redis-cli --cluster reshard` moves it, both
/// nodes killed after each step: each starts again from a whole nodes.conf,
/// no temporary file is left, and both agree on one owner of the
/// slot, the new one once a `SETSLOT ... NODE` to it was answered. The
/// migration's own state (`IMPORTING`, `MIGRATING`) is not in nodes.conf:
/// it is set again after a restart, as `redis-cli --cluster fix` would.
#[test]
fn a_slot_move_killed_after_any_step_restarts_with_one_owner() {
    let (mut nodes, ranges) = form_cluster(2);
    let (a_id, b_id) = (nodes[0].id(), nodes[1].id());
    let slot = ranges[0].1;
    let s = slot.to_string();
    let restart = |nodes: &mut Vec<Node>, owner: &str, step: &str| {
        stop_all(nodes, Stop::Kill);
        for node in nodes.iter_mut() {
            node.spawn();
            // Beside nodes.conf, only the files a node keeps: spares
            // (`nodes.conf.spare-<n>`, removed at startup; the save the node
            // makes as it starts may leave one) and when each slot came to
            // its owner (`nodes.conf.came-at`). Everything else, a temporary
            // file (`nodes.conf.came-at.tmp` among them) included, is
            // refused, unless it soon goes: the node has removed what the
            // kill left before it answers, and a save it makes after that
            // has a temporary file of its own until it is done.
            let unexpected = || -> Option<Vec<String>> {
                let left: Vec<String> = std::fs::read_dir(&node.dir)
                    .unwrap()
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.starts_with("nodes.conf."))
                    .collect();
                let spare = |n: &String| n.starts_with("nodes.conf.spare-") && !n.ends_with(".tmp");
                let as_kept = left.iter().filter(|n| spare(n)).count() <= 2
                    && left.iter().all(|n| spare(n) || n == "nodes.conf.came-at");
                (!as_kept).then_some(left)
            };
            let until = Instant::now() + Duration::from_secs(10);
            while let Some(left) = unexpected() {
                assert!(Instant::now() < until, "after {step}: {left:?}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        wait_until(
            &format!("one owner of the slot after {step}"),
            Duration::from_secs(30),
            || {
                nodes
                    .iter()
                    .all(|n| owner_of(n, slot).as_deref() == Some(owner))
            },
        );
    };
    let set = |node: &Node, args: &[&str]| {
        let mut full = vec!["CLUSTER", "SETSLOT", s.as_str()];
        full.extend_from_slice(args);
        let r = node.conn().cmd(&full);
        assert!(r.is_ok(), "{full:?}: {r:?}");
    };

    set(&nodes[1], &["IMPORTING", &a_id]);
    restart(&mut nodes, &a_id, "IMPORTING");
    set(&nodes[1], &["IMPORTING", &a_id]);
    set(&nodes[0], &["MIGRATING", &b_id]);
    restart(&mut nodes, &a_id, "MIGRATING");
    set(&nodes[1], &["IMPORTING", &a_id]);
    set(&nodes[0], &["MIGRATING", &b_id]);
    set(&nodes[1], &["NODE", &b_id]);
    assert!(saved_owning(&nodes[1], &b_id, slot));
    restart(&mut nodes, &b_id, "SETSLOT NODE on the new owner");
    set(&nodes[0], &["NODE", &b_id]);
    assert!(saved_owning(&nodes[0], &b_id, slot));
    restart(&mut nodes, &b_id, "SETSLOT NODE on the old owner");
}

/// A node that cannot save nodes.conf (here, its directory is read-only)
/// does not make a node that meets it a member, and does not answer the
/// MEET: "listed without `handshake`" stays "saved at both ends". It says
/// so once, as an error. The node that sent the MEET tries again, and once
/// the disk can be written to the two are members of each other.
#[cfg(unix)]
#[test]
fn a_node_that_cannot_save_makes_no_node_met_a_member() {
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("skipped: run as root, the directory is writable whatever its mode");
        return;
    }
    let a = Node::start(&[]);
    let n = Node::start(&[]);
    let (a_id, n_id) = (a.id(), n.id());
    let mode = |m: u32| {
        std::fs::set_permissions(&n.dir, std::fs::Permissions::from_mode(m)).unwrap();
    };
    mode(0o555);
    let r = a
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &n.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    // Several tries of the MEET.
    std::thread::sleep(Duration::from_secs(4));
    assert!(row_of(&n, &a_id).is_none(), "made a member unsaved");
    assert!(row_of(&a, &n_id).is_none(), "made a member unanswered");
    // The error line of `Saves::note_failed`, once.
    let log = n.log();
    let errors = log
        .lines()
        .filter(|l| {
            l.contains("Cluster: could not save the cluster config file: ")
                && l.ends_with(
                    ". Until it can be, changes of topology are not on disk, no node met is \
                     made a member, and no vote is cast",
                )
        })
        .count();
    assert_eq!(errors, 1, "{log}");
    mode(0o755);
    wait_until(
        "the two to be members of each other",
        Duration::from_secs(30),
        || {
            row_of(&n, &a_id).is_some_and(|r| !r[2].contains("handshake"))
                && row_of(&a, &n_id).is_some_and(|r| !r[2].contains("handshake"))
        },
    );
    assert!(saved_in(&n, &a_id) && saved_in(&a, &n_id));
    assert!(n.log().contains("is saved again"));
}

/// A vote whose save takes longer than the node timeout (here, held at the
/// failpoint for 5 s) still counts: the candidate waits for it as long as
/// the election lives, and wins the election it started, at its first
/// epoch.
#[test]
fn votes_saved_slowly_still_elect_the_replica_at_its_first_epoch() {
    let (mut nodes, _) = form_cluster(3);
    let replica = add_replica(&nodes, &nodes[0]);
    // The two voters, restarted with the failpoint.
    let mut gates = Vec::new();
    for node in &mut nodes[1..] {
        node.kill();
        node.env
            .push((FAILPOINT_SAVES.0.to_string(), FAILPOINT_SAVES.1.to_string()));
        gates.push(SaveGate::new(&node.dir, |_| false));
        node.spawn();
    }
    let mut all: Vec<&Node> = nodes.iter().collect();
    all.push(&replica);
    wait_cluster_ok(&all, 4);
    // Hold every save that has a vote in it: its `lastVoteEpoch` is no
    // longer 0.
    for gate in &gates {
        gate.set_hold(|file| !file.contains(" lastVoteEpoch 0\n"));
    }
    nodes[0].kill();
    for gate in &gates {
        gate.wait_held(Duration::from_secs(30));
    }
    std::thread::sleep(Duration::from_secs(5));
    // No vote is sent before its save: with both held, no election is won.
    assert!(!replica.is_master(), "promoted before a vote was saved");
    for gate in gates {
        gate.set_hold(|_| false);
        let held: Vec<PathBuf> = gate.held.lock().clone();
        for failpoint in held {
            gate.release(&failpoint);
        }
        gate.finish();
    }
    wait_until(
        "the replica to be promoted",
        Duration::from_secs(30),
        || replica.is_master(),
    );
    let log = replica.log();
    let epoch_of = |what: &str| {
        log.lines()
            .find_map(|l| {
                l.split_once(what)?
                    .1
                    .split(|c: char| !c.is_ascii_digit())
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or_else(|| panic!("no {what:?} in:\n{log}"))
    };
    assert_eq!(
        epoch_of("Starting election for epoch "),
        epoch_of("Won election at epoch "),
        "{log}"
    );
}

/// A save whose rename was not synced (the directory's sync failed) is not
/// taken for one that was. Here `ADDSLOTS` fails at the directory's sync,
/// its file renamed into place; `DELSLOTS` then returns the topology to
/// that of the save before, and is written, not skipped as already on
/// disk: the file ends as the node is.
#[test]
fn a_save_whose_directory_sync_failed_is_made_again() {
    let mut n = Node::start(&[]);
    n.kill();
    n.env.push((
        FAILPOINT_SAVES.0.to_string(),
        "nodes-conf-dir-sync-fail".to_string(),
    ));
    n.spawn();
    let file_slots = |n: &Node| -> Vec<String> {
        std::fs::read_to_string(n.dir.join("nodes.conf"))
            .unwrap()
            .lines()
            .find(|l| l.contains("myself"))
            .expect("a myself line")
            .split(' ')
            .skip(8)
            .map(String::from)
            .collect()
    };
    let r = n.conn().cmd(&["CLUSTER", "ADDSLOTS", "5000"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(file_slots(&n), ["5000"]);

    let fail = n.dir.join("fail.nodes-conf-dir-sync");
    std::fs::write(&fail, "").unwrap();
    let r = n.conn().cmd(&["CLUSTER", "ADDSLOTS", "0"]);
    assert!(
        r.err().is_some_and(|e| e.contains("disk save failed")),
        "ADDSLOTS saved"
    );
    assert!(!fail.exists());
    // Renamed into place before the directory's sync failed.
    assert_eq!(file_slots(&n), ["0", "5000"]);

    let r = n.conn().cmd(&["CLUSTER", "DELSLOTS", "0"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(n.my_row()[8..], ["5000".to_string()]);
    assert_eq!(file_slots(&n), ["5000"]);
}

/// A filesystem that cannot sync a directory (here the failpoint answers
/// `EINVAL`, as some FUSE and network mounts do) does not fail the save: it
/// is warned of once, and the change is saved and acknowledged.
#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_synced_does_not_fail_the_save() {
    let mut n = Node::start(&[]);
    n.kill();
    n.env.push((
        FAILPOINT_SAVES.0.to_string(),
        "nodes-conf-dir-sync-fail".to_string(),
    ));
    n.spawn();
    for slot in ["0", "1"] {
        std::fs::write(n.dir.join("fail.nodes-conf-dir-sync"), "EINVAL").unwrap();
        let r = n.conn().cmd(&["CLUSTER", "ADDSLOTS", slot]);
        assert!(r.is_ok(), "{r:?}");
    }
    let conf = std::fs::read_to_string(n.dir.join("nodes.conf")).unwrap();
    assert!(
        conf.lines()
            .any(|l| l.contains("myself") && l.ends_with(" 0-1")),
        "{conf}"
    );
    let log = n.log();
    let warned = log
        .lines()
        .filter(|l| {
            l.contains(
                "Cluster: this filesystem cannot sync the directory of the cluster config file (",
            )
        })
        .count();
    assert_eq!(warned, 1, "{log}");
    assert!(
        !log.contains("could not save the cluster config file"),
        "{log}"
    );
}

/// A master whose vote cannot be saved does not send it: with both voters'
/// saves failing, the replica of a failed master is not elected. Once they
/// can save again, it is, at a later epoch.
#[test]
fn a_vote_that_cannot_be_saved_is_not_sent() {
    let failing = [(FAILPOINT_SAVES.0, "nodes-conf-fail")];
    let (mut nodes, _) = form_cluster_with_env(3, &failing);
    let replica = add_replica(&nodes, &nodes[0]);
    // Every node knows every other, the replica included.
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica], 4);
    for node in &nodes[1..] {
        std::fs::write(node.dir.join("fail.nodes-conf"), "").unwrap();
    }
    nodes[0].kill();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !nodes[1..]
        .iter()
        .all(|n| n.log().contains("Did not vote for"))
    {
        assert!(
            Instant::now() < deadline,
            "the voters did not refuse their vote:\n{}\n---\n{}\n---\n{}",
            nodes[1].log(),
            nodes[2].log(),
            replica.log()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!replica.is_master());
    for node in &nodes[1..] {
        let log = node.log();
        assert!(!log.contains("Voted for"), "{log}");
        std::fs::remove_file(node.dir.join("fail.nodes-conf")).unwrap();
    }
    wait_until("the replica to be elected", Duration::from_secs(60), || {
        replica.is_master()
    });
    let log = replica.log();
    let epochs: Vec<u64> = log
        .lines()
        .filter_map(|l| {
            l.split_once("Starting election for epoch ")?
                .1
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .collect();
    assert!(epochs.len() >= 2, "{log}");
}

// ── A promotion whose save a restart lost ────────────────────────────────────

/// `KIVIDB_TEST_FAILPOINTS` for the failpoint `nodes-conf-fail`: every save
/// of nodes.conf fails while `fail.nodes-conf` is in the node's directory.
const FAILING_SAVES: (&str, &str) = ("KIVIDB_TEST_FAILPOINTS", "nodes-conf-fail");

/// `KIVIDB_TEST_IGNORE_CLAIMS`: while the file `ignore-claims` in a node's
/// directory holds a node's id, the node takes in none of that node's slot
/// claims.
const IGNORE_CLAIMS: (&str, &str) = ("KIVIDB_TEST_IGNORE_CLAIMS", "ignore-claims");

/// A replica for the tests of a promotion not saved: every write in its AOF,
/// synced, and its saves of nodes.conf failing while `fail.nodes-conf` is in
/// its directory ([`FAILING_SAVES`]).
fn replica_whose_saves_can_fail(cluster: &[Node], master: &Node) -> Node {
    add_replica_with(
        cluster,
        master,
        &["--aof", "--appendfsync", "always"],
        &[FAILING_SAVES],
    )
}

/// Make `node`'s saves of nodes.conf fail (`true`) or work again.
fn fail_saves(node: &Node, fail: bool) {
    let file = node.dir.join("fail.nodes-conf");
    if fail {
        std::fs::write(file, "").unwrap();
    } else {
        let _ = std::fs::remove_file(file);
    }
}

/// `node`'s own line in its nodes.conf.
fn saved_myself(node: &Node) -> String {
    std::fs::read_to_string(node.dir.join("nodes.conf"))
        .unwrap_or_default()
        .lines()
        .find(|l| l.split(' ').nth(2).is_some_and(|f| f.contains("myself")))
        .unwrap_or_default()
        .to_string()
}

/// Whether the slot spec `spec` of a `CLUSTER NODES` row (`N` or `N-M`)
/// holds `slot`.
fn spec_holds(spec: &str, slot: u16) -> bool {
    match spec.split_once('-') {
        Some((a, b)) => {
            a.parse::<u16>().is_ok_and(|a| a <= slot) && b.parse::<u16>().is_ok_and(|b| slot <= b)
        }
        None => spec.parse::<u16>().ok() == Some(slot),
    }
}

/// Whether every one of `nodes` has `owner`, and no other, as the owner of
/// the slot of `key`: the one master row with the slot in its `CLUSTER
/// NODES`; a write of `key` taken by `owner` and redirected to it by every
/// other node. `Err` says which node sees it otherwise, and how.
fn one_owner(nodes: &[&Node], owner: &Node, key: &str) -> Result<(), String> {
    let owner_id = owner.id();
    let slot = slot_of(key);
    for node in nodes {
        let rows = node.conn().cmd(&["CLUSTER", "NODES"]).text();
        let owning: Vec<&str> = rows
            .lines()
            .filter(|l| {
                let fields: Vec<&str> = l.split(' ').collect();
                fields.len() > 8
                    && fields[2].contains("master")
                    && fields[8..].iter().any(|s| spec_holds(s, slot))
            })
            .filter_map(|l| l.split(' ').next())
            .collect();
        if owning != [owner_id.as_str()] {
            return Err(format!(
                "node {} has {owning:?} as the owners of slot {slot}:\n{rows}",
                node.port
            ));
        }
        let reply = node.conn().cmd(&["SET", key, "written"]);
        let fine = if node.port == owner.port {
            reply.is_ok()
        } else {
            reply.err() == Some(format!("MOVED {slot} 127.0.0.1:{}", owner.port).as_str())
        };
        if !fine {
            return Err(format!(
                "node {}: SET {key} answered {reply:?}, the owner being on {}",
                node.port, owner.port
            ));
        }
    }
    Ok(())
}

/// Wait until [`one_owner`] holds; on a timeout, say how it did not and
/// show the logs of `nodes`.
fn wait_one_owner(nodes: &[&Node], owner: &Node, key: &str) {
    wait_one_owner_within(nodes, owner, key, Duration::from_secs(30));
}

/// [`wait_one_owner`], for up to `limit`.
fn wait_one_owner_within(nodes: &[&Node], owner: &Node, key: &str, limit: Duration) {
    let deadline = Instant::now() + limit;
    loop {
        let seen = one_owner(nodes, owner, key);
        let Err(why) = seen else {
            return;
        };
        if Instant::now() >= deadline {
            let logs: Vec<String> = nodes
                .iter()
                .map(|n| format!("==== node {}\n{}", n.port, n.log()))
                .collect();
            panic!(
                "no single owner after {} s: {why}\n{}",
                limit.as_secs(),
                logs.join("\n")
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Wait until `replica` has been promoted, every node in `others`
/// redirects the slot of `key` to it, it has logged that the promotion is
/// announced before it is on disk, and it takes a write of `after` there;
/// then kill it. Its saves fail all along (the caller made them fail): the
/// promotion was announced, and is not in its nodes.conf, which still has
/// it a replica.
fn promote_then_kill_unsaved(replica: &mut Node, others: &[&Node], key: &str, after: &str) {
    wait_until(
        "the replica to be promoted",
        Duration::from_secs(30),
        || replica.is_master(),
    );
    let moved = format!("MOVED {} 127.0.0.1:{}", slot_of(key), replica.port);
    wait_until(
        "the others to send the slot to the new master",
        Duration::from_secs(30),
        || {
            others
                .iter()
                .all(|n| n.conn().cmd(&["GET", key]).err() == Some(moved.as_str()))
        },
    );
    // The others can take the promotion in from the node's PONGs before
    // the save it waits for has failed and it has said so.
    let warned = wait_until_or(Duration::from_secs(10), || {
        replica
            .log()
            .contains("the promotion is announced before it is on disk")
    });
    assert!(
        warned,
        "no warning that the promotion is announced before it is on disk:\n{}",
        replica.log()
    );
    let r = cmd_when_serving(&mut replica.conn(), &["SET", after, "after-promotion"]);
    assert!(r.is_ok(), "{r:?}");
    replica.kill();
    fail_saves(replica, false);
    let saved = saved_myself(replica);
    assert!(saved.contains("myself,slave"), "{saved}");
}

/// A replica elected and promoted, its promotion announced and taken in by
/// the other masters, but never saved (every save failed), and the process
/// killed: restarted from the nodes.conf of before, it is a replica of the
/// old master, which is dead, and the owner of that master's slots in the
/// others' view. A majority of the masters tell it, in their PONGs, that they hold it
/// as the owner of those slots at a config epoch newer than any it knows
/// for them, and it completes the promotion at that epoch: it saves it,
/// serves the slots, the writes it had taken before and after the
/// promotion with them, and every node agrees it is their one owner.
#[test]
fn a_node_restarted_before_its_promotion_was_saved_completes_it() {
    let (mut nodes, ranges) = form_cluster(3);
    let mut replica = replica_whose_saves_can_fail(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica], 4);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after, later) = (
        key_in(range.clone(), "before"),
        key_in(range.clone(), "after"),
        key_in(range, "later"),
    );
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    fail_saves(&replica, true);
    nodes[0].kill();
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);

    let restarted = Instant::now();
    replica.spawn();
    wait_until(
        "the restarted node to complete its promotion and serve",
        Duration::from_secs(20),
        || replica.is_master() && replica.cluster_info("cluster_state") == "ok",
    );
    eprintln!(
        "restart to serving its slots: {} ms",
        restarted.elapsed().as_millis()
    );
    assert!(
        replica.log().contains("Completing the promotion"),
        "{}",
        replica.log()
    );
    // Saved: the save is made as it takes the slots, and waited for (up to
    // a second) before it is announced, so it may land just after it serves.
    let promoted = format!(" {}-{}", ranges[0].0, ranges[0].1);
    wait_until(
        "the completed promotion to be saved",
        Duration::from_secs(10),
        || {
            let saved = saved_myself(&replica);
            saved.contains("myself,master") && saved.ends_with(&promoted)
        },
    );
    // It still had its dataset, and serves it.
    let mut c = replica.conn();
    assert_eq!(c.cmd(&["GET", &before]).text(), "v");
    assert_eq!(c.cmd(&["GET", &after]).text(), "after-promotion");
    assert!(c.cmd(&["SET", &later, "v"]).is_ok());
    assert_eq!(replica.repl_info("role").as_deref(), Some("master"));
    wait_one_owner(&[&nodes[1], &nodes[2], &replica], &replica, &later);
    // The old master comes back, and follows it.
    nodes[0].spawn();
    wait_until(
        "the old master to follow the node that took over",
        Duration::from_secs(30),
        || !nodes[0].is_master() && nodes[0].my_row()[3] == replica.id(),
    );
    wait_one_owner(
        &nodes.iter().chain([&replica]).collect::<Vec<_>>(),
        &replica,
        &later,
    );
}

/// The same with the old master alive: cut off from the cluster (its bus
/// stalled) when it was failed over, still owning its slots in its own view
/// (it takes in none of the new master's claims meanwhile), and reachable
/// on its client port all along, so the restarted node, its replica in its
/// nodes.conf, could sync from it. The majority holds the restarted node as
/// the owner, so it does not sync: it completes the promotion with the
/// writes it took as master, and the old master takes its claim in and
/// follows it: one owner, on every node. Here the old master's bus runs
/// again before the restart: it answers the restarted node's heartbeats as
/// its master.
#[test]
fn a_promotion_completed_after_a_restart_is_followed_by_the_old_master_come_back() {
    old_master_alive_at_the_restart(true);
}

/// [`a_promotion_completed_after_a_restart_is_followed_by_the_old_master_come_back`],
/// the old master's bus still stalled when the node restarts (only its
/// client port answers), and running again once the node has completed the
/// promotion.
#[test]
fn a_promotion_completed_after_a_restart_is_followed_by_the_old_master_still_cut_off() {
    old_master_alive_at_the_restart(false);
}

fn old_master_alive_at_the_restart(bus_back_first: bool) {
    let (nodes, ranges) = form_cluster_with_env(3, &[BUS_CONTROL, IGNORE_CLAIMS]);
    let mut replica = replica_whose_saves_can_fail(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica], 4);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (key_in(range.clone(), "before"), key_in(range, "after"));
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    let ignore = nodes[0].dir.join(IGNORE_CLAIMS.1);
    std::fs::write(&ignore, replica.id()).unwrap();
    fail_saves(&replica, true);
    set_bus(&nodes[0], "stall");
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);

    let bus_back = || {
        set_bus(&nodes[0], "run");
        wait_until(
            "the old master's bus to run again",
            Duration::from_secs(10),
            || nodes[0].log().contains("the bus runs again"),
        );
    };
    if bus_back_first {
        bus_back();
        // In its own view it still owns its slots.
        assert!(nodes[0].is_master());
        assert!(nodes[0].my_row()[8..].contains(&format!("{}-{}", ranges[0].0, ranges[0].1)));
        std::fs::remove_file(&ignore).unwrap();
    }

    replica.spawn();
    wait_until(
        "the restarted node to complete its promotion",
        Duration::from_secs(20),
        || replica.is_master(),
    );
    // It did not sync from the old master: the write it took as master is
    // there.
    assert_eq!(
        cmd_when_serving(&mut replica.conn(), &["GET", &after]).text(),
        "after-promotion"
    );
    if !bus_back_first {
        std::fs::remove_file(&ignore).unwrap();
        bus_back();
    }
    wait_until(
        "the old master to follow the restarted node",
        Duration::from_secs(30),
        || replica.is_master() && !nodes[0].is_master() && nodes[0].my_row()[3] == replica.id(),
    );
    let mut c = nodes[0].conn();
    assert!(c.cmd(&["READONLY"]).is_ok());
    wait_until(
        "the old master to have the new master's data",
        Duration::from_secs(30),
        || matches!(c.cmd(&["GET", &after]), Resp::Bulk(v) if v == b"after-promotion"),
    );
    wait_one_owner(
        &nodes.iter().chain([&replica]).collect::<Vec<_>>(),
        &replica,
        &before,
    );
}

/// The restarted node does not take the slots when another replica of the
/// same shard has been elected since, at a newer epoch: the masters hold
/// that one as the owner, and the restarted node follows it. Here the node
/// takes over by `CLUSTER FAILOVER`, unsaved; its old master and the other
/// replica follow it; it is killed, and one of the two is elected in its
/// place before it is restarted.
#[test]
fn a_node_restarted_after_another_replica_was_elected_follows_that_one() {
    let (nodes, ranges) = form_cluster(3);
    let mut replica = replica_whose_saves_can_fail(&nodes, &nodes[0]);
    let other = add_replica(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica, &other], 5);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (key_in(range.clone(), "before"), key_in(range, "after"));
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);

    fail_saves(&replica, true);
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);
    // The two that followed it: one is elected in its place.
    let candidates = [&nodes[0], &other];
    let mut winner = None;
    wait_until(
        "another replica of the shard to be elected",
        Duration::from_secs(30),
        || {
            winner = candidates.iter().position(|n| n.is_master());
            winner.is_some()
        },
    );
    let winner = candidates[winner.unwrap()];
    wait_one_owner(&[&nodes[1], &nodes[2], winner], winner, &before);

    replica.spawn();
    let winner_id = winner.id();
    wait_until(
        "the restarted node to follow the one elected after it",
        Duration::from_secs(30),
        || !replica.is_master() && replica.my_row()[3] == winner_id,
    );
    let all = [&nodes[0], &nodes[1], &nodes[2], &replica, &other];
    wait_one_owner(&all, winner, &before);
    assert!(!replica.log().contains("Completing the promotion"));
}

/// A majority of the masters that hold this node as the owner of its
/// master's slots at an older epoch than its master's is a view from
/// before: not taken. Here the node is a master whose replica took over by
/// `CLUSTER FAILOVER`, and the other two masters took in none of the
/// replica's claims: they hold the node as the owner, at its old epoch,
/// while it follows the new master. It says why it does not take the
/// slots, stays a replica, and once the two take the claims in, every node
/// has the new master as the one owner.
#[test]
fn a_majority_holding_a_node_as_owner_at_an_older_epoch_is_not_followed() {
    let (mut nodes, ranges) = form_cluster_with_env(3, &[IGNORE_CLAIMS]);
    let new_master = add_replica(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &new_master], 4);
    let key = key_in(ranges[0].0..=ranges[0].1, "older");
    let new_id = new_master.id();
    for node in &nodes[1..] {
        std::fs::write(node.dir.join(IGNORE_CLAIMS.1), &new_id).unwrap();
    }
    let r = new_master.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(30),
        || new_master.is_master() && nodes[0].my_row()[3] == new_id,
    );
    // Killed once its nodes.conf has it as the new master's replica: the
    // restart is to start from that view, not from one saved before the
    // failover (it would then start as a master and follow the new one's
    // claim, with nothing to refuse).
    wait_until(
        "the old master's nodes.conf to have it as the new master's replica",
        Duration::from_secs(10),
        || {
            std::fs::read_to_string(nodes[0].dir.join("nodes.conf")).is_ok_and(|conf| {
                conf.lines().any(|l| {
                    let f: Vec<&str> = l.split(' ').collect();
                    f.len() > 3
                        && f[2].contains("myself")
                        && f[2].contains("slave")
                        && f[3] == new_id
                })
            })
        },
    );
    nodes[0].kill();
    let from = nodes[0].log().len();
    nodes[0].spawn();
    let refused = "Not taking over the slots the masters hold this node as the owner of";
    wait_until(
        "the restarted node to refuse the older view",
        Duration::from_secs(30),
        || nodes[0].log()[from..].contains(refused),
    );
    assert!(!nodes[0].is_master());
    assert_eq!(nodes[0].my_row()[3], new_id);
    assert!(new_master.is_master());
    for node in &nodes[1..] {
        std::fs::remove_file(node.dir.join(IGNORE_CLAIMS.1)).unwrap();
    }
    let all = [&nodes[0], &nodes[1], &nodes[2], &new_master];
    wait_one_owner(&all, &new_master, &key);
    assert!(!nodes[0].log().contains("Completing the promotion"));
}

/// `KIVIDB_TEST_FAILPOINTS` for [`FAILING_SAVES`] and the holds of the bus
/// named in `holds` (`promotion-completing`: a restarted node that has
/// decided to complete its promotion, held before it takes the slots;
/// `promotion-claiming`: a replica that won an election, held before it
/// takes its master's slots). A hold makes `failpoint.<name>.<n>` in the
/// node's directory and waits, the bus running, until it is removed.
fn failpoints(holds: &str) -> (&'static str, String) {
    (FAILING_SAVES.0, format!("{},{holds}", FAILING_SAVES.1))
}

/// The file of the `n`th hold `name` of `node`, once it is there.
fn wait_hold(node: &Node, name: &str, n: u32) -> PathBuf {
    let file = node.dir.join(format!("failpoint.{name}.{n}"));
    wait_until(
        &format!("node {} to reach {name}", node.port),
        Duration::from_secs(30),
        || file.exists(),
    );
    file
}

/// Writes of keys in `range`, sent to `node` for `how_long`: `Err` with
/// the first one it acknowledged, if it did. It is not the owner, or
/// serves nothing: each is refused (`MOVED`, `CLUSTERDOWN`, `READONLY`).
fn none_acknowledged(
    node: &Node,
    range: std::ops::RangeInclusive<u16>,
    how_long: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + how_long;
    let mut n = 0;
    while Instant::now() < deadline {
        let key = key_in(range.clone(), &format!("refused-{n}"));
        n += 1;
        let Some(mut c) = Conn::try_connect(node.port) else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let reply = c.cmd(&["SET", &key, "v"]);
        if reply.is_ok() {
            return Err(format!(
                "node {} acknowledged SET {key}:\n{}",
                node.port,
                node.log()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// A `CLUSTER FAILOVER TAKEOVER` by another replica of the shard, made
/// while the restarted node has decided to complete its promotion and is
/// about to take the slots (held there, its bus running): the takeover's
/// claim, at a newer epoch, is taken in by the restarted node too, which
/// then takes nothing (it checks again, under the locks it takes the slots
/// with, that it still follows its old master and that master still owns
/// them), and follows the node that took over. The restarted node
/// acknowledges no write throughout, and every node ends with the one that
/// took over as the one owner.
#[test]
fn a_takeover_by_another_replica_during_the_restart_leaves_one_owner() {
    let (nodes, ranges) = form_cluster(3);
    let holds = failpoints("promotion-completing");
    let mut replica = add_replica_with(
        &nodes,
        &nodes[0],
        &["--aof", "--appendfsync", "always"],
        &[(holds.0, holds.1.as_str())],
    );
    let other = add_replica(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica, &other], 5);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (
        key_in(range.clone(), "before"),
        key_in(range.clone(), "after"),
    );
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);

    fail_saves(&replica, true);
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let replica_id = replica.id();
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);
    wait_until(
        "the other replica to follow the node that took over",
        Duration::from_secs(30),
        || other.my_row()[3] == replica_id,
    );

    replica.spawn();
    let held = wait_hold(&replica, "promotion-completing", 1);
    let r = other.conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let other_id = other.id();
    wait_until(
        "the restarted node, held, to take the takeover's claim in",
        Duration::from_secs(30),
        || replica.my_row()[3] == other_id,
    );
    none_acknowledged(&replica, range.clone(), Duration::from_secs(1)).unwrap();
    std::fs::remove_file(&held).unwrap();
    wait_until(
        "the restarted node to give the completion up",
        Duration::from_secs(10),
        || replica.log().contains("The promotion is not completed"),
    );
    none_acknowledged(&replica, range, Duration::from_secs(3)).unwrap();
    assert!(!replica.is_master());
    assert_eq!(replica.my_row()[3], other_id);
    let all = [&nodes[0], &nodes[1], &nodes[2], &replica, &other];
    wait_one_owner(&all, &other, &before);
}

/// Without the AOF, a node restarted before the save of its promotion has
/// what it last saved (a snapshot of before its promotion here), not the
/// writes it acknowledged as the master since, which its replica holds. It completes the promotion fenced, as a master
/// back without its dataset is: it serves none of the slots, tells the
/// replica so when it asks for a sync (`+LOSTDATA`), the replica, which
/// holds the writes, takes over, and the node follows it. Every write
/// acknowledged on the shard is on the master that serves it and on its
/// replicas.
#[test]
fn a_promotion_completed_without_the_aof_lets_a_replica_with_the_writes_take_over() {
    let (mut nodes, ranges) = form_cluster(3);
    let mut replica = add_replica_with_env(&nodes, &nodes[0], &[FAILING_SAVES]);
    let other = add_replica(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica, &other], 5);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (key_in(range.clone(), "before"), key_in(range, "after"));
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);
    // The snapshot it will start from: the write before, not the one after.
    assert!(replica.conn().cmd(&["SAVE"]).is_ok());

    // The replica takes over, its saves failing, and the old master, now
    // its replica, goes: the other replica follows the new master.
    fail_saves(&replica, true);
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let replica_id = replica.id();
    wait_until(
        "the old master and the other replica to follow the new master",
        Duration::from_secs(30),
        || {
            replica.is_master()
                && nodes[0].my_row()[3] == replica_id
                && other.my_row()[3] == replica_id
        },
    );
    nodes[0].kill();
    let moved = format!("MOVED {} 127.0.0.1:{}", slot_of(&before), replica.port);
    wait_until(
        "the others to send the slot to the new master",
        Duration::from_secs(30),
        || {
            [&nodes[1], &nodes[2]]
                .iter()
                .all(|n| n.conn().cmd(&["GET", &before]).err() == Some(moved.as_str()))
        },
    );
    // A write acknowledged by the new master, and on its replica.
    let r = cmd_when_serving(&mut replica.conn(), &["SET", &after, "after-promotion"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(replica.conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    replica.kill();
    fail_saves(&replica, false);
    assert!(saved_myself(&replica).contains("myself,slave"));

    replica.spawn();
    wait_until(
        "the restarted node to complete its promotion",
        Duration::from_secs(20),
        || replica.log().contains("Completing the promotion"),
    );
    // Written once the promotion has let go of its locks, a moment after
    // the line above.
    wait_until(
        "the restarted node to say it completed its promotion",
        Duration::from_secs(20),
        || {
            replica
                .log()
                .contains("completed its promotion with the dataset it started with")
        },
    );
    // The replica that holds the write takes over, and the node follows it.
    let other_id = other.id();
    wait_until(
        "the replica that holds the write to take over, and the node to follow it",
        Duration::from_secs(60),
        || other.is_master() && !replica.is_master() && replica.my_row()[3] == other_id,
    );
    let mut c = other.conn();
    assert_eq!(c.cmd(&["GET", &after]).text(), "after-promotion");
    assert_eq!(c.cmd(&["GET", &before]).text(), "v");
    let live = [&nodes[1], &nodes[2], &replica, &other];
    wait_one_owner(&live, &other, &before);
    let mut c = replica.conn();
    assert!(c.cmd(&["READONLY"]).is_ok());
    wait_until(
        "the node, a replica, to have the write",
        Duration::from_secs(30),
        || matches!(c.cmd(&["GET", &after]), Resp::Bulk(v) if v == b"after-promotion"),
    );
}

/// [`a_promotion_completed_without_the_aof_lets_a_replica_with_the_writes_take_over`]
/// with no replica in the shard that could hold more than the node: it
/// completes the promotion and serves what it has, as a master back
/// without its dataset and without a replica does.
#[test]
fn a_promotion_completed_without_the_aof_and_without_a_replica_serves() {
    let (mut nodes, ranges) = form_cluster(3);
    let mut replica = add_replica_with_env(&nodes, &nodes[0], &[FAILING_SAVES]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica], 4);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after, later) = (
        key_in(range.clone(), "before"),
        key_in(range.clone(), "after"),
        key_in(range, "later"),
    );
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    fail_saves(&replica, true);
    nodes[0].kill();
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);
    replica.spawn();
    wait_until(
        "the restarted node to complete its promotion and serve",
        Duration::from_secs(20),
        || replica.is_master() && replica.cluster_info("cluster_state") == "ok",
    );
    assert!(
        replica
            .log()
            .contains("has no replica that could hold more: serving what it has"),
        "{}",
        replica.log()
    );
    let r = cmd_when_serving(&mut replica.conn(), &["SET", &later, "v"]);
    assert!(r.is_ok(), "{r:?}");
    wait_one_owner(&[&nodes[1], &nodes[2], &replica], &replica, &later);
}

/// A replica elected to replace the node has won its votes and not yet
/// taken the slots or announced it (held there) when the node restarts,
/// before the save of its own earlier promotion was done. The masters that
/// voted for the replacement send the node no report while that vote may
/// still be won, so it does not complete its promotion: it acknowledges no
/// write. Once the replacement takes the slots and announces it, every
/// node has it as the one owner, and the node follows it.
#[test]
fn a_node_restarted_while_its_replacement_is_promoted_does_not_complete() {
    let (mut nodes, ranges) = form_cluster(3);
    let mut replica = replica_whose_saves_can_fail(&nodes, &nodes[0]);
    let held_env = [("KIVIDB_TEST_FAILPOINTS", "promotion-claiming")];
    let other = add_replica_with_env(&nodes, &nodes[0], &held_env);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica, &other], 5);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (
        key_in(range.clone(), "before"),
        key_in(range.clone(), "after"),
    );
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);

    fail_saves(&replica, true);
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let replica_id = replica.id();
    wait_until(
        "the old master and the other replica to follow the new master",
        Duration::from_secs(30),
        || {
            replica.is_master()
                && nodes[0].my_row()[3] == replica_id
                && other.my_row()[3] == replica_id
        },
    );
    nodes[0].kill();
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);
    // The other replica is elected in its place, and held before it takes
    // the slots.
    let held = wait_hold(&other, "promotion-claiming", 1);

    replica.spawn();
    none_acknowledged(&replica, range, Duration::from_secs(4)).unwrap();
    assert!(!replica.is_master());
    assert!(!replica.log().contains("Completing the promotion"));
    std::fs::remove_file(&held).unwrap();
    let live = [&nodes[1], &nodes[2], &replica, &other];
    wait_one_owner(&live, &other, &before);
    let other_id = other.id();
    wait_until(
        "the restarted node to follow the one elected",
        Duration::from_secs(30),
        || !replica.is_master() && replica.my_row()[3] == other_id,
    );
    assert!(!replica.log().contains("Completing the promotion"));
}

/// `node`'s nodes.conf, as it was before `gone` were added to the cluster:
/// their rows left out, and their slots given to `to` (as if they had
/// been `to`'s, and moved to them since).
fn as_before_they_joined(node: &Node, gone: &[String], to: &str) {
    let path = node.dir.join("nodes.conf");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut moved: Vec<String> = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        if gone.iter().any(|id| id == fields[0]) {
            moved.extend(fields.iter().skip(8).map(|s| s.to_string()));
        } else {
            kept.push(line.to_string());
        }
    }
    for line in &mut kept {
        if line.starts_with(to) {
            for spec in &moved {
                line.push(' ');
                line.push_str(spec);
            }
        }
    }
    let mut out = kept.join("\n");
    out.push('\n');
    std::fs::write(&path, out).unwrap();
}

/// The node's nodes.conf is older than the cluster: it lists three masters
/// that own slots, and the cluster has seven. At its restart only two of
/// them, A and B, reach it (the four others and the replica elected in its
/// place on their side are cut off), and A and B have not heard of that
/// election: they hold the node as the owner, and say so, with seven as
/// the count of masters that own slots. Two of three would be a majority of
/// the node's view; two of seven is not, and it does not complete the
/// promotion. Once the partition heals, every node has the one elected as
/// the one owner.
///
/// The partition stalls the buses of five nodes for longer than a node
/// timeout, and the heal wakes them together: until each has heard from the
/// others again it holds them as unreachable, and between them they can
/// mark the one elected FAIL for a moment, longer on a busy machine. The
/// restarted node, which follows the one elected from then on, could be
/// elected in its place then. So its own bus is stalled through the heal,
/// until the others agree on the owner; then it runs, and follows it.
#[test]
fn a_node_whose_nodes_conf_lists_fewer_masters_counts_the_reported_ones() {
    let (mut nodes, ranges) = form_cluster_with_env(7, &[BUS_CONTROL, IGNORE_CLAIMS]);
    let mut replica = add_replica_with(
        &nodes,
        &nodes[0],
        &["--aof", "--appendfsync", "always"],
        &[FAILING_SAVES, BUS_CONTROL],
    );
    let other = add_replica_with_env(&nodes, &nodes[0], &[BUS_CONTROL]);
    let mut all: Vec<&Node> = nodes.iter().collect();
    all.extend([&replica, &other]);
    wait_cluster_ok(&all, 9);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (
        key_in(range.clone(), "before"),
        key_in(range.clone(), "after"),
    );
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);

    fail_saves(&replica, true);
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let replica_id = replica.id();
    let followed = wait_until_or(Duration::from_secs(30), || {
        replica.is_master() && nodes[0].my_row()[3] == replica_id && other.my_row()[3] == replica_id
    });
    assert!(
        followed,
        "timed out after 30s waiting for: the old master and the other replica to follow \
         the new master\n--- the replica asked to take over\n{}\n--- the old master\n{}\n\
         --- the other replica\n{}",
        replica.log(),
        nodes[0].log(),
        other.log()
    );
    nodes[0].kill();
    // A and B take part in nothing of the next election, and hear nothing
    // of it: their bus is stalled until the node restarts, and they take in
    // none of the claims of the one elected.
    let moved = format!("MOVED {} 127.0.0.1:{}", slot_of(&before), replica.port);
    wait_until(
        "the others to send the slot to the new master",
        Duration::from_secs(30),
        || {
            nodes[1..]
                .iter()
                .all(|n| n.conn().cmd(&["GET", &before]).err() == Some(moved.as_str()))
        },
    );
    let other_id = other.id();
    for node in &nodes[1..3] {
        std::fs::write(node.dir.join(IGNORE_CLAIMS.1), &other_id).unwrap();
        set_bus(node, "stall");
    }
    for node in &nodes[1..3] {
        wait_until("the bus to stall", Duration::from_secs(10), || {
            node.log().contains("the bus is stalled")
        });
    }
    let four: Vec<&Node> = nodes[3..].iter().collect();
    promote_then_kill_unsaved(&mut replica, &four, &before, &after);
    // Elected by the four, four of seven.
    wait_until(
        "the other replica to be elected in its place",
        Duration::from_secs(30),
        || other.is_master(),
    );
    // (A and B, silent for longer than a node timeout, are FAIL to the
    // four, and their slots with them: the four answer CLUSTERDOWN, so
    // their slot tables are read.)
    let slot = slot_of(&before);
    wait_until(
        "the four to hold it as the owner of the slot",
        Duration::from_secs(30),
        || {
            four.iter().all(|n| {
                let rows = n.conn().cmd(&["CLUSTER", "NODES"]).text();
                let owners: Vec<&str> = rows
                    .lines()
                    .filter(|l| {
                        let fields: Vec<&str> = l.split(" ").collect();
                        fields.len() > 8
                            && fields[2].contains("master")
                            && fields[8..].iter().any(|s| spec_holds(s, slot))
                    })
                    .filter_map(|l| l.split(" ").next())
                    .collect();
                owners == [other_id.as_str()]
            })
        },
    );
    // The partition: the four, and the one elected, answer nothing; A and B
    // run again.
    for node in four.iter().copied().chain([&other]) {
        set_bus(node, "stall");
    }
    for node in four.iter().copied().chain([&other]) {
        wait_until("the bus to stall", Duration::from_secs(10), || {
            node.log().contains("the bus is stalled")
        });
    }
    for node in &nodes[1..3] {
        set_bus(node, "run");
        wait_until("the bus to run again", Duration::from_secs(10), || {
            node.log().contains("the bus runs again")
        });
    }
    let gone: Vec<String> = nodes[3..].iter().map(|n| n.id()).collect();
    as_before_they_joined(&replica, &gone, &nodes[1].id());

    replica.spawn();
    let refused = "and the masters report 7 masters that own slots, of which 4 are needed";
    wait_until(
        "the restarted node to count the reported masters",
        Duration::from_secs(20),
        || replica.log().contains(refused),
    );
    none_acknowledged(&replica, range, Duration::from_secs(3)).unwrap();
    assert!(!replica.is_master());
    assert!(!replica.log().contains("Completing the promotion"));

    // The heal, the restarted node's bus stalled through it (see above).
    set_bus(&replica, "stall");
    wait_until("the bus to stall", Duration::from_secs(10), || {
        replica.log().contains("the bus is stalled")
    });
    for node in nodes[3..].iter().chain([&other]) {
        set_bus(node, "run");
    }
    for node in &nodes[1..3] {
        std::fs::remove_file(node.dir.join(IGNORE_CLAIMS.1)).unwrap();
    }
    let mut live: Vec<&Node> = nodes[1..].iter().collect();
    live.push(&other);
    wait_one_owner_within(&live, &other, &before, Duration::from_secs(90));
    set_bus(&replica, "run");
    wait_until("the bus to run again", Duration::from_secs(10), || {
        replica.log().contains("the bus runs again")
    });
    live.push(&replica);
    wait_one_owner_within(&live, &other, &before, Duration::from_secs(90));
    wait_until(
        "the restarted node to follow the one elected",
        Duration::from_secs(60),
        || !replica.is_master() && replica.my_row()[3] == other_id,
    );
    assert!(!replica.log().contains("Completing the promotion"));
}

/// Between the slots taken and the replication layer made master (held
/// there), a node completing its promotion owns the slots in its own view
/// and is still a replica to the replication layer: a write sent to it then
/// is refused, and it takes writes once released.
#[test]
fn a_node_completing_its_promotion_takes_no_write_before_it_is_master() {
    let (mut nodes, ranges) = form_cluster(3);
    let holds = failpoints("promotion-taken");
    let mut replica = add_replica_with(
        &nodes,
        &nodes[0],
        &["--aof", "--appendfsync", "always"],
        &[(holds.0, holds.1.as_str())],
    );
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica], 4);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after, later) = (
        key_in(range.clone(), "before"),
        key_in(range.clone(), "after"),
        key_in(range.clone(), "later"),
    );
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    fail_saves(&replica, true);
    nodes[0].kill();
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);
    replica.spawn();
    let held = wait_hold(&replica, "promotion-taken", 1);
    // Its own view has it the owner: the write is not redirected, and is
    // refused.
    assert!(
        replica.my_row()[8..]
            .iter()
            .any(|s| spec_holds(s, slot_of(&later)))
    );
    let r = replica.conn().cmd(&["SET", &later, "v"]);
    assert!(r.err().is_some_and(|e| e.starts_with("READONLY")), "{r:?}");
    none_acknowledged(&replica, range, Duration::from_secs(1)).unwrap();
    std::fs::remove_file(&held).unwrap();
    wait_until(
        "the node to serve as the master",
        Duration::from_secs(20),
        || replica.repl_info("role").as_deref() == Some("master"),
    );
    let r = cmd_when_serving(&mut replica.conn(), &["SET", &later, "v"]);
    assert!(r.is_ok(), "{r:?}");
    wait_one_owner(&[&nodes[1], &nodes[2], &replica], &replica, &later);
}

/// `node`'s nodes.conf with `k` masters more than the cluster has: each
/// takes a share of the first slot range of `from`'s row, at `from`'s
/// config epoch (so `from`'s claims, at that epoch, do not take them back).
fn with_masters_that_are_not(node: &Node, from: &str, k: usize) {
    let path = node.dir.join("nodes.conf");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if !line.starts_with(from) {
            out.push(line.to_string());
            continue;
        }
        let mut fields: Vec<String> = line.split(' ').map(String::from).collect();
        let (start, end) = fields[8]
            .split_once('-')
            .map(|(a, b)| (a.parse::<u32>().unwrap(), b.parse::<u32>().unwrap()))
            .unwrap();
        let share = (end - start + 1) / (k as u32 + 1);
        fields[8] = format!("{start}-{}", start + share - 1);
        for i in 0..k {
            let (s, e) = (
                start + share * (i as u32 + 1),
                if i + 1 == k {
                    end
                } else {
                    start + share * (i as u32 + 2) - 1
                },
            );
            let mut fake = fields.clone();
            fake[0] = format!("{:040x}", 0xfa4e_u64 + i as u64);
            fake[1] = format!("127.0.0.1:{}@{}", 9 + i, 19 + i);
            fake.truncate(8);
            fake.push(format!("{s}-{e}"));
            out.push(fake.join(" "));
        }
        out.push(fields.join(" "));
    }
    let mut text = out.join("\n");
    text.push('\n');
    std::fs::write(&path, text).unwrap();
}

/// A node restarted before the save of its promotion that cannot complete
/// it keeps pinging the masters as a replica: its nodes.conf lists five
/// masters that own slots (two of them gone), and the two that report to
/// it are no majority of five. The masters report to it for three node
/// timeouts and then no more, and three node timeouts after their last
/// report vote for a replacement of it again: `CLUSTER FAILOVER FORCE` by
/// the shard's other replica is won within that bound, and every node has
/// that one as the one owner.
#[test]
fn a_node_that_cannot_complete_its_promotion_holds_off_a_forced_failover_for_a_bounded_time() {
    let (mut nodes, ranges) = form_cluster(3);
    let mut replica = replica_whose_saves_can_fail(&nodes, &nodes[0]);
    let other = add_replica(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica, &other], 5);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (
        key_in(range.clone(), "before"),
        key_in(range.clone(), "after"),
    );
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);
    // Its nodes.conf, as it will start from, has every master with its
    // slots.
    let a_id = nodes[1].id();
    wait_until(
        "the replica to have saved the slots of every master",
        Duration::from_secs(10),
        || {
            let saved = std::fs::read_to_string(replica.dir.join("nodes.conf")).unwrap_or_default();
            [&nodes[0], &nodes[1], &nodes[2]].iter().all(|n| {
                let id = n.id();
                saved
                    .lines()
                    .any(|l| l.starts_with(&id) && l.split(" ").count() > 8)
            })
        },
    );

    fail_saves(&replica, true);
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let replica_id = replica.id();
    wait_until(
        "the old master and the other replica to follow the new master",
        Duration::from_secs(30),
        || {
            replica.is_master()
                && nodes[0].my_row()[3] == replica_id
                && other.my_row()[3] == replica_id
        },
    );
    nodes[0].kill();
    promote_then_kill_unsaved(&mut replica, &[&nodes[1], &nodes[2]], &before, &after);
    with_masters_that_are_not(&replica, &a_id, 2);

    replica.spawn();
    let restarted = Instant::now();
    // Reported to, and not completing.
    std::thread::sleep(Duration::from_millis(2 * NODE_TIMEOUT_MS));
    assert!(!replica.is_master());
    assert!(!replica.log().contains("Completing the promotion"));
    let bound = Duration::from_millis(6 * NODE_TIMEOUT_MS);
    let deadline = restarted + bound + Duration::from_secs(15);
    while !other.is_master() {
        assert!(
            Instant::now() < deadline,
            "the forced failover not won {:?} after the restart:\n{}\n{}",
            restarted.elapsed(),
            nodes[1].log(),
            other.log()
        );
        let _ = other.conn().cmd(&["CLUSTER", "FAILOVER", "FORCE"]);
        wait_until_or(Duration::from_secs(3), || other.is_master());
    }
    eprintln!(
        "restart to the forced failover won: {} ms (bound {} ms)",
        restarted.elapsed().as_millis(),
        bound.as_millis()
    );
    assert!(
        [&nodes[1], &nodes[2]].iter().any(|n| n
            .log()
            .contains("no more reports to it until it says it is a master")),
        "{}",
        nodes[1].log()
    );
    wait_one_owner(&[&nodes[1], &nodes[2], &other], &other, &before);
    assert!(!replica.is_master());
}

/// Wait up to `timeout` for `pred`; whether it held.
fn wait_until_or(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// With a node of 1.2 in the cluster, a master that does not say which
/// slots it holds the restarted node as the owner of: the promotion is
/// completed once a majority of all the masters that own slots, the 1.2
/// one counted among them and saying nothing, have said so. Five masters,
/// the last of 1.2: the three others of this version are a majority.
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn a_promotion_unsaved_at_a_restart_is_completed_beside_a_1_2_master() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let old = [("KIVIDB_TEST_NODE_BIN", bin.as_str())];
    let mut started: Vec<Node> = (0..4).map(|_| Node::start(&[])).collect();
    started.push(Node::start_with_env(&[], &old));
    let (mut nodes, ranges) = form_cluster_of(started);
    let version = nodes[4].conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    let mut replica = replica_whose_saves_can_fail(&nodes, &nodes[0]);
    let mut all: Vec<&Node> = nodes.iter().collect();
    all.push(&replica);
    wait_cluster_ok(&all, 6);
    let range = ranges[0].0..=ranges[0].1;
    let (before, after) = (key_in(range.clone(), "before"), key_in(range, "after"));
    assert!(nodes[0].conn().cmd(&["SET", &before, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    fail_saves(&replica, true);
    nodes[0].kill();
    let others: Vec<&Node> = nodes[1..].iter().collect();
    promote_then_kill_unsaved(&mut replica, &others, &before, &after);

    replica.spawn();
    wait_until(
        "the restarted node to complete its promotion and serve",
        Duration::from_secs(20),
        || replica.is_master() && replica.cluster_info("cluster_state") == "ok",
    );
    assert_eq!(
        replica.conn().cmd(&["GET", &after]).text(),
        "after-promotion"
    );
    let mut live: Vec<&Node> = nodes[1..].iter().collect();
    live.push(&replica);
    wait_one_owner(&live, &replica, &before);
    for node in &live {
        assert_eq!(node.cluster_info("cluster_state"), "ok");
    }
    nodes[0].spawn();
    wait_until(
        "the old master to follow the node that took over",
        Duration::from_secs(30),
        || !nodes[0].is_master() && nodes[0].my_row()[3] == replica.id(),
    );
}

/// Two masters, the first restarted with the save failpoint, and the
/// hostname the second announces: what the first saves as it learns it.
fn hostname_learner() -> (Vec<Node>, SaveGate) {
    let (mut nodes, _) = form_cluster(2);
    nodes[0].kill();
    nodes[0]
        .env
        .push((FAILPOINT_SAVES.0.to_string(), FAILPOINT_SAVES.1.to_string()));
    let gate = SaveGate::new(&nodes[0].dir, |_| false);
    nodes[0].spawn();
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 2);
    (nodes, gate)
}

fn announce(node: &Node, host: &str) {
    let r = node
        .conn()
        .cmd(&["CONFIG", "SET", "cluster-announce-hostname", host]);
    assert!(r.is_ok(), "{r:?}");
}

fn shows_hostname(node: &Node, host: &str) -> bool {
    node.conn()
        .cmd(&["CLUSTER", "NODES"])
        .text()
        .contains(&format!(",{host} "))
}

fn saved_hostname(node: &Node, host: &str) -> bool {
    std::fs::read_to_string(node.dir.join("nodes.conf"))
        .unwrap_or_default()
        .contains(&format!(",{host},"))
}

/// The bus's saves are made at most once in 100 ms, but a change learnt
/// while one is being made is saved after it: here the first is held at the
/// failpoint while a second hostname is learnt, and once it is let go the
/// file ends with the second.
#[test]
fn a_change_learnt_during_a_save_is_saved_after_it() {
    let (nodes, gate) = hostname_learner();
    gate.set_hold(|file| file.contains(",h1.example,"));
    announce(&nodes[1], "h1.example");
    let held = gate.wait_held(Duration::from_secs(15));
    announce(&nodes[1], "h2.example");
    wait_until(
        "the second hostname to be learnt",
        Duration::from_secs(15),
        || shows_hostname(&nodes[0], "h2.example"),
    );
    gate.set_hold(|_| false);
    gate.release(&held);
    wait_until(
        "the second hostname to be saved",
        Duration::from_secs(15),
        || saved_hostname(&nodes[0], "h2.example"),
    );
    gate.finish();
}

/// A node stopped (SIGTERM) saves nodes.conf first: what it had learnt and
/// was still saving (here held at the failpoint) is in the file it leaves.
#[cfg(unix)]
#[test]
fn a_node_stopped_saves_what_it_was_still_saving() {
    let (mut nodes, gate) = hostname_learner();
    gate.set_hold(|file| file.contains(",h3.example,"));
    announce(&nodes[1], "h3.example");
    gate.wait_held(Duration::from_secs(15));
    assert!(shows_hostname(&nodes[0], "h3.example"));
    assert!(!saved_hostname(&nodes[0], "h3.example"));
    // The shutdown's own save goes through; the held one stays held.
    gate.set_hold(|_| false);
    let mut child = nodes[0].child.take().unwrap();
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
    }
    let _ = child.wait();
    gate.finish();
    assert!(saved_hostname(&nodes[0], "h3.example"));
}

/// Many nodes meeting one at once (as `redis-cli --cluster create` has every
/// node meet the first) all join, and all agree: the one they meet saves
/// them together, not one write each.
#[test]
fn many_nodes_meeting_one_at_once_all_join() {
    let nodes: Vec<Node> = (0..13).map(|_| Node::start(&[])).collect();
    let hub = nodes[0].port;
    let meets: Vec<_> = nodes[1..]
        .iter()
        .map(|n| {
            let port = n.port;
            std::thread::spawn(move || {
                Conn::connect(port).cmd(&["CLUSTER", "MEET", "127.0.0.1", &hub.to_string()])
            })
        })
        .collect();
    for m in meets {
        let r = m.join().unwrap();
        assert!(r.is_ok(), "{r:?}");
    }
    wait_until("all 13 to know all 13", Duration::from_secs(60), || {
        nodes
            .iter()
            .all(|n| n.cluster_info("cluster_known_nodes") == "13")
    });
}

/// A nodes.conf that was cut short — empty, or without its last line, the
/// `vars` line every save ends with — is refused at startup, with the reason,
/// and left as it is.
#[test]
fn a_nodes_conf_cut_short_is_refused() {
    let mut node = Node::start(&[]);
    assert!(
        node.conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "99"])
            .is_ok()
    );
    let conf = node.dir.join("nodes.conf");
    node.kill();
    let whole = std::fs::read_to_string(&conf).unwrap();
    let vars = whole.find("vars ").expect("a vars line");
    let cut_in_vars = whole[..vars + 20].to_string();
    for cut in [String::new(), whole[..vars].to_string(), cut_in_vars] {
        std::fs::write(&conf, &cut).unwrap();
        let _ = std::fs::remove_file(node.dir.join("node.log"));
        let why = node
            .try_spawn()
            .expect_err("started on a nodes.conf cut short");
        assert!(
            why.contains("is unreadable") && (why.contains("incomplete") || why.contains("empty")),
            "{why}"
        );
        node.kill();
        assert_eq!(std::fs::read_to_string(&conf).unwrap(), cut);
    }
    std::fs::write(&conf, &whole).unwrap();
    node.spawn();
    assert_eq!(node.my_row()[8..], ["0-99".to_string()]);
}

/// nodes.conf keeps its format: a file KiviDB 1.2 wrote (`KIVIDB_1_2_BIN`)
/// loads in this release, as the same node with the same slots and peers,
/// and one this release wrote loads in 1.2.
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn nodes_conf_is_read_by_1_2_and_reads_its_files() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let old = [("KIVIDB_TEST_NODE_BIN", bin.as_str())];
    let (mut nodes, _) = form_cluster_with_env(2, &old);
    let version = nodes[0].conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    let ids: Vec<String> = nodes.iter().map(Node::id).collect();
    for node in &nodes {
        wait_until("1.2 to save its peer", Duration::from_secs(15), || {
            ids.iter().all(|id| saved_in(node, id))
        });
    }
    let rows = |node: &Node| {
        node.conn()
            .cmd(&["CLUSTER", "NODES"])
            .text()
            .lines()
            .count()
    };
    for env in [
        Vec::new(),
        old.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    ] {
        stop_all(&mut nodes, Stop::Kill);
        for node in nodes.iter_mut() {
            node.env = env.clone();
            node.spawn();
        }
        wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 2);
        for (node, id) in nodes.iter().zip(&ids) {
            assert_eq!(&node.id(), id);
            assert_eq!(rows(node), 2);
        }
    }
}

/// `cluster-announce-hostname` and `cluster-preferred-endpoint-type`, as in
/// Redis 7: every node learns every hostname, CLUSTER NODES, SLOTS and
/// SHARDS show them, and with `hostname` preferred clients are redirected by
/// hostname. A restarted node remembers the hostnames it had learnt.
#[test]
fn nodes_announce_hostnames_and_clients_can_be_sent_by_them() {
    let (mut nodes, ranges) = form_cluster(3);
    let host = |i: usize| format!("node-{i}.cluster.example");
    for (i, node) in nodes.iter().enumerate() {
        let r = node
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-announce-hostname", &host(i)]);
        assert!(r.is_ok(), "{r:?}");
    }
    let bad = nodes[0]
        .conn()
        .cmd(&["CONFIG", "SET", "cluster-announce-hostname", "no,commas"]);
    assert!(bad.err().is_some(), "{bad:?}");
    wait_until(
        "every node to learn every hostname",
        Duration::from_secs(15),
        || {
            nodes.iter().all(|n| {
                let text = n.conn().cmd(&["CLUSTER", "NODES"]).text();
                (0..3).all(|i| text.contains(&format!(",{} ", host(i))))
            })
        },
    );

    // The address stays the default endpoint; the hostname is extra.
    let mut c = nodes[0].conn();
    let slots = c.cmd(&["CLUSTER", "SLOTS"]);
    let first = &slots.array()[0].array()[2];
    assert_eq!(first.array()[0].text(), "127.0.0.1");
    let meta = first.array()[3].array();
    assert_eq!(meta[0].text(), "hostname");
    assert!(meta[1].text().starts_with("node-"));

    assert!(
        c.cmd(&[
            "CONFIG",
            "SET",
            "cluster-preferred-endpoint-type",
            "hostname"
        ])
        .is_ok()
    );
    assert_eq!(
        c.cmd(&["CONFIG", "GET", "cluster-preferred-endpoint-type"])
            .array()[1]
            .text(),
        "hostname"
    );
    let key = key_in(ranges[1].0..=ranges[1].1, "h");
    let moved = c.cmd(&["GET", &key]).err().unwrap().to_string();
    assert!(
        moved.ends_with(&format!(" {}:{}", host(1), nodes[1].port)),
        "{moved}"
    );
    let slots = c.cmd(&["CLUSTER", "SLOTS"]);
    let first = &slots.array()[0].array()[2];
    assert!(first.array()[0].text().starts_with("node-"));
    let meta = first.array()[3].array();
    assert_eq!(meta[0].text(), "ip");
    assert_eq!(meta[1].text(), "127.0.0.1");
    fn texts(r: &Resp, out: &mut Vec<String>) {
        match r {
            Resp::Array(items) => items.iter().for_each(|i| texts(i, out)),
            Resp::Bulk(b) => out.push(String::from_utf8_lossy(b).into_owned()),
            _ => {}
        }
    }
    let mut shards = Vec::new();
    texts(&c.cmd(&["CLUSTER", "SHARDS"]), &mut shards);
    assert!(
        shards.iter().any(|s| s == "hostname") && shards.contains(&host(2)),
        "{shards:?}"
    );

    // Remembered over a restart, before any peer has been heard from again;
    // its own, as Redis, from its config file. The peers' hostnames are
    // remembered once nodes.conf has them: a thread of their own saves it,
    // some time after they were learnt, and on a busy machine that was after
    // the kill below. The node then came back without them (#338).
    assert!(nodes[2].conn().cmd(&["CONFIG", "REWRITE"]).is_ok());
    let conf = nodes[2].dir.join("nodes.conf");
    wait_until(
        "node 2 to save the hostnames it learnt",
        Duration::from_secs(15),
        || {
            let saved = std::fs::read_to_string(&conf).unwrap_or_default();
            // `,<hostname>,shard-id=<id>`, as Redis writes it (#563).
            (0..2).all(|i| saved.contains(&format!(",{},shard-id=", host(i))))
        },
    );
    nodes[2].restart();
    let text = nodes[2].conn().cmd(&["CLUSTER", "NODES"]).text();
    assert!(text.contains(&format!(",{} ", host(0))), "{text}");
    assert!(text.contains(&format!(",{} ", host(1))), "{text}");
    assert!(text.contains(&format!(",{} ", host(2))), "{text}");
}

/// A node bound to a wildcard address, with no `cluster-announce-ip`, keeps
/// the address it had learnt for itself over a restart, as Redis keeps the
/// one in nodes.conf. It used to start again from a `127.0.0.1` guess, give
/// that as its own address in `CLUSTER SLOTS` until it next reached a peer,
/// and save it over the one it had learnt (#307). Alone, as here, it
/// reaches no peer, so the guess stayed.
#[test]
fn a_restarted_node_keeps_the_address_it_had_learnt() {
    let mut node = Node::start(&["--bind", "0.0.0.0"]);
    assert!(
        node.conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"])
            .is_ok()
    );
    let own_ip = |node: &Node| node.my_row()[1].split(':').next().unwrap().to_string();
    assert_eq!(own_ip(&node), "127.0.0.1");

    // As if it had reached a peer on another host from 10.1.2.3.
    node.kill();
    let conf = node.dir.join("nodes.conf");
    let text: String = std::fs::read_to_string(&conf)
        .unwrap()
        .lines()
        .map(|line| {
            if line.contains("myself") {
                line.replacen("127.0.0.1:", "10.1.2.3:", 1) + "\n"
            } else {
                line.to_string() + "\n"
            }
        })
        .collect();
    assert!(text.contains("10.1.2.3:"), "{text}");
    std::fs::write(&conf, text).unwrap();

    node.spawn();
    assert_eq!(own_ip(&node), "10.1.2.3", "{}", node.log());
    let slots = node.conn().cmd(&["CLUSTER", "SLOTS"]);
    assert_eq!(slots.array()[0].array()[2].array()[0].text(), "10.1.2.3");
    let saved = std::fs::read_to_string(&conf).unwrap();
    assert!(
        saved
            .lines()
            .any(|l| l.contains("myself") && l.contains("10.1.2.3:")),
        "{saved}"
    );
}

/// `cluster-announce-client-port`: what clients are told to connect to,
/// where it is not the port nodes reach each other on (a NodePort, a load
/// balancer that maps ports) (#110). Redirects, `CLUSTER SLOTS`, `SHARDS` and
/// `NODES` give it; the cluster itself keeps working on the real ports.
#[test]
fn nodes_announce_a_client_port_of_their_own() {
    let (nodes, ranges) = form_cluster(3);
    let r = nodes[1]
        .conn()
        .cmd(&["CONFIG", "SET", "cluster-announce-client-port", "30001"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(
        nodes[1]
            .conn()
            .cmd(&["CONFIG", "GET", "cluster-announce-client-port"])
            .array()[1]
            .text(),
        "30001"
    );
    let mut c = nodes[0].conn();
    let key = key_in(ranges[1].0..=ranges[1].1, "cp");
    wait_until(
        "the others to tell clients the new port",
        Duration::from_secs(15),
        || {
            c.cmd(&["GET", &key])
                .err()
                .is_some_and(|e| e.ends_with(" 127.0.0.1:30001"))
        },
    );
    fn texts(r: &Resp, out: &mut Vec<String>) {
        match r {
            Resp::Array(items) => items.iter().for_each(|i| texts(i, out)),
            Resp::Bulk(b) => out.push(String::from_utf8_lossy(b).into_owned()),
            Resp::Int(n) => out.push(n.to_string()),
            _ => {}
        }
    }
    let mut slots = Vec::new();
    texts(&c.cmd(&["CLUSTER", "SLOTS"]), &mut slots);
    assert!(slots.contains(&"30001".to_string()), "{slots:?}");
    let mut shards = Vec::new();
    texts(&c.cmd(&["CLUSTER", "SHARDS"]), &mut shards);
    assert!(shards.contains(&"30001".to_string()), "{shards:?}");
    let text = c.cmd(&["CLUSTER", "NODES"]).text();
    assert!(
        text.contains(&format!("{} 127.0.0.1:30001@", nodes[1].id())),
        "{text}"
    );
    // The cluster itself still reaches it on its real port.
    assert_eq!(nodes[1].cluster_info("cluster_state"), "ok");
    assert_eq!(nodes[0].cluster_info("cluster_state"), "ok");

    // Back to none: the client port again.
    assert!(
        nodes[1]
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-announce-client-port", "0"])
            .is_ok()
    );
    let real = format!(" 127.0.0.1:{}", nodes[1].port);
    wait_until(
        "clients to be sent to the real port again",
        Duration::from_secs(15),
        || {
            c.cmd(&["GET", &key])
                .err()
                .is_some_and(|e| e.ends_with(&real))
        },
    );
}

/// Every bulk string and integer in a reply, as text.
fn reply_texts(r: &Resp) -> Vec<String> {
    fn walk(r: &Resp, out: &mut Vec<String>) {
        match r {
            Resp::Array(items) => items.iter().for_each(|i| walk(i, out)),
            Resp::Map(pairs) => pairs.iter().for_each(|(k, v)| {
                walk(k, out);
                walk(v, out);
            }),
            Resp::Bulk(b) => out.push(String::from_utf8_lossy(b).into_owned()),
            Resp::Int(n) => out.push(n.to_string()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(r, &mut out);
    out
}

/// `cluster-announce-client-ipv4` and `-ipv6` (#847): what a client connected
/// over IPv4, or over IPv6, is told to reach a node at, where it is not the
/// address nodes use between themselves (Valkey 8). Set at start and with
/// `CONFIG SET`, they reach the other nodes in the node's own heartbeats;
/// redirects, `CLUSTER SLOTS` (a replica's entry too), `SHARDS` and `NODES`
/// give each client its family's, and the node's own address where none is
/// set for it. The bus keeps using the node's address. Each check after a
/// change waits for it: the other nodes learn it at their own pace.
#[test]
fn nodes_announce_client_addresses_of_their_own() {
    // Listening on every IPv4 and every IPv6 address, so that a client can
    // come over either; each is told the address for its own family.
    let args = ["--bind", "* ::*", "--cluster-announce-ip", "127.0.0.1"];
    let nodes = vec![
        Node::start(&args),
        Node::start(&[&args[..], &["--cluster-announce-client-ipv4", "10.0.0.1"]].concat()),
        Node::start(&args),
    ];
    let (nodes, ranges) = form_cluster_of(nodes);
    // A replica of node 1 with an IPv4 client address of its own.
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &[&args[..], &["--cluster-announce-client-ipv4", "10.0.0.11"]].concat(),
        &[],
    );
    let (port, replica_port) = (nodes[1].port, replica.port);
    let key = key_in(ranges[1].0..=ranges[1].1, "cip");
    let (mut v4, mut v6) = (nodes[0].conn(), Conn::connect_v6(nodes[0].port));
    let real = format!(" 127.0.0.1:{port}");
    let ends_with = |r: &Resp, tail: &str| r.err().is_some_and(|e| e.ends_with(tail));

    // Set at start; no IPv6 one yet, so an IPv6 client is told the node's
    // address.
    let moved_v4 = format!(" 10.0.0.1:{port}");
    wait_until(
        "the others to tell clients the address set at start",
        Duration::from_secs(15),
        || {
            ends_with(&v4.cmd(&["GET", &key]), &moved_v4)
                && ends_with(&v6.cmd(&["GET", &key]), &real)
        },
    );

    // Set at run time.
    let r = nodes[1]
        .conn()
        .cmd(&["CONFIG", "SET", "cluster-announce-client-ipv6", "fd00::1"]);
    assert!(r.is_ok(), "{r:?}");
    let moved_v6 = format!(" fd00::1:{port}");
    wait_until(
        "the others to tell IPv6 clients the address set at run time",
        Duration::from_secs(15),
        || {
            ends_with(&v6.cmd(&["GET", &key]), &moved_v6)
                && ends_with(&v4.cmd(&["GET", &key]), &moved_v4)
        },
    );
    let config = |name: &str| nodes[1].conn().cmd(&["CONFIG", "GET", name]).array()[1].text();
    assert_eq!(config("cluster-announce-client-ipv4"), "10.0.0.1");
    assert_eq!(config("cluster-announce-client-ipv6"), "fd00::1");

    // ASK too: a slot of node 0's on its way to node 1, and a key node 0
    // does not have. Node 0 knows node 1's addresses by now.
    let slot = ranges[0].0.to_string();
    let ask_key = key_in(ranges[0].0..=ranges[0].0, "ask");
    let (id0, id1) = (nodes[0].id(), nodes[1].id());
    let r = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &id0]);
    assert!(r.is_ok(), "{r:?}");
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &id1]);
    assert!(r.is_ok(), "{r:?}");
    for (c, want) in [(&mut v4, &moved_v4), (&mut v6, &moved_v6)] {
        let e = c.cmd(&["GET", &ask_key]);
        assert!(
            e.err()
                .is_some_and(|e| e.starts_with("ASK ") && e.ends_with(want.as_str())),
            "{e:?}"
        );
    }
    for node in &nodes[..2] {
        let r = node.conn().cmd(&["CLUSTER", "SETSLOT", &slot, "STABLE"]);
        assert!(r.is_ok(), "{r:?}");
    }

    // CLUSTER SLOTS (the replica's entry too), SHARDS and NODES: each client
    // its family's address; the replica has no IPv6 one, so its address.
    let replica_v4 = format!("10.0.0.11:{replica_port}");
    for (c, want, not, replica_want) in [
        (&mut v4, "10.0.0.1", "fd00::1", replica_v4.clone()),
        (
            &mut v6,
            "fd00::1",
            "10.0.0.1",
            format!("127.0.0.1:{replica_port}"),
        ),
    ] {
        wait_until(
            "the replica's address to reach node 0",
            Duration::from_secs(15),
            || {
                c.cmd(&["CLUSTER", "NODES"])
                    .text()
                    .contains(&format!("{replica_want}@"))
            },
        );
        let slots = reply_texts(&c.cmd(&["CLUSTER", "SLOTS"]));
        assert!(slots.iter().any(|t| t == want), "{slots:?}");
        assert!(!slots.iter().any(|t| t == not), "{slots:?}");
        let (rip, rport) = replica_want.rsplit_once(':').unwrap();
        assert!(
            slots.windows(2).any(|w| w[0] == rip && w[1] == rport),
            "replica entry {replica_want}: {slots:?}"
        );
        let shards = reply_texts(&c.cmd(&["CLUSTER", "SHARDS"]));
        assert!(
            shards.iter().filter(|t| *t == want).count() >= 2,
            "ip and endpoint: {shards:?}"
        );
        let text = c.cmd(&["CLUSTER", "NODES"]).text();
        assert!(text.contains(&format!("{want}:{port}@")), "{text}");
        // The others keep their own address.
        assert!(
            text.contains(&format!("127.0.0.1:{}@", nodes[2].port)),
            "{text}"
        );
    }
    // The node's own view of itself says the same.
    let mine = Conn::connect_v6(nodes[1].port)
        .cmd(&["CLUSTER", "NODES"])
        .text();
    assert!(mine.contains(&format!("fd00::1:{port}@")), "{mine}");

    // With `cluster-preferred-endpoint-type hostname`, the endpoint is `?`
    // (no hostname), and the `ip` metadata of CLUSTER SLOTS carries the
    // client address.
    for node in &nodes {
        let r = node.conn().cmd(&[
            "CONFIG",
            "SET",
            "cluster-preferred-endpoint-type",
            "hostname",
        ]);
        assert!(r.is_ok(), "{r:?}");
    }
    for (c, want) in [(&mut v4, "10.0.0.1"), (&mut v6, "fd00::1")] {
        let slots = reply_texts(&c.cmd(&["CLUSTER", "SLOTS"]));
        assert!(
            slots.windows(2).any(|w| w[0] == "ip" && w[1] == want),
            "ip metadata {want}: {slots:?}"
        );
        let shards = reply_texts(&c.cmd(&["CLUSTER", "SHARDS"]));
        assert!(
            shards.windows(2).any(|w| w[0] == "ip" && w[1] == want),
            "{shards:?}"
        );
    }
    for node in &nodes {
        let r = node
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-preferred-endpoint-type", "ip"]);
        assert!(r.is_ok(), "{r:?}");
    }

    // A bad address is refused, as Valkey words it; nothing changes.
    let bad = nodes[1]
        .conn()
        .cmd(&["CONFIG", "SET", "cluster-announce-client-ipv4", "fd00::1"]);
    assert!(
        bad.err()
            .is_some_and(|e| e.contains("Invalid IPv4 address")),
        "{bad:?}"
    );
    let bad = nodes[1]
        .conn()
        .cmd(&["CONFIG", "SET", "cluster-announce-client-ipv6", "10.0.0.1"]);
    assert!(
        bad.err()
            .is_some_and(|e| e.contains("Invalid IPv6 address")),
        "{bad:?}"
    );
    assert_eq!(config("cluster-announce-client-ipv4"), "10.0.0.1");

    // The cluster itself still reaches it at its address.
    for node in &nodes {
        assert_eq!(node.cluster_info("cluster_state"), "ok");
    }

    // Empty unsets: the node's address again, for both families, and it
    // stays so (nothing brings the old ones back, as gossip once could).
    for name in [
        "cluster-announce-client-ipv4",
        "cluster-announce-client-ipv6",
    ] {
        assert!(nodes[1].conn().cmd(&["CONFIG", "SET", name, ""]).is_ok());
    }
    let back = |v4: &mut Conn, v6: &mut Conn| {
        ends_with(&v4.cmd(&["GET", &key]), &real) && ends_with(&v6.cmd(&["GET", &key]), &real)
    };
    for node in [&nodes[0], &nodes[2]] {
        let (mut a, mut b) = (node.conn(), Conn::connect_v6(node.port));
        wait_until(
            "clients to be told the node's address again",
            Duration::from_secs(15),
            || back(&mut a, &mut b),
        );
    }
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        assert!(back(&mut v4, &mut v6), "an old address came back");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A bad `cluster-announce-client-ipv4` or `-ipv6` stops the node at start,
/// as in Valkey.
#[test]
fn a_bad_client_address_is_refused_at_start() {
    for (name, value, want) in [
        (
            "--cluster-announce-client-ipv4",
            "::1",
            "Invalid IPv4 address",
        ),
        (
            "--cluster-announce-client-ipv6",
            "10.0.0.1",
            "Invalid IPv6 address",
        ),
    ] {
        let port = cluster_port().to_string();
        let out = Command::new(env!("CARGO_BIN_EXE_kividb"))
            .args(["--port", &port, "--cluster-enabled", "yes", name, value])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{name} {value}");
        let text = String::from_utf8_lossy(&out.stderr).into_owned()
            + &String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(want), "{text}");
    }
}

/// A KiviDB 1.2 node (`KIVIDB_1_2_BIN`) in a cluster with nodes that announce
/// client addresses (#847): it ignores the `cip4=` token, and goes on
/// telling clients the node's address; the new nodes tell theirs; the
/// cluster stays up, and each node routes to the others.
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn a_1_2_node_beside_nodes_that_announce_client_addresses() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let old = [("KIVIDB_TEST_NODE_BIN", bin.as_str())];
    let nodes = vec![
        Node::start(&[]),
        Node::start(&["--cluster-announce-client-ipv4", "10.0.0.1"]),
        Node::start_with_env(&[], &old),
    ];
    let (nodes, ranges) = form_cluster_of(nodes);
    let version = nodes[2].conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    let port = nodes[1].port;
    let key = key_in(ranges[1].0..=ranges[1].1, "mixed");
    // The new node tells clients the address node 1 announces.
    let mut new = nodes[0].conn();
    let announced = format!(" 10.0.0.1:{port}");
    wait_until(
        "the new node to tell clients the announced address",
        Duration::from_secs(15),
        || {
            new.cmd(&["GET", &key])
                .err()
                .is_some_and(|e| e.ends_with(&announced))
        },
    );
    // The 1.2 node ignores it, and tells the node's address.
    let e = nodes[2].conn().cmd(&["GET", &key]);
    assert!(
        e.err()
            .is_some_and(|e| e.ends_with(&format!(" 127.0.0.1:{port}"))),
        "{e:?}"
    );
    // Each way, the cluster works: every node up, and keys served where they
    // are.
    for node in &nodes {
        assert_eq!(node.cluster_info("cluster_state"), "ok");
        assert_eq!(node.cluster_info("cluster_known_nodes"), "3");
    }
    for (i, node) in nodes.iter().enumerate() {
        let k = key_in(ranges[i].0..=ranges[i].1, "own");
        assert!(node.conn().cmd(&["SET", &k, "v"]).is_ok());
    }
    // A change at run time reaches the 1.2 node's peers, and leaves it be.
    let r = nodes[1]
        .conn()
        .cmd(&["CONFIG", "SET", "cluster-announce-client-ipv4", "10.0.0.2"]);
    assert!(r.is_ok(), "{r:?}");
    let announced = format!(" 10.0.0.2:{port}");
    wait_until(
        "the new address to reach the new node",
        Duration::from_secs(15),
        || {
            new.cmd(&["GET", &key])
                .err()
                .is_some_and(|e| e.ends_with(&announced))
        },
    );
    assert_eq!(nodes[2].cluster_info("cluster_state"), "ok");
}

/// `CONFIG GET` while this node's entry in the node table is being written
/// does not stop the node. It read the table twice in one statement, still
/// holding the first read when it took the second, and a writer that queued
/// in between waited for the first while the second waited for the writer:
/// for good, and every command that reads the topology queued behind them.
/// In a cluster the writer is the bus, on every heartbeat; the operator asks
/// `CONFIG GET cluster-announce-hostname` of every node it looks after. Here
/// `CONFIG SET cluster-announce-client-port` writes, to hit it in seconds.
#[test]
fn config_get_while_the_node_table_is_written_does_not_hang_the_node() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    let node = Node::start(&[]);
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicU64::new(0));
    let mut workers = Vec::new();
    for i in 0..8 {
        let (stop, done, port) = (Arc::clone(&stop), Arc::clone(&done), node.port);
        workers.push(std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            let mut n = 0u64;
            while !stop.load(Ordering::Relaxed) {
                n += 1;
                let port = (30_000 + n % 2).to_string();
                let args: &[&str] = if i % 4 == 0 {
                    &["CONFIG", "SET", "cluster-announce-client-port", &port]
                } else {
                    &["CONFIG", "GET", "cluster-announce-hostname"]
                };
                // A reply that does not come (10 s) ends the loop.
                if c.try_cmd(args).is_err() {
                    return;
                }
                done.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }
    std::thread::sleep(Duration::from_secs(5));
    stop.store(true, Ordering::Relaxed);
    for w in workers {
        let _ = w.join();
    }
    let mut c = Conn::connect(node.port);
    c.stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let info = c.try_cmd(&["CLUSTER", "INFO"]);
    assert!(
        info.is_ok(),
        "the node stopped answering after {} commands: {info:?}",
        done.load(Ordering::Relaxed)
    );
    assert_eq!(c.cmd(&["PING"]), Resp::Simple("PONG".into()));
}

/// Heartbeats go over one connection per peer, kept open (#112): pinging
/// every peer every second used to open a new connection each time, N x
/// (N - 1) a second across the cluster. A peer that restarts is reached
/// again on a new one.
#[test]
fn heartbeats_reuse_one_connection_per_peer() {
    let (mut nodes, _) = form_cluster(6);
    let stat = |n: &Node, f: &str| -> u64 { n.cluster_info(f).parse().unwrap_or(0) };
    // Let every link come up.
    std::thread::sleep(Duration::from_secs(3));
    let (connects, sent) = (
        stat(&nodes[0], "cluster_stats_bus_connects"),
        stat(&nodes[0], "cluster_stats_messages_sent"),
    );
    std::thread::sleep(Duration::from_secs(5));
    let new_connects = stat(&nodes[0], "cluster_stats_bus_connects") - connects;
    let new_messages = stat(&nodes[0], "cluster_stats_messages_sent") - sent;
    // Five peers, five seconds: 25 pings, on connections already open.
    assert!(new_messages >= 20, "{new_messages} messages sent");
    assert!(
        new_connects <= 2,
        "{new_connects} connections opened in 5 s"
    );

    nodes[3].restart();
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 6);
    wait_until(
        "the restarted node to be heard from again",
        Duration::from_secs(20),
        || {
            let id = nodes[3].id();
            nodes[0]
                .conn()
                .cmd(&["CLUSTER", "NODES"])
                .text()
                .lines()
                .find(|l| l.starts_with(&id))
                .is_some_and(|l| !l.contains("fail"))
        },
    );
}

/// `cluster-bus-secret`: nodes that share it form a cluster; a node with
/// another secret, or none, is never let onto the bus, so a MEET with it
/// goes nowhere. With a secret, protected mode lets a node start.
#[test]
fn only_nodes_with_the_bus_secret_join() {
    let with = |secret: &str| {
        Node::start(&[
            "--cluster-bus-secret",
            secret,
            "--cluster-bus-port-protected-mode",
            "yes",
        ])
    };
    let a = with("shared-s3cret");
    let b = with("shared-s3cret");
    assert!(
        a.conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "8191"])
            .is_ok()
    );
    assert!(
        b.conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", "8192", "16383"])
            .is_ok()
    );
    let meet = |from: &Node, to: &Node| {
        from.conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &to.port.to_string()])
    };
    assert!(meet(&a, &b).is_ok());
    wait_cluster_ok(&[&a, &b], 2);
    let secret = a.conn().cmd(&["CONFIG", "GET", "cluster-bus-secret"]);
    assert_eq!(secret.array()[1].text(), "**redacted**");

    let wrong = with("another-secret");
    let none = Node::start(&[]);
    assert!(meet(&a, &wrong).is_ok());
    assert!(meet(&a, &none).is_ok());
    assert!(meet(&wrong, &a).is_ok());
    assert!(meet(&none, &b).is_ok());
    std::thread::sleep(Duration::from_millis(3 * NODE_TIMEOUT_MS));
    for node in [&a, &b] {
        assert_eq!(node.cluster_info("cluster_known_nodes"), "2");
        assert_eq!(node.cluster_info("cluster_state"), "ok");
    }
    for node in [&wrong, &none] {
        assert_eq!(node.cluster_info("cluster_known_nodes"), "1");
    }
    assert!(a.log().contains("Refused a bus connection"), "{}", a.log());
}

/// An index made, or dropped, on one master is made or dropped on all of
/// them, so that each indexes its own keys; a search answers from the keys
/// of the node it is sent to. A repeat fills in a node that lacks it.
#[test]
fn index_definitions_reach_every_master() {
    let (nodes, ranges) = form_cluster(3);
    let lists = |name: &str| {
        nodes.iter().all(|n| {
            n.conn()
                .cmd(&["FT._LIST"])
                .array()
                .iter()
                .any(|i| i.text() == name)
        })
    };
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "docs",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "title",
        "TEXT",
    ]);
    assert!(r.is_ok(), "{r:?}");
    assert!(lists("docs"));

    // Each master indexes the keys it holds.
    for (node, range) in nodes.iter().zip(&ranges) {
        let key = key_in(range.0..=range.1, "doc");
        let r = node.conn().cmd(&["HSET", &key, "title", "hello"]);
        assert_eq!(r.int(), 1, "{r:?}");
    }
    // A search sent to any of them is answered from all of them.
    for node in &nodes {
        let found = node.conn().cmd(&["FT.SEARCH", "docs", "hello"]);
        assert_eq!(found.array()[0].int(), 3, "{found:?}");
    }

    // Made on one node only, as by a node that missed it ...
    let mut lone = nodes[2].conn();
    assert!(
        lone.cmd(&["CLIENT", "SETNAME", "kividb-cluster-ddl"])
            .is_ok()
    );
    assert!(
        lone.cmd(&["FT.CREATE", "late", "ON", "HASH", "SCHEMA", "f", "TEXT"])
            .is_ok()
    );
    assert!(!lists("late"));
    // ... and filled in elsewhere by a repeat, wherever it is run.
    let r = nodes[0]
        .conn()
        .cmd(&["FT.CREATE", "late", "ON", "HASH", "SCHEMA", "f", "TEXT"]);
    assert!(r.is_ok(), "{r:?}");
    assert!(lists("late"));
    let again = nodes[2]
        .conn()
        .cmd(&["FT.CREATE", "late", "ON", "HASH", "SCHEMA", "f", "TEXT"]);
    assert!(again.err().is_some_and(|e| e.contains("already exists")));

    let r = nodes[1].conn().cmd(&["FT.DROPINDEX", "docs"]);
    assert!(r.is_ok(), "{r:?}");
    assert!(nodes.iter().all(|n| {
        n.conn()
            .cmd(&["FT._LIST"])
            .array()
            .iter()
            .all(|i| i.text() != "docs")
    }));
}

/// `FT.DROPINDEX … DD` run on one master deletes the documents every
/// master holds, and only those. Asked again, of an index every master has
/// dropped, a node answers as Redis 8 does, and the others' same answer is
/// not taken for a failure to apply it.
#[test]
fn dropindex_dd_deletes_the_documents_on_every_master() {
    let (nodes, ranges) = form_cluster(3);
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "dd",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "dd:",
        "SCHEMA",
        "title",
        "TEXT",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let mut keys = Vec::new();
    for (node, range) in nodes.iter().zip(&ranges) {
        let doc = key_in(range.0..=range.1, "dd");
        let kept = key_in(range.0..=range.1, "kept");
        assert_eq!(node.conn().cmd(&["HSET", &doc, "title", "hi"]).int(), 1);
        assert_eq!(node.conn().cmd(&["HSET", &kept, "title", "hi"]).int(), 1);
        keys.push((doc, kept));
    }

    let r = nodes[1].conn().cmd(&["FT.DROPINDEX", "dd", "DD"]);
    assert!(r.is_ok(), "{r:?}");
    for (node, (doc, kept)) in nodes.iter().zip(&keys) {
        assert_eq!(node.conn().cmd(&["EXISTS", doc]).int(), 0, "{doc}");
        assert_eq!(node.conn().cmd(&["EXISTS", kept]).int(), 1, "{kept}");
    }

    let r = nodes[2].conn().cmd(&["FT.DROPINDEX", "dd"]);
    assert_eq!(
        r.err(),
        Some("SEARCH_INDEX_NOT_FOUND Index not found: dd"),
        "{r:?}"
    );
}

// ── Failover ──────────────────────────────────────────────────────────────────

/// The whole arc: a master dies, the other masters agree it has failed, its
/// replica is elected and takes the slots, the cluster comes back up with the
/// data intact — and when the old master returns, it finds it has been
/// replaced and rejoins as a replica instead of serving a stale dataset.
#[test]
fn failover_promotes_the_replica_and_the_old_master_rejoins_as_a_replica() {
    let (mut nodes, ranges) = form_cluster(3);
    let replica = add_replica(&nodes, &nodes[0]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }

    let key = key_in(ranges[0].0..=ranges[0].1, "f");
    let ttl_key = key_in(ranges[0].0..=ranges[0].1, "fttl");
    assert!(nodes[0].conn().cmd(&["SET", &key, "precious"]).is_ok());
    assert!(
        nodes[0]
            .conn()
            .cmd(&["SET", &ttl_key, "v", "EX", "1000"])
            .is_ok()
    );
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    let old_master_id = nodes[0].id();
    nodes[0].kill();

    // While the master is down and nobody has replaced it, the cluster is
    // down — not "ok" with clients redirected to a dead address.
    wait_until(
        "survivors to notice the failure",
        Duration::from_secs(20),
        || nodes[1].cluster_info("cluster_slots_fail") != "0" || replica.is_master(),
    );

    wait_until(
        "the replica to be promoted",
        Duration::from_secs(30),
        || replica.is_master(),
    );
    wait_until(
        "the cluster to be up again",
        Duration::from_secs(30),
        || {
            [&nodes[1], &nodes[2], &replica]
                .iter()
                .all(|n| n.cluster_info("cluster_state") == "ok")
        },
    );
    assert_eq!(replica.repl_info("role").as_deref(), Some("master"));

    // The promoted replica has the data, TTLs included, and takes writes.
    assert_eq!(replica.conn().cmd(&["GET", &key]).text(), "precious");
    let ttl = replica.conn().cmd(&["TTL", &ttl_key]).int();
    assert!((1..=1000).contains(&ttl), "TTL after failover was {ttl}");
    assert!(replica.conn().cmd(&["SET", &key, "after-failover"]).is_ok());

    // Everyone redirects that slot to the new master.
    let reply = nodes[1].conn().cmd(&["GET", &key]);
    assert_eq!(
        reply.err().expect("a redirect"),
        format!("MOVED {} 127.0.0.1:{}", slot_of(&key), replica.port)
    );

    // The old master comes back.
    nodes[0].spawn();
    wait_until(
        "the old master to rejoin as a replica of the new one",
        Duration::from_secs(40),
        || {
            !nodes[0].is_master()
                && nodes[0].repl_info("master_link_status").as_deref() == Some("up")
        },
    );
    assert_eq!(nodes[0].id(), old_master_id, "it keeps its identity");
    assert_eq!(
        nodes[0].my_row()[3],
        replica.id(),
        "and follows the new master"
    );
    // It no longer has the FAIL flag in anyone's view...
    wait_until(
        "FAIL to be cleared everywhere",
        Duration::from_secs(20),
        || {
            [&nodes[1], &nodes[2], &replica].iter().all(|n| {
                n.conn()
                    .cmd(&["CLUSTER", "NODES"])
                    .text()
                    .lines()
                    .find(|l| l.starts_with(&old_master_id))
                    .is_some_and(|l| !l.contains("fail"))
            })
        },
    );
    // ...and it has the new master's data, not its own stale copy.
    let mut c = nodes[0].conn();
    assert!(c.cmd(&["READONLY"]).is_ok());
    assert_eq!(c.cmd(&["GET", &key]).text(), "after-failover");
}

/// After a failover, the failed master's other replica carries on from the
/// new master by a partial resync, not a full one (#109): the new master
/// keeps the old stream's id as its second, and has kept, as a replica, the
/// stream it read.
#[test]
fn after_a_failover_the_other_replica_is_continued_not_resynced() {
    let (mut nodes, ranges) = form_cluster(3);
    let a = add_replica(&nodes, &nodes[0]);
    let b = add_replica(&nodes, &nodes[0]);
    {
        let all: Vec<&Node> = nodes.iter().chain([&a, &b]).collect();
        wait_cluster_ok(&all, 5);
    }
    let range = ranges[0].0..=ranges[0].1;
    let keys: Vec<String> = (0..200)
        .map(|i| key_in(range.clone(), &format!("cont{i}")))
        .collect();
    for k in &keys {
        assert!(nodes[0].conn().cmd(&["SET", k, "before"]).is_ok());
    }
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);
    let old_id = nodes[0].repl_info("master_replid").unwrap();

    nodes[0].kill();
    wait_until("a replica to be promoted", Duration::from_secs(40), || {
        a.is_master() || b.is_master()
    });
    let (winner, other) = if a.is_master() { (&a, &b) } else { (&b, &a) };
    // The cluster view says master a moment before replication does.
    wait_until(
        "the new master to keep the old stream's id",
        Duration::from_secs(10),
        || winner.repl_info("master_replid2").as_deref() == Some(old_id.as_str()),
    );
    // Writes on the new master before the other replica is back with it.
    assert!(winner.conn().cmd(&["SET", &keys[0], "after"]).is_ok());

    wait_until(
        "the other replica to follow the new master",
        Duration::from_secs(40),
        || {
            other.repl_info("master_link_status").as_deref() == Some("up")
                && other.my_row()[3] == winner.id()
        },
    );
    let stats = winner.conn().cmd(&["INFO", "stats"]).text();
    assert_eq!(
        info_field(&stats, "sync_full").as_deref(),
        Some("0"),
        "{stats}"
    );
    assert_eq!(
        info_field(&stats, "sync_partial_ok").as_deref(),
        Some("1"),
        "{stats}"
    );
    wait_until(
        "the write after the failover to arrive",
        Duration::from_secs(10),
        || {
            let mut c = other.conn();
            c.cmd(&["READONLY"]);
            c.cmd(&["GET", &keys[0]]).text() == "after"
        },
    );
    let mut c = other.conn();
    assert!(c.cmd(&["READONLY"]).is_ok());
    for k in &keys[1..] {
        assert_eq!(c.cmd(&["GET", k]).text(), "before", "{k}");
    }
}

/// With two replicas, the one that has read further wins the election
/// (#107). Replica B is stopped while writes go on, the master dies, and B
/// comes back behind: it asks A how far A has read, and stands a second
/// later. Before, either could win, and B winning lost the writes it missed.
#[test]
fn the_replica_that_read_further_wins_the_election() {
    let (mut nodes, ranges) = form_cluster(3);
    let a = add_replica(&nodes, &nodes[0]);
    let mut b = add_replica(&nodes, &nodes[0]);
    {
        let all: Vec<&Node> = nodes.iter().chain([&a, &b]).collect();
        wait_cluster_ok(&all, 5);
    }

    b.kill();
    let range = ranges[0].0..=ranges[0].1;
    let keys: Vec<String> = (0..50)
        .map(|i| key_in(range.clone(), &format!("rank{i}")))
        .collect();
    for k in &keys {
        assert!(nodes[0].conn().cmd(&["SET", k, "v"]).is_ok());
    }
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    nodes[0].kill();
    b.spawn();
    wait_until("a replica to be promoted", Duration::from_secs(40), || {
        a.is_master() || b.is_master()
    });
    assert!(
        a.is_master() && !b.is_master(),
        "the replica that had read further must win"
    );
    // A node takes its slots a moment before it reports the cluster as up,
    // and answers CLUSTERDOWN until it does.
    wait_until(
        "the new master to report the cluster as up",
        Duration::from_secs(20),
        || a.cluster_info("cluster_state") == "ok",
    );
    for k in &keys {
        // It may answer CLUSTERDOWN for a moment after the promotion.
        wait_until(
            "the promoted replica to serve",
            Duration::from_secs(20),
            || a.conn().cmd(&["GET", k]) == Resp::Bulk(b"v".to_vec()),
        );
    }
}

/// Eight masters with two replicas each: once settled, heartbeats open no new
/// bus connections. When a master dies, one of its replicas takes over with
/// the highest config epoch, the other follows it, and the old master rejoins
/// as a replica.
#[test]
#[ignore = "starts 24 nodes"]
fn a_24_node_cluster_fails_over_and_the_old_master_rejoins() {
    const MASTERS: usize = 8;
    const REPLICAS_PER_MASTER: usize = 2;
    const VICTIM: usize = 3;
    const NODES: usize = MASTERS * (1 + REPLICAS_PER_MASTER);
    let (mut masters, mut ranges) = form_cluster(MASTERS);
    let mut replicas = Vec::new();
    for master in &masters {
        for _ in 0..REPLICAS_PER_MASTER {
            replicas.push(add_replica(&masters, master));
        }
    }
    let nodes_of = |n: &Node| n.conn().cmd(&["CLUSTER", "NODES"]).text();
    fn row<'a>(nodes: &'a str, id: &str) -> Option<Vec<&'a str>> {
        nodes
            .lines()
            .find(|l| l.starts_with(id))
            .map(|l| l.split(' ').collect())
    }
    let epoch = |n: &Node| -> u64 { n.my_row()[6].parse().unwrap() };
    {
        let all: Vec<&Node> = masters.iter().chain(&replicas).collect();
        wait_cluster_ok(&all, NODES);
        let pairs: Vec<(String, String)> = replicas
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id(), masters[i / REPLICAS_PER_MASTER].id()))
            .collect();
        wait_until(
            "every node to agree on who replicates whom",
            Duration::from_secs(30),
            || {
                all.iter().all(|n| {
                    let nodes = nodes_of(n);
                    pairs.iter().all(|(replica, master)| {
                        row(&nodes, replica)
                            .is_some_and(|r| r[2].contains("slave") && r[3] == master)
                    })
                })
            },
        );
        wait_until(
            "the masters to have distinct config epochs",
            Duration::from_secs(15),
            || {
                let mut epochs: Vec<u64> = masters.iter().map(epoch).collect();
                epochs.sort_unstable();
                epochs.dedup();
                epochs.len() == MASTERS
            },
        );

        // Measured before the failover, which rightly redials the dead node.
        let total = |f: &str| -> u64 {
            all.iter()
                .map(|n| n.cluster_info(f).parse::<u64>().unwrap_or(0))
                .sum()
        };
        // Let every link come up.
        std::thread::sleep(Duration::from_secs(2));
        let (connects, sent) = (
            total("cluster_stats_bus_connects"),
            total("cluster_stats_messages_sent"),
        );
        std::thread::sleep(Duration::from_secs(5));
        let new_connects = total("cluster_stats_bus_connects") - connects;
        let new_messages = total("cluster_stats_messages_sent") - sent;
        assert!(
            new_messages >= (NODES * (NODES - 1)) as u64,
            "{new_messages} messages sent in 5 s"
        );
        assert!(
            new_connects <= 2,
            "{new_connects} connections opened in 5 s"
        );
    }

    let (start, end) = ranges.remove(VICTIM);
    let keys: Vec<String> = (0..100)
        .map(|i| key_in(start..=end, &format!("big{i}")))
        .collect();
    let mut writer = masters[VICTIM].conn();
    for k in &keys {
        assert!(writer.cmd(&["SET", k, "v"]).is_ok());
    }
    let wait = REPLICAS_PER_MASTER.to_string();
    assert_eq!(
        writer.cmd(&["WAIT", &wait, "5000"]).int(),
        REPLICAS_PER_MASTER as i64
    );
    let its_replicas = VICTIM * REPLICAS_PER_MASTER..(VICTIM + 1) * REPLICAS_PER_MASTER;
    for replica in &replicas[its_replicas.clone()] {
        let mut c = replica.conn();
        assert!(c.cmd(&["READONLY"]).is_ok());
        for k in &keys {
            assert_eq!(c.cmd(&["GET", k]).text(), "v", "{k}");
        }
    }

    let mut victim = masters.remove(VICTIM);
    let pair: Vec<Node> = replicas.drain(its_replicas).collect();
    let elsewhere: Vec<String> = ranges.iter().map(|r| key_in(r.0..=r.1, "kept")).collect();
    for (m, k) in masters.iter().zip(&elsewhere) {
        assert!(m.conn().cmd(&["SET", k, "v"]).is_ok());
    }
    let victim_id = victim.id();
    let survivors: Vec<&Node> = masters.iter().chain(&replicas).chain(&pair).collect();

    victim.kill();
    let killed = Instant::now();
    wait_until(
        "every survivor to mark the master FAIL",
        Duration::from_secs(30),
        || {
            survivors.iter().all(|n| {
                row(&nodes_of(n), &victim_id).is_some_and(|r| r[2].split(',').any(|f| f == "fail"))
            })
        },
    );
    let detected = killed.elapsed();
    wait_until("a replica to be promoted", Duration::from_secs(30), || {
        pair.iter().any(Node::is_master)
    });
    let promoted = killed.elapsed();
    let (winner, other) = if pair[0].is_master() {
        (&pair[0], &pair[1])
    } else {
        (&pair[1], &pair[0])
    };
    let moved = format!("MOVED {} 127.0.0.1:{}", slot_of(&keys[0]), winner.port);
    wait_until(
        "every survivor to be up and send the slot to the new master",
        Duration::from_secs(30),
        || {
            survivors.iter().all(|n| {
                n.cluster_info("cluster_state") == "ok"
                    && (n.port == winner.port
                        || n.conn().cmd(&["GET", &keys[0]]).err() == Some(moved.as_str()))
            })
        },
    );
    let recovered = killed.elapsed();
    eprintln!(
        "24 nodes: FAIL everywhere after {detected:?}, replica promoted after {promoted:?}, \
         cluster up after {recovered:?}"
    );

    assert!(!other.is_master(), "only one replica is promoted");
    let won_at = epoch(winner);
    for m in &masters {
        let at = epoch(m);
        assert!(
            at < won_at,
            "{} is at config epoch {at}, the new master at {won_at}",
            m.port
        );
    }
    assert_eq!(winner.my_row()[8..], [format!("{start}-{end}")]);
    for k in &keys {
        assert_eq!(winner.conn().cmd(&["GET", k]).text(), "v", "{k}");
    }
    for (m, k) in masters.iter().zip(&elsewhere) {
        assert_eq!(m.conn().cmd(&["GET", k]).text(), "v", "{k}");
    }
    assert!(winner.conn().cmd(&["SET", &keys[0], "after"]).is_ok());

    wait_until(
        "the other replica to follow the new master",
        Duration::from_secs(40),
        || {
            other.repl_info("master_link_status").as_deref() == Some("up")
                && other.my_row()[3] == winner.id()
        },
    );
    wait_until(
        "the write after the failover to reach the other replica",
        Duration::from_secs(10),
        || {
            let mut c = other.conn();
            c.cmd(&["READONLY"]);
            c.cmd(&["GET", &keys[0]]).text() == "after"
        },
    );

    victim.spawn();
    wait_until(
        "the old master to rejoin as a replica of the new one",
        Duration::from_secs(40),
        || {
            !victim.is_master()
                && victim.repl_info("master_link_status").as_deref() == Some("up")
                && victim.my_row()[3] == winner.id()
        },
    );
    wait_until(
        "FAIL to be cleared everywhere",
        Duration::from_secs(20),
        || {
            survivors
                .iter()
                .all(|n| row(&nodes_of(n), &victim_id).is_some_and(|r| !r[2].contains("fail")))
        },
    );
    let mut c = victim.conn();
    assert!(c.cmd(&["READONLY"]).is_ok());
    assert_eq!(c.cmd(&["GET", &keys[0]]).text(), "after");
    let all: Vec<&Node> = survivors.into_iter().chain([&victim]).collect();
    wait_cluster_ok(&all, NODES);
}

/// `CLUSTER FAILOVER` on a replica of a healthy master swaps the two, and no
/// write the master acknowledged is lost in the handover.
#[test]
fn manual_failover_swaps_roles_without_losing_acknowledged_writes() {
    let (nodes, ranges) = form_cluster(3);
    let replica = add_replica(&nodes, &nodes[0]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let key = key_in(ranges[0].0..=ranges[0].1, "m");

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = counting_writer(&stop, &key, [nodes[0].port, replica.port]);

    std::thread::sleep(Duration::from_millis(500));
    // A manual failover is given up, safely, when the replica has not caught
    // up or won its election in the time the master holds writes for it: on
    // a machine busy with the rest of the suite, the voters' answers (each
    // synced to disk first) can be that slow. That is asked again, as an
    // operator would. Anything else that stops it fails the test: a master
    // that does not answer the request in time, as one did whose answer
    // waited on a worker thread blocked by a write held for the handoff.
    let logs = || {
        let logs: Vec<String> = nodes
            .iter()
            .chain(std::iter::once(&replica))
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect();
        logs.join("\n")
    };
    let given_up_in_time = || {
        let log = replica.log();
        log.matches("Manual failover abandoned: the election")
            .count()
            + log
                .matches("did not catch up with the master in time")
                .count()
    };
    const ATTEMPTS: usize = 3;
    let mut promoted = false;
    for attempt in 1..=ATTEMPTS {
        let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
        assert!(reply.is_ok(), "CLUSTER FAILOVER {attempt}: {reply:?}");
        // The replica has 5 s to catch up and win; the master holds writes
        // for 10.
        promoted = (0..150).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            replica.is_master()
        });
        if promoted {
            break;
        }
        assert_eq!(
            given_up_in_time(),
            attempt,
            "failover {attempt} neither promoted the replica in 15 s nor ran out of time\n{}",
            logs()
        );
    }
    if !promoted {
        panic!(
            "the replica was not promoted in {ATTEMPTS} manual failovers\n{}",
            logs()
        );
    }
    // The old master hears of it on the bus.
    let swapped = (0..300).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        replica.is_master() && !nodes[0].is_master()
    });
    if !swapped {
        panic!("the old master did not step down within 30 s\n{}", logs());
    }
    wait_until(
        "the old master to follow the new one",
        Duration::from_secs(30),
        || nodes[0].repl_info("master_link_status").as_deref() == Some("up"),
    );
    std::thread::sleep(Duration::from_millis(500));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let acked = writer.join().unwrap();
    assert!(acked > 0, "the writer never got a write through");

    let value: i64 = replica.conn().cmd(&["GET", &key]).text().parse().unwrap();
    assert_eq!(
        value, acked,
        "the counter must equal the number of acknowledged INCRs"
    );

    // A failover against a master is refused.
    let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(reply.err().is_some_and(|e| e.contains("replica")));
}

/// A shard keeps its id across a failover and a restart (#563): the replica
/// is in its master's shard, keeps its id when it takes over, and so does
/// the old master once it follows it; `CLUSTER SHARDS` shows the two in one
/// shard. The id used to be the master's node id, so it changed when a
/// replica was promoted.
#[test]
fn a_shard_keeps_its_id_across_a_failover_and_a_restart() {
    let (nodes, _) = form_cluster(3);
    let mut replica = add_replica(&nodes, &nodes[0]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let shard_of = |node: &Node| node.conn().cmd(&["CLUSTER", "MYSHARDID"]).text();
    let shard = shard_of(&nodes[0]);
    assert_eq!(shard.len(), 40, "{shard}");
    assert_ne!(
        shard,
        nodes[0].id(),
        "a shard id is not its master's node id"
    );
    assert_ne!(shard_of(&nodes[1]), shard);
    wait_until(
        "the replica in its master's shard",
        Duration::from_secs(15),
        || shard_of(&replica) == shard,
    );

    let mut promoted = false;
    for attempt in 1..=3 {
        let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
        assert!(reply.is_ok(), "CLUSTER FAILOVER {attempt}: {reply:?}");
        promoted = (0..150).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            replica.is_master()
        });
        if promoted {
            break;
        }
    }
    assert!(promoted, "the replica was not promoted\n{}", replica.log());
    wait_until(
        "the old master to follow the new one",
        Duration::from_secs(30),
        || nodes[0].repl_info("master_link_status").as_deref() == Some("up"),
    );
    assert_eq!(shard_of(&replica), shard, "the new master's shard");
    assert_eq!(shard_of(&nodes[0]), shard, "the old master's shard");

    // Seen from another node: one shard of the two, the new master first.
    let ids_of = |desc: &Resp| desc.array()[1].text();
    wait_until(
        "CLUSTER SHARDS to show the failover",
        Duration::from_secs(15),
        || {
            let shards = nodes[1].conn().cmd(&["CLUSTER", "SHARDS"]);
            shards.array().iter().any(|s| {
                let ids: Vec<String> = s.array()[3].array().iter().map(ids_of).collect();
                ids == [replica.id(), nodes[0].id()]
            })
        },
    );

    replica.restart();
    assert_eq!(shard_of(&replica), shard, "after a restart");
}

/// A shard id a replica learns from its master's heartbeats is saved, so a
/// replica restarted while its master is down, with nobody to tell it again,
/// keeps it (#563). Here it comes back with an id made up for its master's
/// shard, as a replica upgraded before its master makes one up, and learns
/// the master's own. It used to be saved only if something else changed:
/// restarted then, it came back with the made-up one, and a failover would
/// have changed the shard's id.
#[test]
fn a_replica_restarted_while_its_master_is_down_keeps_the_shard_id_it_learnt() {
    let (mut nodes, _) = form_cluster(3);
    let mut replica = add_replica(&nodes, &nodes[0]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let shard_of = |node: &Node| node.conn().cmd(&["CLUSTER", "MYSHARDID"]).text();
    let shard = shard_of(&nodes[0]);
    wait_until(
        "the replica in its master's shard",
        Duration::from_secs(15),
        || shard_of(&replica) == shard,
    );

    let conf = replica.dir.join("nodes.conf");
    wait_until("the replica to save it", Duration::from_secs(15), || {
        std::fs::read_to_string(&conf).is_ok_and(|saved| saved.contains(&shard))
    });
    replica.kill();
    let made_up = "0123456789abcdef0123456789abcdef01234567";
    let text = std::fs::read_to_string(&conf).unwrap();
    assert!(text.contains(&shard), "{text}");
    std::fs::write(&conf, text.replace(&shard, made_up)).unwrap();
    replica.spawn();
    wait_until(
        "the replica to learn its master's shard id",
        Duration::from_secs(15),
        || shard_of(&replica) == shard,
    );
    wait_until("the replica to save it", Duration::from_secs(15), || {
        let saved = std::fs::read_to_string(&conf).unwrap_or_default();
        saved.contains(&format!("shard-id={shard}")) && !saved.contains(made_up)
    });

    nodes[0].kill();
    replica.restart();
    assert_eq!(shard_of(&replica), shard);
}

/// An automatic failover keeps the shard's id too, and another node's
/// `CLUSTER SHARDS` shows the failed master in the shard of the replica
/// that took over from it (#563).
#[test]
fn a_shard_keeps_its_id_across_an_automatic_failover() {
    let (mut nodes, _) = form_cluster(3);
    let replica = add_replica(&nodes, &nodes[0]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let shard_of = |node: &Node| node.conn().cmd(&["CLUSTER", "MYSHARDID"]).text();
    let shard = shard_of(&nodes[0]);
    wait_until(
        "the replica in its master's shard",
        Duration::from_secs(15),
        || shard_of(&replica) == shard,
    );

    let old_master = nodes[0].id();
    nodes[0].kill();
    wait_until(
        "the replica to be promoted",
        Duration::from_secs(30),
        || replica.is_master(),
    );
    assert_eq!(shard_of(&replica), shard);

    let ids_of = |desc: &Resp| desc.array()[1].text();
    let mut last = String::new();
    let shown = (0..150).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        let shards = nodes[1].conn().cmd(&["CLUSTER", "SHARDS"]);
        last = format!("{shards:?}");
        shards.array().iter().any(|s| {
            let ids: Vec<String> = s.array()[3].array().iter().map(ids_of).collect();
            ids == [replica.id(), old_master.clone()]
        })
    });
    assert!(shown, "CLUSTER SHARDS on another node: {last}");
}

/// A writer that INCRs `key` until `stop`, follows redirects between the two
/// `ports`, and counts only the INCRs acknowledged.
///
/// It waits for a reply longer than a handoff holds writes (10 s), so that
/// an INCR the pause holds is answered, not given up on while it is still
/// to be applied: that would be counted short of what was applied.
fn counting_writer(
    stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    key: &str,
    ports: [u16; 2],
) -> std::thread::JoinHandle<i64> {
    let stop = std::sync::Arc::clone(stop);
    let key = key.to_string();
    let patient = |conn: Conn| {
        conn.stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .ok()
            .map(|_| conn)
    };
    std::thread::spawn(move || {
        let mut acked = 0i64;
        let mut target = 0usize;
        let mut conn = patient(Conn::connect(ports[target])).expect("a read timeout");
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            match conn.try_cmd(&["INCR", &key]) {
                Ok(Resp::Int(_)) => acked += 1,
                // Redirected, read-only, paused or dropped: not
                // acknowledged. Try the other node.
                _ => {
                    target = 1 - target;
                    std::thread::sleep(Duration::from_millis(5));
                    if let Some(c) = Conn::try_connect(ports[target]).and_then(patient) {
                        conn = c;
                    }
                }
            }
        }
        acked
    })
}

/// What one writer of [`a_manual_failover_under_fast_path_writes_loses_no_acknowledged_write`]
/// was answered for, by kind of write.
#[derive(Default, Debug)]
struct FastAcked {
    /// The sum of the changes answered to `INCR`, `DECR`, `INCRBY`, `DECRBY`.
    counter: i64,
    /// `RPUSH`ed, in order.
    pushed: Vec<String>,
    /// `APPEND`ed, in order.
    appended: String,
    /// `SADD`, `HSET`, `ZADD` members.
    members: Vec<String>,
    /// Keys `SET` or `MSET`.
    keys: Vec<String>,
}

/// One connection writing with the commands the replication stream takes
/// as the client sent them, one at a time, to keys of `tag`'s slot, of its
/// own (`w`): to whichever of `ports` takes them, as `counting_writer`
/// does. Returns what it was answered for.
fn fast_path_failover_writer(
    stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    tag: &str,
    w: usize,
    ports: [u16; 2],
) -> std::thread::JoinHandle<FastAcked> {
    let stop = std::sync::Arc::clone(stop);
    let tag = tag.to_string();
    let patient = |conn: Conn| {
        conn.stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .ok()
            .map(|_| conn)
    };
    std::thread::spawn(move || {
        let mut acked = FastAcked::default();
        let mut target = 0usize;
        let mut conn = patient(Conn::connect(ports[target])).expect("a read timeout");
        let (cnt, list, append) = (
            format!("{{{tag}}}:cnt:{w}"),
            format!("{{{tag}}}:l:{w}"),
            format!("{{{tag}}}:a:{w}"),
        );
        let (set, hash, zset) = (
            format!("{{{tag}}}:s:{w}"),
            format!("{{{tag}}}:h:{w}"),
            format!("{{{tag}}}:z:{w}"),
        );
        let mut n = 0u64;
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            n += 1;
            let item = format!("{w}-{n}");
            let key = format!("{{{tag}}}:k:{item}");
            let other = format!("{{{tag}}}:k2:{item}");
            let num = n.to_string();
            let piece = format!("{item};");
            let args: Vec<&str> = match n % 11 {
                0 => vec!["INCR", cnt.as_str()],
                1 => vec!["DECR", cnt.as_str()],
                2 => vec!["INCRBY", cnt.as_str(), "7"],
                3 => vec!["DECRBY", cnt.as_str(), "3"],
                4 => vec!["RPUSH", list.as_str(), item.as_str()],
                5 => vec!["APPEND", append.as_str(), piece.as_str()],
                6 => vec!["SADD", set.as_str(), item.as_str()],
                7 => vec!["HSET", hash.as_str(), item.as_str(), num.as_str()],
                8 => vec!["ZADD", zset.as_str(), num.as_str(), item.as_str()],
                9 => vec!["SET", key.as_str(), num.as_str()],
                _ => vec![
                    "MSET",
                    key.as_str(),
                    num.as_str(),
                    other.as_str(),
                    num.as_str(),
                ],
            };
            match conn.try_cmd(&args) {
                Ok(Resp::Int(_)) | Ok(Resp::Simple(_)) => match n % 11 {
                    0 => acked.counter += 1,
                    1 => acked.counter -= 1,
                    2 => acked.counter += 7,
                    3 => acked.counter -= 3,
                    4 => acked.pushed.push(item),
                    5 => acked.appended.push_str(&piece),
                    6..=8 => acked.members.push(item),
                    9 => acked.keys.push(key),
                    _ => acked.keys.extend([key, other]),
                },
                // Redirected, read-only, paused or dropped: not
                // acknowledged. Try the other node.
                _ => {
                    target = 1 - target;
                    std::thread::sleep(Duration::from_millis(5));
                    if let Some(c) = Conn::try_connect(ports[target]).and_then(patient) {
                        conn = c;
                    }
                }
            }
        }
        acked
    })
}

/// [`manual_failover_swaps_roles_without_losing_acknowledged_writes`] with
/// several connections writing, with every command the stream takes as the
/// client sent it (#950): on the new master, each counter at the changes
/// answered, each list and appended string exactly the writes answered in
/// the order answered, and each member and key answered there.
fn a_manual_failover_under_fast_path_writes_loses_no_acknowledged_write(model: &str) {
    let (nodes, ranges) = form_cluster_of(
        (0..3)
            .map(|_| Node::start(&["--io-model", model]))
            .collect(),
    );
    let replica = add_replica_with(&nodes, &nodes[0], &["--io-model", model], &[]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let tag = key_in(ranges[0].0..=ranges[0].1, "fast");
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|w| fast_path_failover_writer(&stop, &tag, w, [nodes[0].port, replica.port]))
        .collect();
    std::thread::sleep(Duration::from_millis(500));
    let logs = || {
        let logs: Vec<String> = nodes
            .iter()
            .chain(std::iter::once(&replica))
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect();
        logs.join("\n")
    };
    // Given up when the replica cannot catch up or win in time, and asked
    // again then, as in `manual_failover_swaps_roles_...`.
    let mut promoted = false;
    for attempt in 1..=3 {
        let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
        assert!(reply.is_ok(), "CLUSTER FAILOVER {attempt}: {reply:?}");
        promoted = (0..150).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            replica.is_master()
        });
        if promoted {
            break;
        }
    }
    if !promoted {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        panic!(
            "the replica was not promoted in 3 manual failovers\n{}",
            logs()
        );
    }
    let swapped = (0..300).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        replica.is_master() && !nodes[0].is_master()
    });
    if !swapped {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        panic!("the old master did not step down within 30 s\n{}", logs());
    }
    std::thread::sleep(Duration::from_millis(500));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut c = replica.conn();
    let mut total = 0usize;
    for (w, writer) in writers.into_iter().enumerate() {
        let acked = writer.join().unwrap();
        let key = |kind: &str| format!("{{{tag}}}:{kind}:{w}");
        let counter = match c.cmd(&["GET", &key("cnt")]) {
            Resp::Nil => 0,
            v => v.text().parse::<i64>().unwrap(),
        };
        assert_eq!(counter, acked.counter, "writer {w}: the counter");
        let list: Vec<String> = c
            .cmd(&["LRANGE", &key("l"), "0", "-1"])
            .array()
            .iter()
            .map(Resp::text)
            .collect();
        assert_eq!(list, acked.pushed, "writer {w}: the list");
        let appended = match c.cmd(&["GET", &key("a")]) {
            Resp::Nil => String::new(),
            v => v.text(),
        };
        assert_eq!(appended, acked.appended, "writer {w}: the appended string");
        for member in &acked.members {
            let n: u64 = member.rsplit('-').next().unwrap().parse().unwrap();
            let (kind, args): (&str, Vec<String>) = match n % 11 {
                6 => ("SISMEMBER", vec![key("s"), member.clone()]),
                7 => ("HEXISTS", vec![key("h"), member.clone()]),
                _ => ("ZSCORE", vec![key("z"), member.clone()]),
            };
            let mut all = vec![kind];
            all.extend(args.iter().map(String::as_str));
            let reply = c.cmd(&all);
            assert!(
                !matches!(reply, Resp::Nil | Resp::Int(0)),
                "writer {w}: {kind} {member} is missing: {reply:?}"
            );
        }
        for k in &acked.keys {
            assert_eq!(c.cmd(&["EXISTS", k]).int(), 1, "writer {w}: {k} is missing");
        }
        total += acked.pushed.len() + acked.members.len() + acked.keys.len();
    }
    assert!(total > 0, "no write was answered");
}

#[test]
fn a_manual_failover_under_fast_path_writes_loses_no_acknowledged_write_on_tokio() {
    a_manual_failover_under_fast_path_writes_loses_no_acknowledged_write("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_manual_failover_under_fast_path_writes_loses_no_acknowledged_write_on_io_uring() {
    a_manual_failover_under_fast_path_writes_loses_no_acknowledged_write("uring");
}

/// A manual failover whose election outlasts the time it has loses no write
/// the master acknowledged (#185). The votes reach the replica 6 s late, as
/// they do from voters whose disks are slow to sync them. The master used to
/// hold writes for 5 s and the replica to take over whenever it won: so the
/// master took writes again, and those it acknowledged between the replica's
/// promotion and its own hearing of it were lost. Now the master holds
/// writes for twice as long as the replica has to win in, and a replica that
/// has not won in that time gives the failover up.
#[test]
fn a_manual_failover_that_runs_out_of_time_loses_no_acknowledged_write() {
    let (nodes, ranges) = form_cluster(3);
    let replica = add_replica_with_env(&nodes, &nodes[0], &[("KIVIDB_TEST_VOTE_DELAY_MS", "6000")]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let key = key_in(ranges[0].0..=ranges[0].1, "late");

    // Several writers, for more writes in whatever window there is.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|_| counting_writer(&stop, &key, [nodes[0].port, replica.port]))
        .collect();

    std::thread::sleep(Duration::from_millis(500));
    let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(reply.is_ok(), "CLUSTER FAILOVER: {reply:?}");

    // Past the late votes and the master's hold on writes, whichever way
    // the failover went; then until the shard has one master again, and its
    // replica follows it.
    std::thread::sleep(Duration::from_secs(11));
    let master_and_replica = || {
        if replica.is_master() {
            (&replica, &nodes[0])
        } else {
            (&nodes[0], &replica)
        }
    };
    wait_until(
        "one master for the shard, followed by the other node",
        Duration::from_secs(30),
        || {
            let (master, follower) = master_and_replica();
            !follower.is_master()
                && master.is_master()
                && follower.repl_info("master_link_status").as_deref() == Some("up")
        },
    );
    std::thread::sleep(Duration::from_millis(500));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let acked: i64 = writers.into_iter().map(|w| w.join().unwrap()).sum();
    assert!(acked > 0, "the writers never got a write through");

    // Not equal, necessarily: an INCR held by the pause for longer than the
    // client waits is applied, but was never acknowledged.
    let (master, _) = master_and_replica();
    let value: i64 = master.conn().cmd(&["GET", &key]).text().parse().unwrap();
    assert!(
        value >= acked,
        "{} acknowledged INCRs lost: the counter is {value}, {acked} were acknowledged",
        acked - value
    );
}

/// `KIVIDB_TEST_BUS_CONTROL`: the file, in a node's directory, that stalls
/// or mutes its cluster bus while the rest of it serves on.
const BUS_CONTROL: (&str, &str) = ("KIVIDB_TEST_BUS_CONTROL", "bus-control");

/// `KIVIDB_TEST_STREAM_STALL`: the file, in a master's directory, while which
/// it sends its replicas nothing of the stream (it stays queued there).
const STREAM_STALL: (&str, &str) = ("KIVIDB_TEST_STREAM_STALL", "stream-stall");

/// Stall (`stall`), mute (`mute`) or run (`run`) `node`'s cluster bus.
fn set_bus(node: &Node, mode: &str) {
    std::fs::write(node.dir.join(BUS_CONTROL.1), mode).unwrap();
}

/// A manual failover given up, and the automatic one that followed it, lose
/// no write the master acknowledged (#242). Seen under load: the master was
/// slow to answer the bus, the replica did not win in time and gave the
/// failover up, the master was marked FAIL meanwhile, and the replica stood
/// again of its own accord and won. The master's hold on writes for the
/// failover ran out before that, and it took writes again; those it
/// acknowledged between the replica's promotion and its own hearing of it,
/// 1.5 s later, were lost. Here the master's bus stalls once the replica
/// stands, and the votes reach the replica 6 s late, so the failover runs
/// out of time and the replica wins the election after it, past the
/// master's 10 s. The master now holds writes from the failover on until it
/// has made sure it still owns its slots, which it learns it does not.
#[test]
fn a_master_whose_manual_failover_was_given_up_holds_writes_until_it_knows_its_slots() {
    let (nodes, ranges) = form_cluster_with_env(3, &[BUS_CONTROL]);
    let replica = add_replica_with_env(&nodes, &nodes[0], &[("KIVIDB_TEST_VOTE_DELAY_MS", "6000")]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let key = key_in(ranges[0].0..=ranges[0].1, "given-up");
    let logs = || {
        let logs: Vec<String> = nodes
            .iter()
            .chain(std::iter::once(&replica))
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect();
        logs.join("\n")
    };

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|_| counting_writer(&stop, &key, [nodes[0].port, replica.port]))
        .collect();
    std::thread::sleep(Duration::from_millis(500));

    let asked = Instant::now();
    let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(reply.is_ok(), "CLUSTER FAILOVER: {reply:?}");
    wait_until("the replica to stand", Duration::from_secs(10), || {
        replica.log().contains("Manual failover: starting election")
    });
    set_bus(&nodes[0], "stall");

    let took_over = (0..400).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        replica.is_master()
    });
    if !took_over {
        set_bus(&nodes[0], "run");
        panic!("the replica did not take over within 40 s\n{}", logs());
    }
    let replica_log = replica.log();
    assert!(
        replica_log.contains("Manual failover abandoned")
            && replica_log.contains("Starting election for epoch"),
        "the replica was to give the manual failover up, then win an election of its own\n{}",
        logs()
    );
    // The master's bus runs again 2 s after the promotion, and not before
    // its hold for the failover has had time to run out (10 s).
    let resume = (Instant::now() + Duration::from_secs(2)).max(asked + Duration::from_secs(13));
    std::thread::sleep(resume.saturating_duration_since(Instant::now()));
    set_bus(&nodes[0], "run");

    wait_until(
        "the old master to follow the new one",
        Duration::from_secs(30),
        || {
            !nodes[0].is_master()
                && nodes[0].repl_info("master_link_status").as_deref() == Some("up")
        },
    );
    std::thread::sleep(Duration::from_millis(500));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let acked: i64 = writers.into_iter().map(|w| w.join().unwrap()).sum();
    assert!(acked > 0, "the writers never got a write through");

    // Not equal, necessarily: an INCR held for longer than the client waits
    // is applied, but was never acknowledged.
    let value: i64 = replica.conn().cmd(&["GET", &key]).text().parse().unwrap();
    assert!(
        value >= acked,
        "{} acknowledged INCRs lost: the counter is {value}, {acked} were acknowledged\n{}",
        acked - value,
        logs()
    );
}

/// A master that hears the cluster has marked it FAIL serves none of its
/// slots until it has made sure it still owns them (#242): its replica is
/// about to stand for election, and what the master acknowledged after the
/// replica's promotion and before it heard of it would be lost. Here the
/// master's bus is muted — it takes in what it is sent, but sends and
/// answers nothing — so the others mark it FAIL and tell it so, and the
/// replica's votes come too late to count, so no failover happens. A write
/// sent to the master then is refused, as Redis refuses one on a master cut
/// off from the cluster, and taken again once the bus runs and the cluster
/// has cleared the verdict.
#[test]
fn a_master_told_it_has_been_failed_holds_writes_until_it_knows_its_slots() {
    let (nodes, ranges) = form_cluster_with_env(3, &[BUS_CONTROL]);
    let replica =
        add_replica_with_env(&nodes, &nodes[0], &[("KIVIDB_TEST_VOTE_DELAY_MS", "60000")]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let key = key_in(ranges[0].0..=ranges[0].1, "failed");
    assert_eq!(nodes[0].conn().cmd(&["INCR", &key]), Resp::Int(1));

    set_bus(&nodes[0], "mute");
    let told = (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        nodes[0]
            .log()
            .contains("says this node has been marked FAIL: it serves none of its slots")
    });
    if !told {
        set_bus(&nodes[0], "run");
        panic!(
            "the master did not hold writes within 20 s of its bus going quiet\n{}",
            nodes[0].log()
        );
    }

    // Refused, not acknowledged: the replica could be taking over.
    let reply = nodes[0].conn().cmd(&["INCR", &key]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("CLUSTERDOWN")),
        "INCR on a master the cluster holds failed: {reply:?}"
    );
    set_bus(&nodes[0], "run");
    // No failover happened: once the others have cleared the verdict (two
    // node timeouts after they reached it), the master takes writes again.
    let mut answer = Resp::Nil;
    let taken = (0..300).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        answer = nodes[0].conn().cmd(&["INCR", &key]);
        !answer.err().is_some_and(|e| e.starts_with("CLUSTERDOWN"))
    });
    assert!(
        taken && answer == Resp::Int(2),
        "INCR: {answer:?}\n{}",
        nodes[0].log()
    );
    wait_until(
        "the master to say why it serves again",
        Duration::from_secs(5),
        || nodes[0].log().contains("this node still owns its slots"),
    );
    assert!(nodes[0].is_master() && !replica.is_master());
}

// ── Resharding ────────────────────────────────────────────────────────────────

/// Sets and hashes of every form a slot migration moves arrive whole, in the
/// form they make there: a set's array of integers, its block and its table;
/// a hash's block, its block with field TTLs, and its table.
#[test]
fn migrate_moves_sets_and_hashes_in_every_form() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let tag = key_in(ranges[0].0..=ranges[0].1, "forms");
    let slot = slot_of(&tag).to_string();
    let k = |name: &str| format!("{{{tag}}}:{name}");
    let mut s = src.conn();

    let ints: Vec<String> = (0..100).map(|i| (i * 7 - 300).to_string()).collect();
    let words: Vec<String> = (0..50).map(|i| format!("membr:{i:08}")).collect();
    let many: Vec<String> = (0..300).map(|i| format!("membr:{i:08}")).collect();
    let fields = |n: usize| -> Vec<String> {
        (0..n)
            .flat_map(|i| [format!("field:{i:08}"), format!("value:{i:026}")])
            .collect()
    };
    let add = |s: &mut Conn, cmd: &str, key: &str, args: &[String]| {
        let mut all = vec![cmd.to_string(), key.to_string()];
        all.extend(args.iter().cloned());
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        s.cmd(&refs);
    };
    add(&mut s, "SADD", &k("ints"), &ints);
    add(&mut s, "SADD", &k("words"), &words);
    add(&mut s, "SADD", &k("many"), &many);
    add(&mut s, "HSET", &k("hsmall"), &fields(10));
    add(&mut s, "HSET", &k("hex"), &fields(10));
    s.cmd(&[
        "HPEXPIREAT",
        &k("hex"),
        "4000000000000",
        "FIELDS",
        "1",
        "field:00000003",
    ]);
    add(&mut s, "HSET", &k("hbig"), &fields(600));
    let want = [
        ("ints", "intset"),
        ("words", "listpack"),
        ("many", "hashtable"),
        ("hsmall", "listpack"),
        ("hex", "listpackex"),
        ("hbig", "hashtable"),
    ];
    let mut before = Vec::new();
    for (name, form) in want {
        assert_eq!(
            s.cmd(&["OBJECT", "ENCODING", &k(name)]).text(),
            form,
            "{name}"
        );
        before.push(s.cmd(&["DEBUG", "DIGEST-VALUE", &k(name)]));
    }

    assert!(
        dst.conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );
    let port = dst.port.to_string();
    let mut args: Vec<String> = ["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.extend(want.iter().map(|(n, _)| k(n)));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let reply = s.cmd(&refs);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
    for node in [dst, src] {
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
                .is_ok()
        );
    }

    let mut d = dst.conn();
    for ((name, form), digest) in want.iter().zip(&before) {
        let key = k(name);
        assert_eq!(d.cmd(&["OBJECT", "ENCODING", &key]).text(), *form, "{name}");
        assert_eq!(d.cmd(&["DEBUG", "DIGEST-VALUE", &key]), *digest, "{name}");
    }
    assert_eq!(d.cmd(&["SCARD", &k("ints")]).int(), 100);
    assert_eq!(
        d.cmd(&["SISMEMBER", &k("words"), "membr:00000049"]).int(),
        1
    );
    assert_eq!(d.cmd(&["SCARD", &k("many")]).int(), 300);
    let all = d.cmd(&["HGETALL", &k("hsmall")]);
    let got: Vec<String> = all.array().iter().map(Resp::text).collect();
    assert_eq!(got, fields(10), "a block's fields in their order");
    assert_eq!(d.cmd(&["HLEN", &k("hbig")]).int(), 600);
    let at = d.cmd(&["HPEXPIRETIME", &k("hex"), "FIELDS", "1", "field:00000003"]);
    assert_eq!(at.array()[0].int(), 4_000_000_000_000);
}

/// Move a slot between masters the way the resharding tools do: mark it
/// migrating/importing, MIGRATE its keys in a batch, then assign it. Every
/// value type must arrive, with its TTL.
#[test]
fn migrate_moves_a_slot_with_every_type_and_ttl() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());

    // Keys sharing one slot, via a hash tag.
    let tag = key_in(ranges[0].0..=ranges[0].1, "tag");
    let slot = slot_of(&tag).to_string();
    let k = |name: &str| format!("{{{tag}}}:{name}");

    let mut s = src.conn();
    assert!(s.cmd(&["SET", &k("str"), "v", "EX", "1000"]).is_ok());
    s.cmd(&["RPUSH", &k("list"), "a", "b"]);
    s.cmd(&["HSET", &k("hash"), "f", "v"]);
    s.cmd(&["SADD", &k("set"), "m"]);
    s.cmd(&["ZADD", &k("zset"), "1", "m"]);
    s.cmd(&["XADD", &k("stream"), "1-1", "f", "v"]);
    assert!(
        s.cmd(&["TS.CREATE", &k("ts"), "LABELS", "room", "attic"])
            .is_ok()
    );
    s.cmd(&["TS.ADD", &k("ts"), "1000", "21.5"]);
    // A series with settings and a compaction rule (#593).
    assert!(
        s.cmd(&[
            "TS.CREATE",
            &k("tsr"),
            "RETENTION",
            "100000",
            "CHUNK_SIZE",
            "256",
            "DUPLICATE_POLICY",
            "MIN",
            "LABELS",
            "room",
            "cellar",
        ])
        .is_ok()
    );
    assert!(s.cmd(&["TS.CREATE", &k("tsavg")]).is_ok());
    assert!(
        s.cmd(&[
            "TS.CREATERULE",
            &k("tsr"),
            &k("tsavg"),
            "AGGREGATION",
            "avg",
            "10"
        ])
        .is_ok()
    );
    for (at, value) in [("1", "1"), ("5", "3"), ("12", "4")] {
        s.cmd(&["TS.ADD", &k("tsr"), at, value]);
    }
    let range_before = s.cmd(&["TS.RANGE", &k("tsr"), "-", "+"]);
    let avg_before = s.cmd(&["TS.RANGE", &k("tsavg"), "-", "+"]);
    let names = [
        "str", "list", "hash", "set", "zset", "stream", "ts", "tsr", "tsavg",
    ];

    // Giving the slot away while its keys are still here is refused.
    let reply = s.cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id]);
    assert!(
        reply.err().is_some_and(|e| e.contains("still hold")),
        "{reply:?}"
    );

    assert!(
        dst.conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );
    // Each side shows the open slot on its own line of CLUSTER NODES, as
    // Redis does: redis-cli --cluster check and fix go by it.
    let own_line = |c: &mut Conn| {
        let nodes = c.cmd(&["CLUSTER", "NODES"]).text();
        nodes
            .lines()
            .find(|l| l.contains("myself"))
            .unwrap()
            .to_string()
    };
    let line = own_line(&mut s);
    assert!(line.ends_with(&format!(" [{slot}->-{dst_id}]")), "{line}");
    let line = own_line(&mut dst.conn());
    assert!(line.ends_with(&format!(" [{slot}-<-{src_id}]")), "{line}");

    // One batch, the KEYS form, including a key that does not exist.
    let port = dst.port.to_string();
    let mut args: Vec<String> = ["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.extend(names.iter().map(|n| k(n)));
    args.push(k("missing"));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let reply = s.cmd(&refs);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");

    // Gone from the source; a client asking there is sent on with -ASK.
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
    let reply = s.cmd(&["GET", &k("str")]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("ASK")),
        "{reply:?}"
    );

    // Nothing to move the second time.
    let reply = s.cmd(&["MIGRATE", "127.0.0.1", &port, &k("str"), "0", "5000"]);
    assert_eq!(reply.text(), "NOKEY");

    // Finish: both sides agree on the new owner.
    assert!(
        dst.conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
            .is_ok()
    );

    let mut d = dst.conn();
    assert_eq!(
        d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        names.len() as i64
    );
    assert_eq!(d.cmd(&["GET", &k("str")]).text(), "v");
    let ttl = d.cmd(&["TTL", &k("str")]).int();
    assert!((1..=1000).contains(&ttl), "TTL after MIGRATE was {ttl}");
    assert_eq!(d.cmd(&["LLEN", &k("list")]).int(), 2);
    assert_eq!(d.cmd(&["HGET", &k("hash"), "f"]).text(), "v");
    assert_eq!(d.cmd(&["SCARD", &k("set")]).int(), 1);
    assert_eq!(d.cmd(&["ZCARD", &k("zset")]).int(), 1);
    assert_eq!(d.cmd(&["XLEN", &k("stream")]).int(), 1);
    assert_eq!(d.cmd(&["TYPE", &k("ts")]).text(), "TSDB-TYPE");
    // The migrated series is findable by label on its new node.
    let found = d.cmd(&["TS.QUERYINDEX", "room=attic"]);
    assert_eq!(found.array().len(), 1);
    // With its samples and settings; its rule stays behind, as MIGRATE
    // goes by DUMP, which RedisTimeSeries leaves links to other keys out of.
    assert_eq!(d.cmd(&["TS.RANGE", &k("tsr"), "-", "+"]), range_before);
    assert_eq!(d.cmd(&["TS.RANGE", &k("tsavg"), "-", "+"]), avg_before);
    let info = d.cmd(&["TS.INFO", &k("tsr")]);
    assert_eq!(task_field(&info, "retentionTime").text(), "100000");
    assert_eq!(task_field(&info, "chunkSize").text(), "256");
    assert_eq!(task_field(&info, "duplicatePolicy").text(), "min");
    assert_eq!(task_field(&info, "rules"), Resp::Array(vec![]));
    assert_eq!(
        task_field(&d.cmd(&["TS.INFO", &k("tsavg")]), "sourceKey"),
        Resp::Nil
    );
    assert_eq!(
        d.cmd(&["TS.QUERYINDEX", "room=cellar"]).array(),
        [Resp::Bulk(k("tsr").into_bytes())]
    );

    // The old owner now redirects, by MOVED rather than ASK.
    let reply = s.cmd(&["GET", &k("str")]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
}

/// An atomic slot migration moves time series whole: samples, retention,
/// chunk size, duplicate policy, labels (found by `TS.QUERYINDEX` on the
/// new owner), and compaction rules in both directions, whose keys are in
/// one slot and move together (#593). A sample added on the new owner
/// still reaches the compaction.
#[test]
fn atomic_slot_migration_moves_time_series_with_their_rules() {
    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let tag = key_in(0..=1000, "tstag");
    let k = |name: &str| format!("{{{tag}}}:{name}");
    let mut s = src.conn();
    assert!(
        s.cmd(&[
            "TS.CREATE",
            &k("raw"),
            "RETENTION",
            "100000",
            "CHUNK_SIZE",
            "256",
            "DUPLICATE_POLICY",
            "MIN",
            "LABELS",
            "room",
            "loft",
        ])
        .is_ok()
    );
    assert!(s.cmd(&["TS.CREATE", &k("avg")]).is_ok());
    assert!(
        s.cmd(&[
            "TS.CREATERULE",
            &k("raw"),
            &k("avg"),
            "AGGREGATION",
            "avg",
            "10"
        ])
        .is_ok()
    );
    for (at, value) in [("1", "1"), ("5", "3"), ("12", "4")] {
        s.cmd(&["TS.ADD", &k("raw"), at, value]);
    }
    let raw_before = s.cmd(&["TS.RANGE", &k("raw"), "-", "+"]);
    let avg_before = s.cmd(&["TS.RANGE", &k("avg"), "-", "+"]);
    assert_eq!(avg_before.array().len(), 1, "{avg_before:?}");
    // Two that hold samples past their retention for a compaction: one
    // moves with it, the other's is gone.
    for (raw, sum) in [("short", "ssum"), ("dead", "dsum")] {
        assert!(
            s.cmd(&["TS.CREATE", &k(raw), "RETENTION", "3"]).is_ok()
                && s.cmd(&["TS.CREATE", &k(sum)]).is_ok()
        );
        let rule = [
            "TS.CREATERULE",
            &k(raw),
            &k(sum),
            "AGGREGATION",
            "sum",
            "10",
        ];
        assert!(s.cmd(&rule).is_ok());
        for (at, value) in [("12", "4"), ("15", "6"), ("19", "1")] {
            s.cmd(&["TS.ADD", &k(raw), at, value]);
        }
        let seen = s.cmd(&["TS.RANGE", &k(raw), "-", "+"]);
        assert_eq!(seen.array().len(), 1, "{seen:?}");
    }
    assert_eq!(s.cmd(&["DEL", &k("dsum")]).int(), 1);

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(dst, &task_id);

    let mut d = dst.conn();
    assert_eq!(d.cmd(&["TS.RANGE", &k("raw"), "-", "+"]), raw_before);
    assert_eq!(d.cmd(&["TS.RANGE", &k("avg"), "-", "+"]), avg_before);
    for raw in ["short", "dead"] {
        let seen = d.cmd(&["TS.RANGE", &k(raw), "-", "+"]);
        assert_eq!(seen.array().len(), 1, "{raw}: {seen:?}");
    }
    // Closed here, with the samples from there.
    d.cmd(&["TS.ADD", &k("short"), "27", "5"]);
    let sum = d.cmd(&["TS.GET", &k("ssum")]);
    assert_eq!(sum.array()[1].text(), "11", "{sum:?}");
    let info = d.cmd(&["TS.INFO", &k("raw")]);
    assert_eq!(task_field(&info, "retentionTime").text(), "100000");
    assert_eq!(task_field(&info, "chunkSize").text(), "256");
    assert_eq!(task_field(&info, "duplicatePolicy").text(), "min");
    assert_eq!(task_field(&info, "rules").array().len(), 1);
    assert_eq!(
        task_field(&d.cmd(&["TS.INFO", &k("avg")]), "sourceKey").text(),
        k("raw")
    );
    assert_eq!(
        d.cmd(&["TS.QUERYINDEX", "room=loft"]).array(),
        [Resp::Bulk(k("raw").into_bytes())]
    );
    // The rule works there: a sample in a later bucket closes [10, 20).
    d.cmd(&["TS.ADD", &k("raw"), "25", "5"]);
    assert_eq!(d.cmd(&["TS.RANGE", &k("avg"), "-", "+"]).array().len(), 2);
}

/// `ASKING` before `MULTI` covers the whole transaction on a node importing
/// the slot, up to its `EXEC` or `DISCARD`, as in Redis (#698).
#[test]
fn asking_before_multi_covers_the_transaction() {
    let (nodes, ranges) = form_cluster(2);
    let (a, b) = (&nodes[0], &nodes[1]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "ask-tx");
    let slot = slot_of(&tag).to_string();
    let (k1, k2) = (format!("{{{tag}}}:1"), format!("{{{tag}}}:2"));
    let mut cb = b.conn();
    assert!(
        cb.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &a.id()])
            .is_ok()
    );
    let moved = |reply: &Resp| reply.err().is_some_and(|e| e.starts_with("MOVED"));

    assert!(cb.cmd(&["ASKING"]).is_ok());
    assert!(cb.cmd(&["MULTI"]).is_ok());
    assert_eq!(cb.cmd(&["SET", &k1, "1"]).text(), "QUEUED");
    assert_eq!(cb.cmd(&["SET", &k2, "2"]).text(), "QUEUED");
    let exec = cb.cmd(&["EXEC"]);
    assert!(
        exec.array().len() == 2 && exec.array().iter().all(Resp::is_ok),
        "{exec:?}"
    );
    let reply = cb.cmd(&["GET", &k1]);
    assert!(moved(&reply), "ASKING is used up by EXEC: {reply:?}");

    assert!(cb.cmd(&["ASKING"]).is_ok());
    assert!(cb.cmd(&["MULTI"]).is_ok());
    assert!(cb.cmd(&["DISCARD"]).is_ok());
    let reply = cb.cmd(&["GET", &k1]);
    assert!(moved(&reply), "ASKING is used up by DISCARD: {reply:?}");

    assert!(cb.cmd(&["ASKING"]).is_ok());
    assert!(cb.cmd(&["MULTI"]).is_ok());
    assert_eq!(cb.cmd(&["SET", &k1, "3"]).text(), "QUEUED");
    assert!(cb.cmd(&["NO-SUCH-COMMAND"]).err().is_some());
    assert!(
        cb.cmd(&["EXEC"])
            .err()
            .is_some_and(|e| e.starts_with("EXECABORT"))
    );
    let reply = cb.cmd(&["GET", &k1]);
    assert!(
        moved(&reply),
        "ASKING is used up by a refused EXEC: {reply:?}"
    );
}

/// The io models these tests run on: io_uring is Linux's.
fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    }
}

/// Two masters on `model`, and node 1 importing a slot of node 0 that holds
/// a key `prefix` finds: the nodes and that tag.
fn importing_pair(model: &str, prefix: &str) -> (Vec<Node>, String) {
    let (nodes, ranges) = form_cluster_of(
        (0..2)
            .map(|_| Node::start(&["--io-model", model]))
            .collect(),
    );
    let tag = key_in(ranges[0].0..=ranges[0].1, prefix);
    let slot = slot_of(&tag).to_string();
    assert!(
        nodes[1]
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &nodes[0].id()])
            .is_ok()
    );
    (nodes, tag)
}

fn is_moved(reply: &Resp) -> bool {
    reply.err().is_some_and(|e| e.starts_with("MOVED"))
}

/// An `EXEC` of several commands of different kinds uses ASKING up too
/// (#698), as one of a single command does.
#[test]
fn asking_is_used_up_by_an_exec_that_runs_several_commands() {
    for model in io_models() {
        let (nodes, tag) = importing_pair(model, "ask-slow");
        let mut c = nodes[1].conn();
        let (k1, kl) = (format!("{{{tag}}}:1"), format!("{{{tag}}}:l"));
        assert!(c.cmd(&["ASKING"]).is_ok());
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["INCR", &k1]).text(), "QUEUED", "{model}");
        assert_eq!(c.cmd(&["LPUSH", &kl, "x"]).text(), "QUEUED", "{model}");
        let exec = c.cmd(&["EXEC"]);
        assert_eq!(
            exec.array(),
            [Resp::Int(1), Resp::Int(1)],
            "{model}: {exec:?}"
        );
        let reply = c.cmd(&["GET", &k1]);
        assert!(is_moved(&reply), "{model}: {reply:?}");
    }
}

/// An `EXEC` that WATCH aborts ends the transaction too.
#[test]
fn asking_is_used_up_by_an_exec_that_a_watch_aborts() {
    let (nodes, tag) = importing_pair("tokio", "ask-watch");
    let mut c = nodes[1].conn();
    let k1 = format!("{{{tag}}}:1");
    assert!(c.cmd(&["ASKING"]).is_ok());
    assert!(c.cmd(&["WATCH", &k1]).is_ok());
    assert!(c.cmd(&["ASKING"]).is_ok());
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["SET", &k1, "mine"]).text(), "QUEUED");
    let mut other = nodes[1].conn();
    assert!(other.cmd(&["ASKING"]).is_ok());
    assert!(other.cmd(&["SET", &k1, "theirs"]).is_ok());
    let exec = c.cmd(&["EXEC"]);
    assert!(matches!(exec, Resp::Nil), "{exec:?}");
    let reply = c.cmd(&["GET", &k1]);
    assert!(is_moved(&reply), "{reply:?}");
}

/// An `EXEC` refused for its arguments ends the transaction, so the client
/// is out of `MULTI` and ASKING is gone, as in Redis.
#[test]
fn asking_is_used_up_by_an_exec_refused_for_its_arguments() {
    for model in io_models() {
        let (nodes, tag) = importing_pair(model, "ask-arity");
        let mut c = nodes[1].conn();
        let k = format!("{{{tag}}}k");
        assert!(c.cmd(&["ASKING"]).is_ok());
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["SET", &k, "v"]).text(), "QUEUED", "{model}");
        let exec = c.cmd(&["EXEC", "extra"]);
        assert!(
            exec.err().is_some_and(|e| e.starts_with("EXECABORT")),
            "{model}: {exec:?}"
        );
        let reply = c.cmd(&["SET", &k, "v"]);
        assert!(is_moved(&reply), "{model}: {reply:?}");
    }
}

/// So does an `EXEC` that ACL denies.
#[test]
fn asking_is_used_up_by_an_exec_that_acl_denies() {
    let (nodes, tag) = importing_pair("tokio", "ask-acl");
    let mut c = nodes[1].conn();
    let k = format!("{{{tag}}}k");
    assert!(
        c.cmd(&[
            "ACL", "SETUSER", "lim", "on", "nopass", "~*", "+@all", "-exec"
        ])
        .is_ok()
    );
    assert!(c.cmd(&["AUTH", "lim", "x"]).is_ok());
    assert!(c.cmd(&["ASKING"]).is_ok());
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["SET", &k, "v"]).text(), "QUEUED");
    let exec = c.cmd(&["EXEC"]);
    assert!(
        exec.err().is_some_and(|e| e.starts_with("EXECABORT")),
        "{exec:?}"
    );
    let reply = c.cmd(&["SET", &k, "v"]);
    assert!(is_moved(&reply), "{reply:?}");
}

/// A command that ASKING covers uses it up: the next one is routed as any.
#[test]
fn asking_is_used_up_by_the_command_it_precedes() {
    let (nodes, tag) = importing_pair("tokio", "ask-one");
    let mut c = nodes[1].conn();
    let (a, b) = (format!("{{{tag}}}a"), format!("{{{tag}}}b"));
    assert!(c.cmd(&["ASKING"]).is_ok());
    assert_eq!(c.cmd(&["DEL", &a, &b]).int(), 0);
    let reply = c.cmd(&["GET", &a]);
    assert!(is_moved(&reply), "{reply:?}");
}

#[cfg(feature = "lua")]
#[test]
fn asking_is_used_up_by_a_script() {
    let (nodes, tag) = importing_pair("tokio", "ask-eval");
    let mut c = nodes[1].conn();
    let a = format!("{{{tag}}}a");
    assert!(c.cmd(&["ASKING"]).is_ok());
    assert_eq!(c.cmd(&["EVAL", "return 1", "1", &a]).int(), 1);
    let reply = c.cmd(&["GET", &a]);
    assert!(is_moved(&reply), "{reply:?}");
}

/// Two masters on `model`, node 0 migrating a slot to node 1 (which
/// imports it), with `keys` (names under the slot's tag) set on node 0
/// first: the nodes and the tag.
fn migrating_pair(model: &str, prefix: &str, keys: &[&str]) -> (Vec<Node>, String) {
    let (nodes, ranges) = form_cluster_of(
        (0..2)
            .map(|_| Node::start(&["--io-model", model]))
            .collect(),
    );
    let tag = key_in(ranges[0].0..=ranges[0].1, prefix);
    let slot = slot_of(&tag).to_string();
    let mut src = nodes[0].conn();
    for key in keys {
        assert!(src.cmd(&["SET", &format!("{{{tag}}}{key}"), "1"]).is_ok());
    }
    assert!(
        nodes[1]
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &nodes[0].id()])
            .is_ok()
    );
    assert!(
        src.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &nodes[1].id()])
            .is_ok()
    );
    (nodes, tag)
}

/// `MIGRATE` the keys `names` (under `tag`) from `nodes[0]` to `nodes[1]`.
fn migrate_keys(nodes: &[Node], tag: &str, names: &[&str]) {
    let port = nodes[1].port.to_string();
    let keys: Vec<String> = names
        .iter()
        .map(|name| format!("{{{tag}}}{name}"))
        .collect();
    let mut args = vec!["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"];
    args.extend(keys.iter().map(String::as_str));
    let reply = nodes[0].conn().cmd(&args);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
}

/// `EXEC` routes its queue once, as one command, with the keys as they are
/// before any of it runs, and does not route its commands again as they
/// run: one that deletes a key a later one needs does not send that one
/// away half way through (#339). As in Redis 8, both run.
#[test]
fn exec_runs_a_queue_whose_commands_change_its_keys_while_a_slot_moves() {
    for model in io_models() {
        // On the importing node, with both keys arrived.
        let (nodes, tag) = migrating_pair(model, "tx-imp", &["a", "b"]);
        migrate_keys(&nodes, &tag, &["a", "b"]);
        let (a, b) = (format!("{{{tag}}}a"), format!("{{{tag}}}b"));
        let mut c = nodes[1].conn();
        assert!(c.cmd(&["ASKING"]).is_ok());
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["DEL", &b]).text(), "QUEUED", "{model}");
        assert_eq!(c.cmd(&["RENAME", &a, &b]).text(), "QUEUED", "{model}");
        let exec = c.cmd(&["EXEC"]);
        assert_eq!(
            exec.array(),
            [Resp::Int(1), Resp::Simple("OK".into())],
            "{model}: {exec:?}"
        );
        assert!(c.cmd(&["ASKING"]).is_ok());
        assert_eq!(c.cmd(&["GET", &b]).text(), "1", "{model}");

        // On the migrating source, with the key still there.
        let (nodes, tag) = migrating_pair(model, "tx-src", &["a"]);
        let a = format!("{{{tag}}}a");
        let mut c = nodes[0].conn();
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["DEL", &a]).text(), "QUEUED", "{model}");
        assert_eq!(c.cmd(&["SET", &a, "v"]).text(), "QUEUED", "{model}");
        let exec = c.cmd(&["EXEC"]);
        assert_eq!(
            exec.array(),
            [Resp::Int(1), Resp::Simple("OK".into())],
            "{model}: {exec:?}"
        );
        assert_eq!(c.cmd(&["GET", &a]).text(), "v", "{model}");
    }
}

/// A queue whose keys are only partly on this node while their slot moves
/// is refused whole, with the redirection itself, as Redis 8 refuses it:
/// `-TRYAGAIN` when some of them are here, `-ASK` when none is. Nothing
/// of it runs.
#[test]
fn exec_is_refused_whole_when_its_keys_are_split_by_a_slot_move() {
    for model in io_models() {
        // On the importing node: `a` has arrived, `b` has not. Each command
        // alone could run here; the transaction cannot.
        let (nodes, tag) = migrating_pair(model, "tx-split", &["a", "b"]);
        migrate_keys(&nodes, &tag, &["a"]);
        let (a, b) = (format!("{{{tag}}}a"), format!("{{{tag}}}b"));
        let mut c = nodes[1].conn();
        assert!(c.cmd(&["ASKING"]).is_ok());
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["SET", &a, "new"]).text(), "QUEUED", "{model}");
        assert_eq!(c.cmd(&["GET", &b]).text(), "QUEUED", "{model}");
        let exec = c.cmd(&["EXEC"]);
        assert!(
            exec.err().is_some_and(|e| e.starts_with("TRYAGAIN")),
            "{model}: {exec:?}"
        );
        assert!(c.cmd(&["ASKING"]).is_ok());
        assert_eq!(c.cmd(&["GET", &a]).text(), "1", "{model}: nothing ran");

        // On the migrating source, `b` leaving between the queue and EXEC.
        let (nodes, tag) = migrating_pair(model, "tx-left", &["a", "b"]);
        let (a, b) = (format!("{{{tag}}}a"), format!("{{{tag}}}b"));
        let mut c = nodes[0].conn();
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["SET", &a, "new"]).text(), "QUEUED", "{model}");
        assert_eq!(c.cmd(&["GET", &b]).text(), "QUEUED", "{model}");
        migrate_keys(&nodes, &tag, &["b"]);
        let exec = c.cmd(&["EXEC"]);
        assert!(
            exec.err().is_some_and(|e| e.starts_with("TRYAGAIN")),
            "{model}: {exec:?}"
        );
        assert_eq!(c.cmd(&["GET", &a]).text(), "1", "{model}: nothing ran");

        // And both of them leaving: `-ASK`, to where they are now.
        let (nodes, tag) = migrating_pair(model, "tx-gone", &["a", "b"]);
        let (a, b) = (format!("{{{tag}}}a"), format!("{{{tag}}}b"));
        let mut c = nodes[0].conn();
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["SET", &a, "new"]).text(), "QUEUED", "{model}");
        assert_eq!(c.cmd(&["GET", &b]).text(), "QUEUED", "{model}");
        migrate_keys(&nodes, &tag, &["a", "b"]);
        let exec = c.cmd(&["EXEC"]);
        assert!(
            exec.err().is_some_and(|e| e.starts_with("ASK ")),
            "{model}: {exec:?}"
        );
        let mut d = nodes[1].conn();
        assert!(d.cmd(&["ASKING"]).is_ok());
        assert_eq!(d.cmd(&["GET", &a]).text(), "1", "{model}: nothing ran");
    }
}

/// A key the queue itself makes, on the importing node: routed as it is
/// before the queue runs (not there), the transaction runs here, as in
/// Redis 8.
#[test]
fn exec_on_an_importing_node_runs_a_queue_that_makes_its_key() {
    for model in io_models() {
        let (nodes, tag) = migrating_pair(model, "tx-make", &[]);
        let n = format!("{{{tag}}}n");
        let mut c = nodes[1].conn();
        assert!(c.cmd(&["ASKING"]).is_ok());
        assert!(c.cmd(&["MULTI"]).is_ok());
        assert_eq!(c.cmd(&["SET", &n, "v"]).text(), "QUEUED", "{model}");
        assert_eq!(c.cmd(&["GET", &n]).text(), "QUEUED", "{model}");
        let exec = c.cmd(&["EXEC"]);
        assert_eq!(
            exec.array(),
            [Resp::Simple("OK".into()), Resp::Bulk(b"v".to_vec())],
            "{model}: {exec:?}"
        );
    }
}

/// Vector sets of each quantization (the default one last) and a series.
const MOVED_VSETS: [(&str, &str); 4] = [
    ("vq8", "Q8"),
    ("vbin", "BIN"),
    ("vnoq", "NOQUANT"),
    ("vdef", ""),
];

/// [`MOVED_VSETS`] with attributes, and a series with labels and settings,
/// under `k`; `vq8` with a time to live.
fn add_vsets_and_series(c: &mut Conn, k: &dyn Fn(&str) -> String) {
    for (name, opt) in MOVED_VSETS {
        let key = k(name);
        for n in 0..8 {
            let v: Vec<String> = (0..16)
                .map(|i| (((i * 7 + n * 5) % 13) as f32 - 6.5).to_string())
                .collect();
            let e = format!("e{n}");
            let mut args = vec!["VADD", &key, "VALUES", "16"];
            args.extend(v.iter().map(String::as_str));
            args.push(&e);
            if !opt.is_empty() {
                args.push(opt);
            }
            assert_eq!(c.cmd(&args), Resp::Int(1), "{key} {e}");
        }
        assert_eq!(c.cmd(&["VSETATTR", &key, "e3", r#"{"n":3}"#]), Resp::Int(1));
    }
    assert_eq!(c.cmd(&["PEXPIRE", &k("vq8"), "500000"]), Resp::Int(1));
    assert!(
        c.cmd(&[
            "TS.CREATE",
            &k("ts"),
            "RETENTION",
            "100000",
            "CHUNK_SIZE",
            "128",
            "DUPLICATE_POLICY",
            "MAX",
            "LABELS",
            "kind",
            "moved722",
        ])
        .is_ok()
    );
    for (at, value) in [("1", "1.5"), ("2", "-2"), ("3", "1e300")] {
        assert_eq!(
            c.cmd(&["TS.ADD", &k("ts"), at, value]).int().to_string(),
            at
        );
    }
}

/// What a move must keep of [`add_vsets_and_series`]'s keys.
fn vsets_and_series(c: &mut Conn, k: &dyn Fn(&str) -> String) -> Vec<Resp> {
    let mut out = Vec::new();
    for (name, _) in MOVED_VSETS {
        let key = k(name);
        // Less `vset-uid`: each node numbers the sets it makes.
        out.push(match c.cmd(&["VINFO", &key]) {
            Resp::Array(items) => Resp::Array(
                items
                    .chunks(2)
                    .filter(|p| !matches!(&p[0], Resp::Simple(s) if s == "vset-uid"))
                    .flat_map(|p| p.to_vec())
                    .collect(),
            ),
            Resp::Map(pairs) => Resp::Map(
                pairs
                    .into_iter()
                    .filter(|(k, _)| !matches!(k, Resp::Simple(s) if s == "vset-uid"))
                    .collect(),
            ),
            other => other,
        });
        out.push(c.cmd(&["VCARD", &key]));
        out.push(c.cmd(&["VSIM", &key, "ELE", "e1", "COUNT", "4", "WITHSCORES"]));
        for n in 0..8 {
            let e = format!("e{n}");
            out.push(c.cmd(&["VEMB", &key, &e, "RAW"]));
            out.push(c.cmd(&["VGETATTR", &key, &e]));
        }
    }
    out.push(c.cmd(&["TS.RANGE", &k("ts"), "-", "+"]));
    let info = c.cmd(&["TS.INFO", &k("ts")]);
    for field in [
        "totalSamples",
        "retentionTime",
        "chunkSize",
        "duplicatePolicy",
        "labels",
    ] {
        out.push(task_field(&info, field));
    }
    out
}

/// After a move: the time to live came along, the series is found by its
/// label, and the Q8 and BIN sets still refuse another quantization. A
/// `NOQUANT` set takes one, as after a reload: its choice is not kept.
fn check_moved(c: &mut Conn, k: &dyn Fn(&str) -> String) {
    let pttl = c.cmd(&["PTTL", &k("vq8")]).int();
    assert!((1..=500_000).contains(&pttl), "PTTL {pttl}");
    assert_eq!(c.cmd(&["PTTL", &k("vbin")]).int(), -1);
    assert_eq!(
        c.cmd(&["TS.QUERYINDEX", "kind=moved722"]).array(),
        [Resp::Bulk(k("ts").into_bytes())]
    );
    let v: Vec<String> = (0..16).map(|i| (i as f32 + 0.5).to_string()).collect();
    for (name, opt, refused) in [
        ("vq8", "BIN", true),
        ("vbin", "Q8", true),
        ("vnoq", "Q8", false),
        ("vdef", "Q8", false),
    ] {
        let key = k(name);
        let mut args = vec!["VADD", &key, "VALUES", "16"];
        args.extend(v.iter().map(String::as_str));
        args.extend(["new", opt]);
        let r = c.cmd(&args);
        if refused {
            assert!(
                r.err().is_some_and(|e| e.contains("quantization mismatch")),
                "{name}: {r:?}"
            );
        } else {
            assert_eq!(r, Resp::Int(1), "{name}");
        }
    }
}

/// A slot holding vector sets of each quantization and a series moves by
/// `MIGRATE`, as the resharding tools move it, whole (#722).
#[test]
fn migrate_moves_a_slot_of_vector_sets_and_series_whole() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let tag = key_in(ranges[0].0..=ranges[0].1, "vs722");
    let slot = slot_of(&tag).to_string();
    let k = |name: &str| format!("{{{tag}}}:{name}");
    let mut s = src.conn();
    add_vsets_and_series(&mut s, &k);
    let before = vsets_and_series(&mut s, &k);

    assert!(
        dst.conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );
    let port = dst.port.to_string();
    let keys: Vec<String> = MOVED_VSETS
        .iter()
        .map(|(name, _)| *name)
        .chain(["ts"])
        .map(k)
        .collect();
    let mut args = vec!["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"];
    args.extend(keys.iter().map(String::as_str));
    let reply = s.cmd(&args);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
    for node in [dst, src] {
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
                .is_ok()
        );
    }

    let mut d = dst.conn();
    assert_eq!(d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 5);
    assert_eq!(vsets_and_series(&mut d, &k), before);
    check_moved(&mut d, &k);
}

/// The same slot moved by an atomic slot migration (#722).
#[test]
fn atomic_slot_migration_moves_vector_sets_and_series_whole() {
    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let tag = key_in(0..=1000, "vs722");
    let k = |name: &str| format!("{{{tag}}}:{name}");
    let mut s = src.conn();
    add_vsets_and_series(&mut s, &k);
    let before = vsets_and_series(&mut s, &k);

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(dst, &task_id);

    let mut d = dst.conn();
    assert_eq!(vsets_and_series(&mut d, &k), before);
    check_moved(&mut d, &k);
}

/// An atomic slot migration brings a value longer than the destination's
/// `client-query-buffer-limit`: the source's writes are not a client's.
#[test]
fn atomic_slot_migration_is_not_held_to_the_query_buffer_limit() {
    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let key = key_in(0..=1000, "qbl");
    // Of random bytes, so that no copy of it is much shorter.
    let mut seed = 1u64;
    let value: String = (0..3 << 20)
        .map(|_| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            char::from(b'0' + ((seed >> 57) as u8 % 64))
        })
        .collect();
    assert!(src.conn().cmd(&["SET", &key, &value]).is_ok());
    let mut d = dst.conn();
    assert!(
        d.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"])
            .is_ok()
    );

    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(dst, &task_id);
    assert_eq!(d.cmd(&["GET", &key]).text(), value);
    let stats = d.cmd(&["INFO", "stats"]).text();
    assert_eq!(
        info_field(&stats, "client_query_buffer_limit_disconnections").as_deref(),
        Some("0")
    );
}

/// Nor what the source sends while the destination holds its connection:
/// here for a pause of every client, set as the import begins.
#[test]
fn a_held_import_source_is_not_held_to_the_query_buffer_limit() {
    for &io in io_models() {
        let nodes = (0..2).map(|_| Node::start(&["--io-model", io])).collect();
        let (nodes, _) = form_cluster_of(nodes);
        let (src, dst) = (&nodes[0], &nodes[1]);
        let tag = key_in(0..=1000, "qblw");
        let value = "v".repeat(100_000);
        let mut s = src.conn();
        for i in 0..60 {
            assert!(
                s.cmd(&["SET", &format!("{{{tag}}}:{i}"), &value]).is_ok(),
                "{io}"
            );
        }
        let mut d = dst.conn();
        assert!(
            d.cmd(&["CONFIG", "SET", "client-query-buffer-limit", "1mb"])
                .is_ok()
        );
        let begun = d.pipeline(&[
            vec!["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"],
            vec!["CLIENT", "PAUSE", "3000", "ALL"],
        ]);
        let task_id = begun[0].text();
        assert_eq!(task_id.len(), 40, "{task_id}");
        assert!(begun[1].is_ok(), "{:?}", begun[1]);
        wait_import_completed(dst, &task_id);
        let slot = slot_of(&tag).to_string();
        assert_eq!(d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 60);
        let stats = d.cmd(&["INFO", "stats"]).text();
        assert_eq!(
            info_field(&stats, "client_query_buffer_limit_disconnections").as_deref(),
            Some("0"),
            "{io}"
        );
    }
}

/// An atomic slot migration carries the keys kept out of eviction (`BLESS`)
/// with their mark, and the others without one.
#[test]
fn atomic_slot_migration_carries_the_bless_mark() {
    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let tag = key_in(0..=1000, "bless");
    let k = |name: &str| format!("{{{tag}}}:{name}");
    let mut s = src.conn();
    for name in ["kept", "plain", "list"] {
        if name == "list" {
            assert_eq!(s.cmd(&["RPUSH", &k(name), "a", "b"]).int(), 2);
        } else {
            assert!(s.cmd(&["SET", &k(name), "v"]).is_ok());
        }
    }
    assert_eq!(s.cmd(&["BLESS", "SET", &k("kept"), "NO-EVICT"]).int(), 1);
    assert_eq!(s.cmd(&["BLESS", "SET", &k("list"), "NO-EVICT"]).int(), 1);

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(dst, &task_id);

    let mut d = dst.conn();
    let flags = |d: &mut Conn, name: &str| -> Vec<String> {
        d.cmd(&["BLESS", "GET", &k(name)])
            .array()
            .iter()
            .map(Resp::text)
            .collect()
    };
    assert_eq!(flags(&mut d, "kept"), ["NO-EVICT"]);
    assert_eq!(flags(&mut d, "list"), ["NO-EVICT"]);
    assert!(flags(&mut d, "plain").is_empty());
    let stats = d.cmd(&["INFO", "stats"]).text();
    assert_eq!(info_field(&stats, "blessed_keys").as_deref(), Some("2"));
}

/// `BLESS SCAN` returns the keys of the slots this node serves, as Redis
/// does: a marked key a node holds in a slot it is importing is left out
/// until the slot is its own.
#[test]
fn bless_scan_returns_the_keys_of_served_slots() {
    let (nodes, ranges) = form_cluster(2);
    let (a, b) = (&nodes[0], &nodes[1]);
    let (a_id, b_id) = (a.id(), b.id());
    let tag = key_in(ranges[0].0..=ranges[0].1, "blessscan");
    let slot = slot_of(&tag).to_string();
    let key = format!("{{{tag}}}:k");
    let mut ca = a.conn();
    let mut cb = b.conn();
    assert!(ca.cmd(&["SET", &key, "v"]).is_ok());
    assert!(
        cb.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &a_id])
            .is_ok()
    );
    assert!(
        ca.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &b_id])
            .is_ok()
    );
    let b_port = b.port.to_string();
    assert!(
        ca.cmd(&["MIGRATE", "127.0.0.1", &b_port, &key, "0", "5000"])
            .is_ok()
    );
    assert!(cb.cmd(&["ASKING"]).is_ok());
    assert_eq!(cb.cmd(&["BLESS", "SET", &key, "NO-EVICT"]).int(), 1);
    let scanned = |c: &mut Conn| -> Vec<String> {
        let reply = c.cmd(&["BLESS", "SCAN", "0", "NO-EVICT", "COUNT", "1000"]);
        reply.array()[1].array().iter().map(Resp::text).collect()
    };
    assert!(scanned(&mut cb).is_empty(), "a slot being imported");
    for node in [&mut ca, &mut cb] {
        assert!(
            node.cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &b_id])
                .is_ok()
        );
    }
    assert_eq!(scanned(&mut cb), std::slice::from_ref(&key));
    assert!(scanned(&mut ca).is_empty());
}

/// A slot left open by a reshard that stopped part way, with keys on both
/// sides, is closed by the commands `redis-cli --cluster fix` sends, and
/// every key reads back (#295). Fix picks the node with the most keys as
/// the owner and, on the other, deletes the slot (`DELSLOTS`), gives it to
/// the owner, sets it importing from there and moves its keys back. That
/// `DELSLOTS` was refused, for a slot another node owned, and the keys
/// already moved were left where no client was sent for them.
#[test]
fn redis_cli_cluster_fix_closes_an_interrupted_reshard() {
    let (nodes, ranges) = form_cluster(2);
    let (a, b) = (&nodes[0], &nodes[1]);
    let (a_id, b_id) = (a.id(), b.id());
    let tag = key_in(ranges[0].0..=ranges[0].1, "fix");
    let slot = slot_of(&tag).to_string();
    let keys: Vec<String> = (0..30).map(|i| format!("{{{tag}}}:{i}")).collect();
    let mut ca = a.conn();
    let mut cb = b.conn();
    for key in &keys {
        assert!(ca.cmd(&["SET", key, &format!("v-{key}")]).is_ok());
    }

    // The reshard: the slot opened on both sides, and 12 of the 30 keys
    // moved before it stopped.
    assert!(
        cb.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &a_id])
            .is_ok()
    );
    assert!(
        ca.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &b_id])
            .is_ok()
    );
    let a_port = a.port.to_string();
    let b_port = b.port.to_string();
    let mut migrate: Vec<&str> = vec!["MIGRATE", "127.0.0.1", &b_port, "", "0", "5000", "KEYS"];
    migrate.extend(keys[..12].iter().map(String::as_str));
    assert!(ca.cmd(&migrate).is_ok());
    assert_eq!(ca.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 18);
    assert_eq!(cb.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 12);

    // `--cluster fix`, as redis-cli 7.2 sends it (clusterManagerFixOpenSlot):
    // the node with the most keys, `a`, is the owner.
    assert!(ca.cmd(&["CLUSTER", "SETSLOT", &slot, "STABLE"]).is_ok());
    assert!(ca.cmd(&["MULTI"]).is_ok());
    ca.cmd(&["CLUSTER", "DELSLOTS", &slot]);
    ca.cmd(&["CLUSTER", "ADDSLOTS", &slot]);
    ca.cmd(&["CLUSTER", "BUMPEPOCH"]);
    let exec = ca.cmd(&["EXEC"]);
    assert!(exec.array()[1].is_ok(), "ADDSLOTS on the owner: {exec:?}");
    // On the other node, which holds keys of the slot.
    let reply = cb.cmd(&["CLUSTER", "DELSLOTS", &slot]);
    assert!(
        reply.is_ok(),
        "DELSLOTS of a slot another node owns: {reply:?}"
    );
    assert!(
        cb.cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &a_id])
            .is_ok()
    );
    assert!(
        cb.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &a_id])
            .is_ok()
    );
    // "Case 2": its keys go to the owner, then the slot is closed there.
    loop {
        let batch = cb.cmd(&["CLUSTER", "GETKEYSINSLOT", &slot, "10"]);
        let batch: Vec<String> = batch.array().iter().map(Resp::text).collect();
        if batch.is_empty() {
            break;
        }
        let mut migrate: Vec<&str> = vec!["MIGRATE", "127.0.0.1", &a_port, "", "0", "5000", "KEYS"];
        migrate.extend(batch.iter().map(String::as_str));
        let reply = cb.cmd(&migrate);
        assert!(reply.is_ok(), "MIGRATE back to the owner: {reply:?}");
    }
    assert!(cb.cmd(&["CLUSTER", "SETSLOT", &slot, "STABLE"]).is_ok());
    assert!(
        cb.cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &a_id])
            .is_ok()
    );

    // Every key reads back, from the owner, and the other node sends
    // clients there.
    for key in &keys {
        assert_eq!(ca.cmd(&["GET", key]).text(), format!("v-{key}"), "{key}");
    }
    assert_eq!(ca.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 30);
    let reply = cb.cmd(&["GET", &keys[0]]);
    assert!(
        reply
            .err()
            .is_some_and(|e| e.starts_with(&format!("MOVED {slot} 127.0.0.1:{a_port}"))),
        "{reply:?}"
    );
    wait_until(
        "both nodes to agree the slot is closed",
        Duration::from_secs(10),
        || {
            [a, b].iter().all(|n| {
                let nodes = n.conn().cmd(&["CLUSTER", "NODES"]).text();
                !nodes.contains('[') && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
}

/// Run `args` (a `MIGRATE`) on `node`, started with the failpoint
/// `migrate-before-delete`, and run `meanwhile` while it is stopped there:
/// after the destination has confirmed the keys, before the source deletes
/// them. `hit` is which time the node reaches the failpoint (from 1).
///
/// `MIGRATE` is sent a moment after connecting, once the node has found
/// nothing to read on the new connection and is waiting for it: the
/// `MIGRATE` then reaches the node the way it does on a busy machine, through
/// the worker polling the sockets, which then runs it. That worker used to
/// keep the polling for as long as the `MIGRATE` waited, and the write
/// meanwhile was never read; sent at once, it was only now and then.
fn migrate_with_writes_meanwhile(
    node: &Node,
    args: &[String],
    hit: u32,
    meanwhile: impl FnOnce(),
) -> Resp {
    let port = node.port;
    let args = args.to_vec();
    let migrate = std::thread::spawn(move || {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut conn = Conn::connect(port);
        std::thread::sleep(Duration::from_millis(100));
        conn.cmd(&refs)
    });
    let failpoint = node
        .dir
        .join(format!("failpoint.migrate-before-delete.{hit}"));
    wait_until(
        "MIGRATE to reach the failpoint",
        Duration::from_secs(10),
        || failpoint.exists(),
    );
    meanwhile();
    std::fs::remove_file(&failpoint).unwrap();
    migrate.join().unwrap()
}

/// One command on a connection of its own, in the background.
fn command_in_background(port: u16, args: &[&str]) -> std::thread::JoinHandle<Resp> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    std::thread::spawn(move || {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        Conn::connect(port).cmd(&refs)
    })
}

/// A `MIGRATE` that passed its connection's pause check before a
/// `CLIENT PAUSE WRITE` was set, and reached its gate after, is held with
/// the other writes: its key is neither sent nor deleted, and it is not
/// answered, until the pause ends. It used to move and delete the key after
/// the pause had been answered, a write after the offset a switchover reads
/// (#640).
#[test]
fn a_migrate_on_its_way_when_clients_are_paused_is_held() {
    let env = [("KIVIDB_TEST_PRE_GATE_DELAY_MS", "1500")];
    let (nodes, ranges) = form_cluster_with_env(2, &env);
    // Made by `DEBUG POPULATE`, none of whose arguments begins with
    // `stalled:`: the hook holds up only the first write that has one.
    let key = "stalled:0".to_string();
    let slot = slot_of(&key).to_string();
    let here = usize::from(!(ranges[0].0..=ranges[0].1).contains(&slot_of(&key)));
    let (src, dst) = (&nodes[here], &nodes[1 - here]);
    let mut s = src.conn();
    assert!(s.cmd(&["DEBUG", "POPULATE", "1", "stalled"]).is_ok());
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 1);
    let reply = dst
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src.id()]);
    assert!(reply.is_ok(), "SETSLOT IMPORTING: {reply:?}");
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst.id()])
            .is_ok()
    );

    let port = dst.port.to_string();
    let args = ["MIGRATE", "127.0.0.1", &port, &key, "0", "5000"];
    let mut m = src.conn();
    let mut raw = format!("*{}\r\n", args.len());
    for a in args {
        raw.push_str(&format!("${}\r\n{a}\r\n", a.len()));
    }
    m.stream.write_all(raw.as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mut a = src.conn();
    assert!(a.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]).is_ok());
    // Past the end of the hold-up: the MIGRATE has reached its gate. And
    // past the destination's own hold-up of the first write of the key
    // (its `RESTORE`), which a MIGRATE that was not held would be through
    // by now.
    std::thread::sleep(Duration::from_millis(4000));
    m.stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    assert!(
        m.read().is_err(),
        "the MIGRATE was answered while writes were paused"
    );
    m.stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    assert_eq!(
        a.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        1,
        "the MIGRATE deleted its key while writes were paused"
    );
    assert_eq!(
        dst.conn().cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        0
    );

    assert!(a.cmd(&["CLIENT", "UNPAUSE"]).is_ok());
    assert!(m.read().unwrap().is_ok(), "MIGRATE after the pause");
    assert_eq!(a.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
    assert_eq!(
        dst.conn().cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        1
    );
}

/// An `EXEC` that passed its pause check before a `CLIENT PAUSE WRITE`
/// was set, and reached its gates after, is held, and dispatched again when
/// the pause ends: its queue is routed again then, not let through on what
/// it was routed to before the pause. Its slot changed hands meanwhile, so
/// it is refused whole with `-MOVED` (#339).
#[test]
fn an_exec_held_by_a_pause_is_routed_again_when_dispatched_again() {
    let env = [("KIVIDB_TEST_PRE_GATE_DELAY_MS", "1500")];
    let (nodes, ranges) = form_cluster_with_env(2, &env);
    let tag = key_in(ranges[0].0..=ranges[0].1, "tx-pause");
    let slot = slot_of(&tag).to_string();
    let key = format!("stalled:{{{tag}}}a");
    let mut c = nodes[0].conn();
    assert!(c.cmd(&["MULTI"]).is_ok());
    assert_eq!(c.cmd(&["SET", &key, "1"]).text(), "QUEUED");
    c.stream.write_all(b"*1\r\n$4\r\nEXEC\r\n").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mut a = nodes[0].conn();
    assert!(a.cmd(&["CLIENT", "PAUSE", "30000", "WRITE"]).is_ok());
    for node in &nodes {
        let reply = node
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &nodes[1].id()]);
        assert!(reply.is_ok(), "SETSLOT NODE: {reply:?}");
    }
    // Past the end of the hold-up: the EXEC has reached its gates.
    std::thread::sleep(Duration::from_millis(2000));
    c.stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    assert!(
        c.read().is_err(),
        "EXEC was answered while writes were paused"
    );
    c.stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();

    assert!(a.cmd(&["CLIENT", "UNPAUSE"]).is_ok());
    let exec = c.read().unwrap();
    assert!(
        exec.err().is_some_and(|e| e.starts_with("MOVED")),
        "{exec:?}"
    );
    assert_eq!(a.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
}

/// A write to a key while `MIGRATE` has it on the wire is not lost (#274),
/// and does not make the `MIGRATE` fail either (#295): it waits until the
/// key has moved, and is then sent on with `-ASK`, as in Redis, where
/// `MIGRATE` blocks the server for its round trip. Before, the write was
/// applied here and `MIGRATE` answered `TRYAGAIN`, which stops
/// `redis-cli --cluster reshard`. The replicas delete what was moved.
#[test]
fn a_write_while_migrate_is_on_the_wire_waits_for_it_and_is_not_lost() {
    let env = [("KIVIDB_TEST_FAILPOINTS", "migrate-before-delete")];
    let (nodes, ranges) = form_cluster_with_env(2, &env);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let replica = add_replica(&nodes, src);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 3);
    }
    let (src_id, dst_id) = (src.id(), dst.id());

    // Keys of one slot without a hash tag: a build with Lua locks a tagged
    // key's tag for the whole of a command that names it
    // (`lua-parallel-scripts`), MIGRATE's round trip included.
    let names = ["a", "counter", "c", "ttl"];
    let first = key_in(ranges[0].0..=ranges[0].1, "race");
    let slot_number = slot_of(&first);
    let keys: Vec<String> = (0..)
        .map(|i| format!("race:{i}"))
        .filter(|key| slot_of(key) == slot_number)
        .take(names.len())
        .collect();
    let slot = slot_number.to_string();
    let k = |name: &str| keys[names.iter().position(|n| *n == name).unwrap()].clone();
    let mut s = src.conn();
    for name in names {
        assert!(s.cmd(&["SET", &k(name), "1"]).is_ok());
    }
    let reply = dst
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id]);
    assert!(reply.is_ok(), "SETSLOT IMPORTING: {reply:?}");
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );
    let port = dst.port.to_string();
    let ask = format!("ASK {slot} 127.0.0.1:{}", dst.port);
    let mut d = dst.conn();

    // The KEYS form: `counter` is written while the keys travel.
    let mut args: Vec<String> = ["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.extend(["a", "counter", "c"].iter().map(|n| k(n)));
    let mut write = None;
    let reply = migrate_with_writes_meanwhile(src, &args, 1, || {
        let incr = command_in_background(src.port, &["INCR", &k("counter")]);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!incr.is_finished(), "the write waits for the move");
        write = Some(incr);
    });
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    let reply = write.unwrap().join().unwrap();
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&ask)),
        "the write is sent on: {reply:?}"
    );
    // Where a cluster client sends it.
    assert!(d.cmd(&["ASKING"]).is_ok());
    assert_eq!(d.cmd(&["INCR", &k("counter")]).int(), 2);
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 1);
    assert_eq!(d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 3);

    // The key form: a new time to live is a write too.
    let args: Vec<String> = ["MIGRATE", "127.0.0.1", &port, &k("ttl"), "0", "5000"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut write = None;
    let reply = migrate_with_writes_meanwhile(src, &args, 2, || {
        let pexpire = command_in_background(src.port, &["PEXPIRE", &k("ttl"), "500000"]);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!pexpire.is_finished(), "the write waits for the move");
        write = Some(pexpire);
    });
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    let reply = write.unwrap().join().unwrap();
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&ask)),
        "the write is sent on: {reply:?}"
    );
    assert!(d.cmd(&["ASKING"]).is_ok());
    assert_eq!(d.cmd(&["PEXPIRE", &k("ttl"), "500000"]).int(), 1);
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);

    // The replica deleted what its master moved.
    assert_eq!(s.cmd(&["WAIT", "1", "10000"]).int(), 1);
    let mut r = replica.conn();
    assert!(r.cmd(&["READONLY"]).is_ok());
    assert_eq!(r.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);

    for node in [dst, src] {
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
                .is_ok()
        );
    }
    let mut d = dst.conn();
    assert_eq!(d.cmd(&["GET", &k("counter")]).text(), "2");
    assert_eq!(d.cmd(&["GET", &k("a")]).text(), "1");
    assert_eq!(d.cmd(&["GET", &k("c")]).text(), "1");
    assert!(d.cmd(&["PTTL", &k("ttl")]).int() > 400_000);
}

/// A write routed here while its key was here, and held up before the write
/// gate while a whole `MIGRATE` of that key ran (marked, cut, sent, deleted
/// here, let go of), is sent on with `-ASK` once it reaches the gate. It
/// used to run here, on a key that had left, and make it again: a wrong
/// reply, and a copy the cluster no longer routes to, whose writes were
/// lost when the reshard finished (#331). The same for a transaction, watched
/// or not, and a script. The source's commands wait at the failpoint `routed`
/// once they have been routed (`KIVIDB_TEST_STALL_KEYS`), as one can on a
/// busy machine.
#[test]
fn a_write_routed_before_its_key_moved_is_sent_on_not_run_here() {
    // Four keys of one slot of the source's half, without a hash tag (see
    // above).
    let first = key_in(0..=8191, "routed");
    let slot_number = slot_of(&first);
    let keys: Vec<String> = (0..)
        .map(|i| format!("routed:{i}"))
        .filter(|key| slot_of(key) == slot_number)
        .take(4)
        .collect();
    let stall_keys = keys.join(",");
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed"),
        ("KIVIDB_TEST_STALL_KEYS", stall_keys.as_str()),
    ];
    let (nodes, ranges) = form_cluster_of(vec![Node::start_with_env(&[], &env), Node::start(&[])]);
    assert_eq!(ranges[0], (0, 8191));
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let slot = slot_number.to_string();
    let port = dst.port.to_string();
    let ask = format!("ASK {slot} 127.0.0.1:{}", dst.port);

    // Commands on one connection to the source, in the background: the
    // reply to the last.
    let in_background = |commands: &[&[&str]]| {
        let commands: Vec<Vec<String>> = commands
            .iter()
            .map(|args| args.iter().map(|a| a.to_string()).collect())
            .collect();
        let port = src.port;
        std::thread::spawn(move || {
            let mut conn = Conn::connect(port);
            let mut last = None;
            for args in &commands {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                last = Some(conn.cmd(&refs));
            }
            last.unwrap()
        })
    };
    let mut hit = 0;
    let held = |reached: &mut u32| {
        *reached += 1;
        let failpoint = src.dir.join(format!("failpoint.routed.{reached}"));
        wait_until(
            "the command to be routed and held",
            Duration::from_secs(10),
            || failpoint.exists(),
        );
        failpoint
    };

    let set = in_background(&[&[
        "MSET", &keys[0], "5", &keys[1], "5", &keys[2], "5", &keys[3], "5",
    ]]);
    std::fs::remove_file(held(&mut hit)).unwrap();
    assert!(set.join().unwrap().is_ok());
    let reply = dst
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id]);
    assert!(reply.is_ok(), "SETSLOT IMPORTING: {reply:?}");
    let reply = src
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id]);
    assert!(reply.is_ok(), "SETSLOT MIGRATING: {reply:?}");

    // `commands` routed here, then `key` moved whole while they wait, then
    // let go of: the reply to the last of them.
    let mut routed_then_moved = |commands: &[&[&str]], key: &str| {
        let write = in_background(commands);
        let failpoint = held(&mut hit);
        let reply = src
            .conn()
            .cmd(&["MIGRATE", "127.0.0.1", &port, key, "0", "5000"]);
        assert!(reply.is_ok(), "MIGRATE: {reply:?}");
        std::fs::remove_file(failpoint).unwrap();
        write.join().unwrap()
    };

    let reply = routed_then_moved(&[&["INCR", &keys[0]]], &keys[0]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&ask)),
        "the write is sent on: {reply:?}"
    );
    let reply = routed_then_moved(&[&["MULTI"], &["SET", &keys[1], "7"], &["EXEC"]], &keys[1]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&ask)),
        "the transaction is sent on: {reply:?}"
    );
    // A watched transaction of plain SETs takes a path of its own, which does
    // not route its commands again. It watches a key that stays: the move of
    // a watched key would abort it anyway.
    let reply = routed_then_moved(
        &[
            &["WATCH", &keys[3]],
            &["MULTI"],
            &["SET", &keys[2], "7"],
            &["EXEC"],
        ],
        &keys[2],
    );
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&ask)),
        "the watched transaction is sent on: {reply:?}"
    );
    #[cfg(feature = "lua")]
    {
        let script = "return redis.call('SET', KEYS[1], ARGV[1])";
        let reply = routed_then_moved(&[&["EVAL", script, "1", &keys[3], "9"]], &keys[3]);
        assert!(
            reply.err().is_some_and(|e| e.starts_with(&ask)),
            "the script is sent on: {reply:?}"
        );
    }
    let moved = &keys[..if cfg!(feature = "lua") { 4 } else { 3 }];

    // Nothing was made again here, and the destination has each key as it
    // was sent.
    let left = (keys.len() - moved.len()) as i64;
    assert_eq!(
        src.conn().cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        left
    );
    let mut d = dst.conn();
    for key in moved {
        assert!(d.cmd(&["ASKING"]).is_ok());
        assert_eq!(d.cmd(&["GET", key]).text(), "5", "{key}");
    }
    // Where the client's retry goes.
    assert!(d.cmd(&["ASKING"]).is_ok());
    assert_eq!(d.cmd(&["INCR", &keys[0]]).int(), 6);
}

/// Clients write to every key of a slot, without a pause, while `MIGRATE`
/// moves the keys a few at a time: every `MIGRATE` succeeds — none answers
/// `TRYAGAIN` — and the destination holds every write a client was told
/// had succeeded, to counters, lists and hashes (#295). A write to a key
/// that has left is sent on with `-ASK`, and the client follows it there.
#[test]
fn migrate_under_writes_to_its_keys_succeeds_and_keeps_every_write() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());

    // Without a hash tag, as above.
    let first = key_in(ranges[0].0..=ranges[0].1, "busy");
    let slot_number = slot_of(&first);
    let keys: Vec<String> = (0..)
        .map(|i| format!("busy:{i}"))
        .filter(|key| slot_of(key) == slot_number)
        .take(48)
        .collect();
    let slot = slot_number.to_string();
    let mut s = src.conn();
    // A counter, a list and a hash in turn, each with something in it; the
    // hashes also with a field whose time runs out as they move, which a
    // read (`HGETALL`, below) drops: not a write, and no reason for
    // `TRYAGAIN`.
    for (i, key) in keys.iter().enumerate() {
        let reply = match i % 3 {
            0 => s.cmd(&["SET", key, "0"]),
            1 => s.cmd(&["RPUSH", key, "first"]),
            _ => s.cmd(&["HSET", key, "first", "1", "brief", "1"]),
        };
        assert!(reply.err().is_none(), "{reply:?}");
        if i % 3 == 2 {
            let ms = (300 + 20 * i).to_string();
            let reply = s.cmd(&["HPEXPIRE", key, &ms, "FIELDS", "1", "brief"]);
            assert_eq!(reply.array()[0].int(), 1, "{reply:?}");
        }
    }
    assert!(
        dst.conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );

    let stop = Arc::new(AtomicBool::new(false));
    let ask = format!("ASK {slot} ");
    let writers: Vec<_> = (0..4)
        .map(|w| {
            let mine: Vec<(usize, String)> = keys
                .iter()
                .cloned()
                .enumerate()
                .filter(|(i, _)| i % 4 == w)
                .collect();
            let (stop, ask) = (Arc::clone(&stop), ask.clone());
            let (src_port, dst_port) = (src.port, dst.port);
            std::thread::spawn(move || {
                let mut here = Conn::connect(src_port);
                let mut there = Conn::connect(dst_port);
                let mut acked = vec![0u64; mine.len()];
                let mut n = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    for (at, (i, key)) in mine.iter().enumerate() {
                        n += 1;
                        let field = format!("w{w}:{n}");
                        let args: Vec<&str> = match i % 3 {
                            0 => vec!["INCR", key.as_str()],
                            1 => vec!["RPUSH", key.as_str(), field.as_str()],
                            _ => vec!["HSET", key.as_str(), field.as_str(), "1"],
                        };
                        let mut reply = here.cmd(&args);
                        if reply.err().is_some_and(|e| e.starts_with(&ask)) {
                            assert!(there.cmd(&["ASKING"]).is_ok());
                            reply = there.cmd(&args);
                        }
                        assert!(reply.err().is_none(), "{args:?}: {reply:?}");
                        acked[at] += 1;
                        if i % 3 == 2 {
                            let reply = here.cmd(&["HGETALL", key]);
                            assert!(reply.err().is_none_or(|e| e.starts_with(&ask)), "{reply:?}");
                        }
                    }
                }
                mine.into_iter()
                    .map(|(i, _)| i)
                    .zip(acked)
                    .collect::<Vec<_>>()
            })
        })
        .collect();

    // The keys go four at a time, as redis-cli moves them (in batches).
    std::thread::sleep(Duration::from_millis(200));
    let port = dst.port.to_string();
    let mut batches = 0;
    loop {
        let batch = s.cmd(&["CLUSTER", "GETKEYSINSLOT", &slot, "4"]);
        let batch: Vec<String> = batch.array().iter().map(Resp::text).collect();
        if batch.is_empty() {
            break;
        }
        let mut args: Vec<&str> = vec!["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"];
        args.extend(batch.iter().map(String::as_str));
        let reply = s.cmd(&args);
        assert!(reply.is_ok(), "MIGRATE under writes: {reply:?}");
        batches += 1;
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(batches >= 12, "{batches} batches");
    std::thread::sleep(Duration::from_millis(200));
    stop.store(true, Ordering::Relaxed);
    let mut acked = vec![0u64; keys.len()];
    for writer in writers {
        for (i, count) in writer.join().unwrap() {
            acked[i] = count;
        }
    }

    for node in [dst, src] {
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
                .is_ok()
        );
    }
    // Past the last `brief` field's time.
    std::thread::sleep(Duration::from_millis(1300));
    let mut d = dst.conn();
    assert_eq!(
        d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        keys.len() as i64
    );
    for (i, key) in keys.iter().enumerate() {
        assert!(acked[i] > 0, "{key} was written");
        let (held, written) = match i % 3 {
            0 => (
                d.cmd(&["GET", key]).text().parse::<u64>().unwrap(),
                acked[i],
            ),
            1 => (d.cmd(&["LLEN", key]).int() as u64, acked[i] + 1),
            // `brief` has gone by now (and `HGETALL` drops what is due).
            _ => (
                d.cmd(&["HGETALL", key]).array().len() as u64 / 2,
                acked[i] + 1,
            ),
        };
        assert_eq!(
            held, written,
            "{key}: acknowledged writes at the destination"
        );
    }
}

/// A write that comes right after `MIGRATE` has deleted a key reaches the
/// replicas after the key's `DEL`, as it reached the store after the
/// deletion (#274). The deletion and its `DEL` were two steps, the `DEL`
/// sent by the handler once `MIGRATE` had answered: a `SET` of the key in
/// between was sent first, and a replica applied `SET` then `DEL`, losing
/// the key its master kept.
///
/// The slot is importing at the destination but not migrating here (as a
/// tool may leave it), so this node serves a write to the key once it is
/// gone instead of redirecting it.
#[test]
fn a_write_right_after_migrate_deletes_a_key_reaches_replicas_in_order() {
    let env = [("KIVIDB_TEST_FAILPOINTS", "migrate-deleted")];
    let (nodes, ranges) = form_cluster_with_env(2, &env);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let replica = add_replica(&nodes, src);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 3);
    }
    let src_id = src.id();

    let key = key_in(ranges[0].0..=ranges[0].1, "order");
    let slot = slot_of(&key).to_string();
    let mut s = src.conn();
    assert!(s.cmd(&["SET", &key, "old"]).is_ok());
    let reply = dst
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id]);
    assert!(reply.is_ok(), "SETSLOT IMPORTING: {reply:?}");

    let (port, dst_port) = (src.port, dst.port.to_string());
    let moved_key = key.clone();
    let migrate = std::thread::spawn(move || {
        Conn::connect(port).cmd(&["MIGRATE", "127.0.0.1", &dst_port, &moved_key, "0", "5000"])
    });
    let failpoint = src.dir.join("failpoint.migrate-deleted.1");
    wait_until(
        "MIGRATE to reach the failpoint",
        Duration::from_secs(10),
        || failpoint.exists(),
    );
    // The key is gone here; a SET makes it again. Before the fix it was
    // answered (and sent on) at once; now it waits for the `DEL` to go first.
    let set_key = key.clone();
    let set = std::thread::spawn(move || Conn::connect(port).cmd(&["SET", &set_key, "new"]));
    std::thread::sleep(Duration::from_millis(300));
    std::fs::remove_file(&failpoint).unwrap();
    let reply = migrate.join().unwrap();
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    assert!(set.join().unwrap().is_ok());

    assert_eq!(s.cmd(&["GET", &key]).text(), "new");
    assert_eq!(s.cmd(&["WAIT", "1", "10000"]).int(), 1);
    let mut r = replica.conn();
    assert!(r.cmd(&["READONLY"]).is_ok());
    assert_eq!(r.cmd(&["GET", &key]), Resp::Bulk(b"new".to_vec()));
}

// ── Atomic slot migration (CLUSTER MIGRATION) ─────────────────────────────────

/// One field of a task from `CLUSTER MIGRATION STATUS`.
/// The destination of an import goes down before it takes the slots over:
/// what it had received is deleted when it comes back, and the source still
/// serves all of it (#108). It used to stay: unreachable (MOVED), but in
/// DBSIZE, KEYS and snapshots, and live again if the slots came back.
#[test]
fn keys_of_an_import_cut_short_by_a_restart_are_dropped() {
    let (mut nodes, _) = form_cluster(2);
    let mut s = nodes[0].conn();
    let big = "x".repeat(20_000);
    let mut inside: Vec<String> = Vec::new();
    for i in 0..6000 {
        let key = format!("big:{i}");
        if slot_of(&key) <= 4000 {
            assert!(s.cmd(&["SET", &key, &big]).is_ok());
            inside.push(key);
        }
    }

    // What arrives has to outlive the restart, as it does with an AOF.
    let mut d = nodes[1].conn();
    assert!(d.cmd(&["CONFIG", "SET", "appendonly", "yes"]).is_ok());
    assert!(d.cmd(&["CONFIG", "REWRITE"]).is_ok());
    wait_until("the AOF to be on", Duration::from_secs(20), || {
        d.cmd(&["INFO", "persistence"])
            .text()
            .contains("aof_rewrite_in_progress:0")
    });
    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "4000"])
        .text();
    wait_until("some keys to arrive", Duration::from_secs(20), || {
        d.cmd(&["DBSIZE"]).int() > 200
    });
    // Long enough for the AOF to have them on disk (fsync every second).
    std::thread::sleep(Duration::from_millis(1500));
    nodes[1].kill();
    let first = slot_of(&inside[0]).to_string();
    if s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &first]).int() == 0 {
        // Quick enough to take the slots over first: nothing to check.
        return;
    }
    let _ = task_id;

    nodes[1].spawn();
    let mut d = nodes[1].conn();
    wait_until(
        "the restarted destination to drop the partial import",
        Duration::from_secs(30),
        || d.cmd(&["DBSIZE"]).int() == 0,
    );
    // The source has it all, and the cluster agrees it owns it.
    for key in inside.iter().step_by(13) {
        assert_eq!(s.cmd(&["STRLEN", key]).int(), 20_000, "{key}");
    }
    // It answers CLUSTERDOWN until it has heard from the source.
    wait_until(
        "the restarted destination to send clients to the source",
        Duration::from_secs(20),
        || {
            d.cmd(&["GET", &inside[0]])
                .err()
                .is_some_and(|e| e.starts_with("MOVED"))
        },
    );
    // And a later import of the same slots starts from nothing and completes.
    let again = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "4000"])
        .text();
    wait_until(
        "the second import to complete",
        Duration::from_secs(60),
        || {
            let status = d.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &again]);
            status
                .array()
                .first()
                .is_some_and(|task| task_field(task, "state").text() == "completed")
        },
    );
    for key in inside.iter().step_by(13) {
        assert_eq!(d.cmd(&["STRLEN", key]).int(), 20_000, "{key}");
    }
}

fn task_field(task: &Resp, name: &str) -> Resp {
    task.array()
        .chunks(2)
        .find(|pair| pair[0].text() == name)
        .map(|pair| pair[1].clone())
        .unwrap_or_else(|| panic!("no {name} in {task:?}"))
}

/// A new master takes slots from each of the others in turn, as
/// `redis-cli --cluster reshard` has it do: every node ends up agreeing who
/// owns what. Its epoch used to count up from its own, so its later claims
/// were no newer than the owners' and the other nodes kept the old owners.
#[test]
fn slots_taken_from_every_master_are_agreed_on_by_all() {
    // Formed as redis-cli --cluster create forms one: an epoch per node.
    let mut nodes: Vec<Node> = (0..3).map(|_| Node::start(&[])).collect();
    let ranges = [(0u16, 5460u16), (5461, 10922), (10923, 16383)];
    for (i, (node, (a, b))) in nodes.iter().zip(&ranges).enumerate() {
        let mut c = node.conn();
        let epoch = (i + 1).to_string();
        assert!(c.cmd(&["CLUSTER", "SET-CONFIG-EPOCH", &epoch]).is_ok());
        let r = c.cmd(&["CLUSTER", "ADDSLOTSRANGE", &a.to_string(), &b.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
    for node in &nodes[1..] {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &node.port.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    let joiner = Node::start(&[]);
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &joiner.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    nodes.push(joiner);
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 4);

    let mut j = nodes[3].conn();
    for (start, _) in &ranges {
        let (a, b) = (start.to_string(), (start + 99).to_string());
        let id = j.cmd(&["CLUSTER", "MIGRATION", "IMPORT", &a, &b]).text();
        wait_until("the import to finish", Duration::from_secs(30), || {
            let status = j.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &id]);
            status
                .array()
                .first()
                .is_some_and(|t| task_field(t, "state").text() == "completed")
        });
    }
    let joiner_id = nodes[3].id();
    wait_until("every node to agree", Duration::from_secs(20), || {
        nodes.iter().all(|n| {
            let text = n.conn().cmd(&["CLUSTER", "NODES"]).text();
            let line = text
                .lines()
                .find(|l| l.starts_with(&joiner_id))
                .unwrap_or("");
            ranges
                .iter()
                .all(|(s, _)| line.contains(&format!(" {}-{}", s, s + 99)))
        })
    });
}

/// A whole slot range moves to another master while a client keeps writing
/// to it. The client never sees -ASK or -TRYAGAIN — only, at the end, the
/// -MOVED that tells it where the slots now live — and no acknowledged write
/// is lost or applied twice.
#[test]
fn atomic_slot_migration_moves_a_range_under_load() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let dst_replica = add_replica(&nodes, dst);
    wait_cluster_ok(&[src, dst, &dst_replica], 3);
    let moving = 0..=1000u16;

    // Keys of several types in the range, some with a TTL, and one outside it.
    let mut s = src.conn();
    let mut inside: Vec<String> = Vec::new();
    for i in 0..4000 {
        let key = format!("k:{i}");
        if moving.contains(&slot_of(&key)) {
            assert!(s.cmd(&["SET", &key, &format!("v{i}")]).is_ok());
            inside.push(key);
        }
    }
    assert!(inside.len() > 100, "{} keys in the range", inside.len());
    let ttl_key = key_in(moving.clone(), "ttl");
    let list_key = key_in(moving.clone(), "list");
    let stream_key = key_in(moving.clone(), "stream");
    let counter = key_in(moving.clone(), "counter");
    let outside = key_in(2000..=8191, "outside");
    assert!(s.cmd(&["SET", &ttl_key, "v", "EX", "1000"]).is_ok());
    assert_eq!(s.cmd(&["RPUSH", &list_key, "a", "b", "c"]).int(), 3);
    let added = s.cmd(&["XADD", &stream_key, "IDMP", "p", "m1", "*", "f", "v"]);
    assert!(matches!(added, Resp::Bulk(_)), "{added:?}");
    assert!(s.cmd(&["SET", &outside, "stays"]).is_ok());
    assert!(s.cmd(&["SET", &counter, "0"]).is_ok());

    // A writer that follows -MOVED and tolerates nothing else.
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let stop = Arc::clone(&stop);
        let counter = counter.clone();
        let ports = [src.port, dst.port];
        std::thread::spawn(move || {
            let (mut target, mut acked, mut moved) = (0usize, 0i64, 0u32);
            let mut conn = Conn::connect(ports[target]);
            while !stop.load(Ordering::Relaxed) {
                match conn.cmd(&["INCR", &counter]) {
                    Resp::Int(_) => acked += 1,
                    Resp::Error(e) if e.starts_with("MOVED") => {
                        moved += 1;
                        target = 1 - target;
                        conn = Conn::connect(ports[target]);
                    }
                    other => panic!("the writer saw {other:?}"),
                }
            }
            (acked, moved)
        })
    };
    std::thread::sleep(Duration::from_millis(200));

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until("the import to complete", Duration::from_secs(60), || {
        let status = dst
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
        let task = &status.array()[0];
        let state = task_field(task, "state").text();
        assert!(state == "in_progress" || state == "completed", "{task:?}");
        state == "completed"
    });
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);
    let (acked, moved) = writer.join().unwrap();
    assert!(acked > 0);
    assert_eq!(moved, 1, "one redirect, from the old owner to the new");

    // The destination owns the range and has everything, exactly once.
    let mut d = dst.conn();
    assert_eq!(d.cmd(&["GET", &counter]).text(), acked.to_string());
    for key in &inside {
        assert_eq!(d.cmd(&["GET", key]).text(), format!("v{}", &key[2..]));
    }
    let ttl = d.cmd(&["TTL", &ttl_key]).int();
    assert!((1..=1000).contains(&ttl), "TTL after migration was {ttl}");
    assert_eq!(d.cmd(&["LLEN", &list_key]).int(), 3);
    assert_eq!(d.cmd(&["XLEN", &stream_key]).int(), 1);
    // What the stream remembers about its producers moved with it.
    let retry = d.cmd(&["XADD", &stream_key, "IDMP", "p", "m1", "*", "f", "v"]);
    assert_eq!(retry, added);
    assert_eq!(d.cmd(&["XLEN", &stream_key]).int(), 1);

    // The source kept what was not moving, dropped what was, and redirects.
    let mut s = src.conn();
    assert_eq!(s.cmd(&["GET", &outside]).text(), "stays");
    wait_until(
        "the source to drop the keys",
        Duration::from_secs(10),
        || {
            inside.iter().step_by(11).all(|key| {
                let slot = slot_of(key).to_string();
                s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int() == 0
            })
        },
    );
    let slot = slot_of(&inside[0]);
    let reply = s.cmd(&["GET", &inside[0]]);
    assert_eq!(
        reply.err().expect("a redirect"),
        format!("MOVED {slot} 127.0.0.1:{}", dst.port)
    );

    // Both sides report the task, and the cluster is whole. The source records
    // it completed once its nodes.conf is saved, which on a busy disk is a
    // moment after it has dropped the keys.
    wait_until(
        "the source to record the task completed",
        Duration::from_secs(10),
        || {
            let on_src = s.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ALL"]);
            task_field(&on_src.array()[0], "state").text() == "completed"
        },
    );
    let on_src = s.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ALL"]);
    let task = &on_src.array()[0];
    assert_eq!(task_field(task, "id").text(), task_id);
    assert_eq!(task_field(task, "operation").text(), "migrate");
    assert_eq!(task_field(task, "state").text(), "completed");
    assert_eq!(task_field(task, "slots").text(), "0-1000");
    assert_eq!(task_field(task, "source").text(), src.id());
    assert_eq!(task_field(task, "dest").text(), dst.id());
    assert_eq!(task_field(task, "last_error").text(), "");
    // Every pause of client writes is counted: the capture at the start as
    // well as the handoff. It used to count only the handoff.
    let total = task_field(task, "write_pause_ms").int();
    let capture = task_field(task, "capture_pause_ms").int();
    assert!(capture >= 0 && total >= capture, "{total} {capture}");
    let on_dst = d.cmd(&["CLUSTER", "MIGRATION", "STATUS"]);
    assert_eq!(task_field(&on_dst.array()[0], "operation").text(), "import");
    let dst_id = dst.id();
    wait_until(
        "every node to agree on the new owner",
        Duration::from_secs(20),
        || {
            [src, dst, &dst_replica].iter().all(|n| {
                n.cluster_info("cluster_state") == "ok"
                    && n.conn()
                        .cmd(&["CLUSTER", "NODES"])
                        .text()
                        .lines()
                        .any(|l| l.starts_with(&dst_id) && l.contains(" 0-1000"))
            })
        },
    );
    assert_eq!(src.cluster_info("cluster_slots_assigned"), "16384");

    // The destination's replica received the imported keys through ordinary
    // replication.
    let mut r = dst_replica.conn();
    assert!(r.cmd(&["READONLY"]).is_ok());
    wait_until(
        "the replica to have the migrated data",
        Duration::from_secs(10),
        || r.cmd(&["GET", &counter]) == Resp::Bulk(acked.to_string().into_bytes()),
    );
    assert_eq!(
        r.cmd(&["GET", &inside[0]]).text(),
        format!("v{}", &inside[0][2..])
    );
    assert_eq!(r.cmd(&["LLEN", &list_key]).int(), 3);
}

/// What a key holds, as the writer of the test below knows it.
#[derive(Clone, Debug, PartialEq)]
enum Held {
    Str(String),
    Hash(std::collections::BTreeMap<String, String>),
    List(std::collections::VecDeque<String>),
}

/// A slot of hashes, lists and strings, more keys than one round of the
/// capture takes, and a pair of time series linked by a compaction rule,
/// moves while a client keeps writing to it: `HSET`, `LPUSH` and `LPOP` on
/// keys taken already or not yet, `SET`, `DEL`, `EXPIRE`, and `RENAME`s
/// from one to the other. The destination ends with every key as the
/// client's acknowledged writes left it, and the rule between the series.
#[test]
fn atomic_slot_migration_keeps_every_write_made_during_its_capture() {
    use std::collections::{BTreeMap, HashMap, VecDeque};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let tag = (0..)
        .map(|i| format!("m{i}"))
        .find(|t| slot_of(t) < 8000)
        .unwrap();
    let slot = slot_of(&tag);
    let key = |name: &str| format!("{{{tag}}}:{name}");
    let value = |i: usize, n: usize| format!("{i}-{n}-{}", "v".repeat(60 + (i * 7 + n) % 90));

    let mut model: HashMap<String, Held> = HashMap::new();
    let mut s = src.conn();
    for i in 0..3000 {
        let k = key(&format!("k{i}"));
        match i % 3 {
            0 => {
                assert!(s.cmd(&["SET", &k, &value(i, 0)]).is_ok());
                model.insert(k, Held::Str(value(i, 0)));
            }
            1 => {
                let mut fields = BTreeMap::new();
                let mut cmd = vec!["HSET".to_string(), k.clone()];
                for f in 0..30 {
                    fields.insert(format!("f{f}"), value(i, f));
                    cmd.push(format!("f{f}"));
                    cmd.push(value(i, f));
                }
                let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
                assert_eq!(s.cmd(&args).int(), 30);
                model.insert(k, Held::Hash(fields));
            }
            _ => {
                let items: VecDeque<String> = (0..30).map(|n| value(i, n)).collect();
                let mut cmd = vec!["RPUSH".to_string(), k.clone()];
                cmd.extend(items.iter().cloned());
                let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
                assert_eq!(s.cmd(&args).int(), 30);
                model.insert(k, Held::List(items));
            }
        }
    }
    let (ts1, ts2) = (key("ts1"), key("ts2"));
    assert!(s.cmd(&["TS.CREATE", &ts1]).is_ok());
    assert!(s.cmd(&["TS.CREATE", &ts2]).is_ok());
    let rule = s.cmd(&["TS.CREATERULE", &ts1, &ts2, "AGGREGATION", "count", "10"]);
    assert!(rule.is_ok(), "{rule:?}");

    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let stop = Arc::clone(&stop);
        let ports = [src.port, dst.port];
        let names: Vec<String> = (0..3000)
            .map(|i| key(&format!("k{i}")))
            .chain((0..300).map(|i| key(&format!("new{i}"))))
            .collect();
        let ts1 = ts1.clone();
        std::thread::spawn(move || {
            let mut target = 0usize;
            let mut conn = Conn::connect(ports[target]);
            let mut seed = 0x2545_f491_4f6c_dd1du64;
            let mut next = move |n: usize| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed % n as u64) as usize
            };
            let (mut writes, mut samples) = (0u64, 0u64);
            while !stop.load(Ordering::Relaxed) {
                let k = names[next(names.len())].clone();
                let held = model.get(&k).cloned();
                let v = format!("w{writes}");
                let op = next(100);
                let cmd: Vec<String> = match (&held, op) {
                    (_, 0..=2) => vec![
                        "TS.ADD".into(),
                        ts1.clone(),
                        (samples + 1).to_string(),
                        "1".into(),
                    ],
                    (Some(_), 3..=6) => vec!["DEL".into(), k.clone()],
                    (Some(_), 7..=12) => {
                        let to = names[next(names.len())].clone();
                        vec!["RENAME".into(), k.clone(), to]
                    }
                    (Some(_), 13..=16) => vec!["EXPIRE".into(), k.clone(), "100000".into()],
                    (_, 17..=20) => {
                        let other = names[next(names.len())].clone();
                        vec!["MSET".into(), k.clone(), v.clone(), other, v.clone()]
                    }
                    (Some(Held::List(items)), 21..=24) if !items.is_empty() => {
                        let to = names[next(names.len())].clone();
                        match model.get(&to) {
                            None | Some(Held::List(_)) => {
                                vec!["LMOVE".into(), k.clone(), to, "LEFT".into(), "LEFT".into()]
                            }
                            Some(_) => vec!["LPUSH".into(), k.clone(), v.clone()],
                        }
                    }
                    (None, _) | (Some(Held::Str(_)), _) => vec!["SET".into(), k.clone(), v.clone()],
                    (Some(Held::Hash(_)), _) => {
                        vec![
                            "HSET".into(),
                            k.clone(),
                            format!("f{}", next(40)),
                            v.clone(),
                        ]
                    }
                    (Some(Held::List(items)), op) if op < 60 || items.is_empty() => {
                        vec!["LPUSH".into(), k.clone(), v.clone()]
                    }
                    (Some(Held::List(_)), _) => vec!["LPOP".into(), k.clone()],
                };
                let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
                let reply = loop {
                    match conn.cmd(&args) {
                        Resp::Error(e) if e.starts_with("MOVED") => {
                            target = 1;
                            conn = Conn::connect(ports[target]);
                        }
                        Resp::Error(e) => panic!("{cmd:?}: {e}"),
                        reply => break reply,
                    }
                };
                writes += 1;
                match cmd[0].as_str() {
                    "TS.ADD" => samples += 1,
                    "DEL" => {
                        model.remove(&k);
                    }
                    "RENAME" => {
                        let moved = model.remove(&k).unwrap();
                        model.insert(cmd[2].clone(), moved);
                    }
                    "SET" => {
                        model.insert(k, Held::Str(v));
                    }
                    "MSET" => {
                        model.insert(k, Held::Str(v.clone()));
                        model.insert(cmd[3].clone(), Held::Str(v));
                    }
                    "LMOVE" => {
                        let Some(Held::List(items)) = model.get_mut(&k) else {
                            unreachable!()
                        };
                        let moved = items.pop_front().unwrap();
                        assert_eq!(reply.text(), moved, "LMOVE {k}");
                        if items.is_empty() {
                            model.remove(&k);
                        }
                        match model
                            .entry(cmd[2].clone())
                            .or_insert_with(|| Held::List(VecDeque::new()))
                        {
                            Held::List(items) => items.push_front(moved),
                            _ => unreachable!(),
                        }
                    }
                    "HSET" => match model.get_mut(&k) {
                        Some(Held::Hash(fields)) => {
                            fields.insert(cmd[2].clone(), v);
                        }
                        _ => unreachable!(),
                    },
                    "LPUSH" => match model.get_mut(&k) {
                        Some(Held::List(items)) => items.push_front(v),
                        _ => unreachable!(),
                    },
                    "LPOP" => {
                        let Some(Held::List(items)) = model.get_mut(&k) else {
                            unreachable!()
                        };
                        let expected = items.pop_front().unwrap();
                        assert_eq!(reply.text(), expected, "LPOP {k}");
                        if items.is_empty() {
                            model.remove(&k);
                        }
                    }
                    _ => {}
                }
            }
            (model, writes, samples, target)
        })
    };
    std::thread::sleep(Duration::from_millis(300));

    let task_id = dst
        .conn()
        .cmd(&[
            "CLUSTER",
            "MIGRATION",
            "IMPORT",
            &slot.to_string(),
            &slot.to_string(),
        ])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until("the import to complete", Duration::from_secs(60), || {
        let status = dst
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
        let state = task_field(&status.array()[0], "state").text();
        assert!(state == "in_progress" || state == "completed", "{status:?}");
        state == "completed"
    });
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);
    let (model, writes, samples, target) = writer.join().unwrap();
    assert!(writes > 0);
    assert_eq!(target, 1, "the writer was sent to the destination");

    let mut d = dst.conn();
    for (k, held) in &model {
        let on_dst = match held {
            Held::Str(_) => Held::Str(d.cmd(&["GET", k]).text()),
            Held::Hash(_) => {
                let reply = d.cmd(&["HGETALL", k]);
                let fields = match &reply {
                    Resp::Map(pairs) => pairs.iter().map(|(f, v)| (f.text(), v.text())).collect(),
                    Resp::Array(flat) => flat
                        .chunks(2)
                        .map(|pair| (pair[0].text(), pair[1].text()))
                        .collect(),
                    other => panic!("HGETALL {k}: {other:?}"),
                };
                Held::Hash(fields)
            }
            Held::List(_) => Held::List(
                d.cmd(&["LRANGE", k, "0", "-1"])
                    .array()
                    .iter()
                    .map(Resp::text)
                    .collect(),
            ),
        };
        assert_eq!(&on_dst, held, "{k}");
    }
    // The two series, and nothing else, besides the keys the writer knows.
    let count = d
        .cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot.to_string()])
        .int();
    assert_eq!(count as usize, model.len() + 2);
    let info = d.cmd(&["TS.INFO", &ts1]);
    let items = info.array();
    let at = items
        .iter()
        .position(|i| matches!(i, Resp::Simple(_)) && i.text() == "rules")
        .unwrap();
    assert!(
        items[at + 1]
            .array()
            .iter()
            .any(|r| r.array()[0].text() == ts2),
        "the rule moved with the series: {info:?}"
    );
    let range = d.cmd(&["TS.RANGE", &ts1, "-", "+"]);
    assert_eq!(range.array().len() as u64, samples);
    // Samples at 1..=samples, counted per 10 ms: every bucket before the
    // last sample's is closed, the first one starting at 1.
    let expected: Vec<(u64, f64)> = (0..samples / 10)
        .map(|b| (b * 10, if b == 0 { 9.0 } else { 10.0 }))
        .collect();
    let compacted: Vec<(u64, f64)> = d
        .cmd(&["TS.RANGE", &ts2, "-", "+"])
        .array()
        .iter()
        .map(|sample| {
            let sample = sample.array();
            (
                sample[0].text().parse().unwrap(),
                sample[1].text().parse().unwrap(),
            )
        })
        .collect();
    assert_eq!(compacted, expected, "{samples} sample(s)");
    let rounds = capture_rounds(&src.log());
    assert!(rounds > 1, "{rounds} round(s)");
}

/// The rounds the source's last capture took, from its log.
fn capture_rounds(log: &str) -> u64 {
    let at = log
        .rfind("captured in ")
        .unwrap_or_else(|| panic!("no capture in the log:\n{log}"));
    log[at + "captured in ".len()..]
        .split(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap()
}

/// A slot of large lists moves while four clients keep moving elements
/// between them with `LMOVE`, 1,000 a second each, each on lists of its
/// own: nearly every write names a list taken already and one not taken
/// yet, so the capture sets lists to be taken again faster than its rounds
/// take them. The capture ends while the clients keep writing, and the
/// destination ends with every list as the clients' writes left it.
#[test]
fn atomic_slot_migration_ends_under_multi_key_writes_on_large_values() {
    use std::collections::{HashMap, VecDeque};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    const CLIENTS: usize = 4;
    const LISTS: usize = 40;
    const RATE: u64 = 1000;
    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let tag = (0..)
        .map(|i| format!("g{i}"))
        .find(|t| slot_of(t) < 8000)
        .unwrap();
    let slot = slot_of(&tag);
    let list = |c: usize, i: usize| format!("{{{tag}}}:c{c}:l{i}");
    let mut s = src.conn();
    let mut models: Vec<HashMap<String, VecDeque<String>>> = Vec::new();
    for c in 0..CLIENTS {
        let mut model = HashMap::new();
        for i in 0..LISTS {
            let items: VecDeque<String> = (0..1000)
                .map(|n| format!("c{c}-l{i}-{n}-{}", "e".repeat(40)))
                .collect();
            let mut cmd = vec!["RPUSH".to_string(), list(c, i)];
            cmd.extend(items.iter().cloned());
            let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
            assert_eq!(s.cmd(&args).int(), 1000);
            model.insert(list(c, i), items);
        }
        models.push(model);
    }

    let stop = Arc::new(AtomicBool::new(false));
    let ports = [src.port, dst.port];
    let writers: Vec<_> = models
        .into_iter()
        .enumerate()
        .map(|(c, mut model)| {
            let stop = Arc::clone(&stop);
            let names: Vec<String> = (0..LISTS).map(|i| list(c, i)).collect();
            std::thread::spawn(move || {
                let mut conn = Conn::connect(ports[0]);
                let mut seed = 0x9e37_79b9_7f4a_7c15u64 + c as u64;
                let mut next = move |n: usize| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    (seed % n as u64) as usize
                };
                let mut writes = 0u64;
                let began = std::time::Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    // At most `RATE` moves a second each: more than the
                    // destination of a debug build applies leaves the
                    // stream behind for the whole test.
                    if writes > began.elapsed().as_millis() as u64 * RATE / 1000 {
                        std::thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                    let from = names[next(LISTS)].clone();
                    let to = names[next(LISTS)].clone();
                    if model.get(&from).is_none_or(VecDeque::is_empty) {
                        continue;
                    }
                    let args = ["LMOVE", from.as_str(), to.as_str(), "LEFT", "RIGHT"];
                    let reply = loop {
                        match conn.cmd(&args) {
                            Resp::Error(e) if e.starts_with("MOVED") => {
                                conn = Conn::connect(ports[1]);
                            }
                            Resp::Error(e) => panic!("{args:?}: {e}"),
                            reply => break reply,
                        }
                    };
                    let moved = model.get_mut(&from).unwrap().pop_front().unwrap();
                    assert_eq!(reply.text(), moved, "LMOVE {from}");
                    model.entry(to).or_default().push_back(moved);
                    writes += 1;
                }
                (model, writes)
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(300));

    let began = std::time::Instant::now();
    let task_id = dst
        .conn()
        .cmd(&[
            "CLUSTER",
            "MIGRATION",
            "IMPORT",
            &slot.to_string(),
            &slot.to_string(),
        ])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until("the import to complete", Duration::from_secs(90), || {
        let status = dst
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
        let state = task_field(&status.array()[0], "state").text();
        assert!(state == "in_progress" || state == "completed", "{status:?}");
        state == "completed"
    });
    let took = began.elapsed();
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);
    let mut d = dst.conn();
    let mut total = 0;
    for writer in writers {
        let (model, writes) = writer.join().unwrap();
        assert!(writes > 0);
        total += writes;
        for (k, items) in &model {
            let on_dst: VecDeque<String> = d
                .cmd(&["LRANGE", k, "0", "-1"])
                .array()
                .iter()
                .map(Resp::text)
                .collect();
            assert_eq!(&on_dst, items, "{k}");
        }
    }
    let log = src.log();
    let rounds = capture_rounds(&log);
    assert!(rounds >= 1, "{rounds} round(s)");
    eprintln!(
        "{total} LMOVE(s); import {took:?}; {}",
        log.lines()
            .rfind(|l| l.contains("captured in "))
            .unwrap_or_default()
    );
}

/// A slot range moves while clients keep `INCR`ing a key in it, and the
/// destination's answer to `TAKEOVER` does not reach the source within its
/// `cluster-slot-migration-write-pause-timeout` (300 ms here): `failpoint`,
/// set on the destination, says why. Every acknowledged `INCR` has to be on
/// the destination at the end (#278). The source used to take writes again
/// when its pause ran out by itself; when the destination took the slots
/// after all, the source deleted its keys, and the writes it had
/// acknowledged since were lost.
fn a_handoff_whose_takeover_goes_unanswered(failpoint: (&str, &str)) {
    let (nodes, _) = form_cluster_with_env(2, &[failpoint]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "300",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let key = key_in(0..=1000, "held");
    let logs = || {
        format!(
            "==== source {}\n{}\n==== destination {}\n{}",
            src.port,
            src.log(),
            dst.port,
            dst.log()
        )
    };

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|_| counting_writer(&stop, &key, [src.port, dst.port]))
        .collect();
    std::thread::sleep(Duration::from_millis(300));

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    wait_until("the import to complete", Duration::from_secs(60), || {
        let status = dst
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
        status
            .array()
            .first()
            .is_some_and(|task| task_field(task, "state").text() == "completed")
    });
    wait_until(
        "the source to redirect the moved slots",
        Duration::from_secs(30),
        || {
            src.conn()
                .cmd(&["GET", &key])
                .err()
                .is_some_and(|e| e.starts_with("MOVED"))
        },
    );
    std::thread::sleep(Duration::from_millis(500));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let acked: i64 = writers.into_iter().map(|w| w.join().unwrap()).sum();
    assert!(acked > 0, "the writers never got a write through");

    // Not equal, necessarily: an INCR held for longer than the client waits
    // is applied, but was never acknowledged.
    let value = match dst.conn().cmd(&["GET", &key]) {
        Resp::Bulk(v) => String::from_utf8(v).unwrap().parse::<i64>().unwrap(),
        Resp::Nil => 0,
        other => panic!("GET on the destination: {other:?}\n{}", logs()),
    };
    assert!(
        value >= acked,
        "{} acknowledged INCRs lost: the counter is {value}, {acked} were acknowledged\n{}",
        acked - value,
        logs()
    );
    assert!(
        dst.log().contains("(test) "),
        "the failpoint {} was never reached\n{}",
        failpoint.0,
        logs()
    );
}

/// Commands on one connection, in the background: the reply to the last.
fn commands_in_background(port: u16, commands: &[&[&str]]) -> std::thread::JoinHandle<Resp> {
    let commands: Vec<Vec<String>> = commands
        .iter()
        .map(|args| args.iter().map(|a| a.to_string()).collect())
        .collect();
    std::thread::spawn(move || {
        let mut conn = Conn::connect(port);
        let mut last = None;
        for args in &commands {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            last = Some(conn.cmd(&refs));
        }
        last.unwrap()
    })
}

/// The file of the `hit`th command held at the failpoint `routed` on
/// `node`, once it is there (see `KIVIDB_TEST_STALL_KEYS`). Removing it lets
/// the command go on.
fn routed_and_held(node: &Node, hit: u32) -> PathBuf {
    let failpoint = node.dir.join(format!("failpoint.routed.{hit}"));
    wait_until(
        "the command to be routed and held",
        Duration::from_secs(10),
        || failpoint.exists(),
    );
    failpoint
}

fn wait_import_completed(dst: &Node, task_id: &str) {
    wait_task_completed(dst, task_id, "the import to complete");
}

/// Until `node` has the migration task `task_id` as completed. The
/// destination of an import is done when it has taken the slots over; the
/// source goes on a moment longer (it deletes its copy), and until it has
/// finished its side no import of those slots is accepted there.
fn wait_task_completed(dst: &Node, task_id: &str, what: &str) {
    let status = || {
        dst.conn()
            .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", task_id])
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let now = status();
        if now
            .array()
            .first()
            .is_some_and(|task| task_field(task, "state").text() == "completed")
        {
            return;
        }
        if Instant::now() >= deadline {
            // Stuck or only slow? Say where the task stood and what the
            // destination logged.
            panic!(
                "timed out after 60s waiting for: {what}\nstatus: {now:?}\n{}",
                dst.log()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `CLUSTER FAILOVER` on the source's replica while a `CLUSTER MIGRATION
/// IMPORT` from that source runs loses no acknowledged write (#516). The
/// source waits before its handoff (`KIVIDB_TEST_HANDOFF_DELAY_MS`), with
/// its stream running, and its replica takes over meanwhile. The old master,
/// a replica by then, used to hand the slots over all the same, from its own
/// dataset, and the destination took them at a newer epoch. The new
/// master's writes to them were lost: those since its promotion, which the
/// stream never carried, and those it took until it heard of the
/// destination's claim, deleted with the slots. Now the source gives the
/// attempt up, and the destination imports the slots from the new master.
#[test]
fn a_failover_of_the_source_during_an_atomic_import_loses_no_acknowledged_write() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let (nodes, _) = form_cluster_with_env(3, &[("KIVIDB_TEST_HANDOFF_DELAY_MS", "10000")]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let replica = add_replica(&nodes, src);
    let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
    wait_cluster_ok(&all, 4);
    wait_until(
        "the replica to follow the source",
        Duration::from_secs(30),
        || replica.repl_info("master_link_status").as_deref() == Some("up"),
    );
    let logs = || {
        let logs: Vec<String> = all
            .iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect();
        logs.join("\n")
    };
    let lists: Vec<String> = (0..20)
        .map(|i| key_in(0..=1000, &format!("fo{i}")))
        .collect();
    let ports: Vec<u16> = all.iter().map(|n| n.port).collect();

    // Writers that follow -MOVED, try another node on anything else, and
    // keep every element they were told was pushed.
    let stop = Arc::new(AtomicBool::new(false));
    let writers: Vec<_> = (0..4)
        .map(|w| {
            let (stop, lists, ports) = (Arc::clone(&stop), lists.clone(), ports.clone());
            std::thread::spawn(move || {
                let patient = |port: u16| {
                    Conn::try_connect(port).and_then(|c| {
                        c.stream
                            .set_read_timeout(Some(Duration::from_secs(30)))
                            .ok()
                            .map(|_| c)
                    })
                };
                let mut acked: Vec<(usize, String)> = Vec::new();
                let (mut n, mut at) = (0usize, 0usize);
                let mut conn = patient(ports[at]);
                while !stop.load(Ordering::Relaxed) {
                    n += 1;
                    let list = n % lists.len();
                    let element = format!("{w}:{n}");
                    let reply = conn
                        .as_mut()
                        .map(|c| c.try_cmd(&["RPUSH", &lists[list], &element]));
                    match reply {
                        Some(Ok(Resp::Int(_))) => acked.push((list, element)),
                        Some(Ok(Resp::Error(e))) if e.starts_with("MOVED") => {
                            let port = e.rsplit(':').next().and_then(|p| p.parse().ok());
                            conn = port.and_then(patient);
                        }
                        _ => {
                            at = (at + 1) % ports.len();
                            std::thread::sleep(Duration::from_millis(5));
                            conn = patient(ports[at]);
                        }
                    }
                }
                acked
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(500));

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the source to wait before its handoff",
        Duration::from_secs(30),
        || src.log().contains("(test) the handoff of slots"),
    );
    let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(reply.is_ok(), "CLUSTER FAILOVER: {reply:?}");
    wait_until("the replica to take over", Duration::from_secs(15), || {
        replica.is_master()
    });

    wait_until("the import to complete", Duration::from_secs(90), || {
        let status = dst
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
        let task = &status.array()[0];
        let state = task_field(task, "state").text();
        assert!(
            state == "in_progress" || state == "completed",
            "{task:?}\n{}",
            logs()
        );
        state == "completed"
    });
    let dst_id = dst.id();
    wait_until(
        "every node to agree on the new owner",
        Duration::from_secs(30),
        || {
            all.iter().all(|n| {
                n.conn()
                    .cmd(&["CLUSTER", "NODES"])
                    .text()
                    .lines()
                    .any(|l| l.starts_with(&dst_id) && l.contains(" 0-1000"))
            })
        },
    );
    // The source gave its handover up for the failover, by itself: the
    // destination's refusal is not all that stood in its way.
    wait_until(
        "the source to give its handover up",
        Duration::from_secs(30),
        || src.log().contains("a failover of this node began"),
    );
    // Long enough for a node that held the slots' keys to have dropped them.
    std::thread::sleep(Duration::from_secs(3));
    stop.store(true, Ordering::Relaxed);
    let acked: Vec<(usize, String)> = writers
        .into_iter()
        .flat_map(|w| w.join().unwrap())
        .collect();
    assert!(acked.len() > 100, "{} pushes acknowledged", acked.len());

    let mut d = dst.conn();
    let got: Vec<Vec<String>> = lists
        .iter()
        .map(|list| {
            let got = d.cmd(&["LRANGE", list, "0", "-1"]);
            got.array().iter().map(Resp::text).collect()
        })
        .collect();
    // Every element is pushed once, by one attempt: one there twice was
    // applied twice, as by the stream of an earlier attempt's source.
    let twice: Vec<&String> = got
        .iter()
        .flat_map(|elements| {
            let mut seen = std::collections::HashSet::new();
            elements.iter().filter(move |e| !seen.insert(*e))
        })
        .collect();
    assert!(
        twice.is_empty(),
        "{} pushes applied twice, e.g. {:?}\n{}",
        twice.len(),
        &twice[..twice.len().min(5)],
        logs()
    );
    let have: Vec<std::collections::HashSet<String>> = got
        .iter()
        .map(|elements| elements.iter().cloned().collect())
        .collect();
    let lost: Vec<&(usize, String)> = acked
        .iter()
        .filter(|(list, element)| !have[*list].contains(element))
        .collect();
    assert!(
        lost.is_empty(),
        "{} of {} acknowledged pushes lost, e.g. {:?}\n{}",
        lost.len(),
        acked.len(),
        &lost[..lost.len().min(5)],
        logs()
    );
}

/// The keys of `prefix:N` that hash into `range`, `n` of them, set on
/// `node` to `value`; and a check that they all have it on another.
struct Written {
    keys: Vec<String>,
    value: &'static str,
}

impl Written {
    fn on(node: &Node, range: std::ops::RangeInclusive<u16>, prefix: &str, n: usize) -> Self {
        let keys: Vec<String> = (0..)
            .map(|i| format!("{prefix}:{i}"))
            .filter(|k| range.contains(&slot_of(k)))
            .take(n)
            .collect();
        let value = "v";
        let sets: Vec<Vec<&str>> = keys
            .iter()
            .map(|k| vec!["SET", k.as_str(), value])
            .collect();
        let replies = node.conn().pipeline(&sets);
        assert!(replies.iter().all(Resp::is_ok), "{replies:?}");
        Written { keys, value }
    }

    /// The keys not as written on `node`, once it serves them: one that has
    /// just started answers `CLUSTERDOWN` until it knows its slots are its
    /// own.
    fn missing_on(&self, node: &Node) -> Vec<String> {
        if let Some(first) = self.keys.first() {
            cmd_when_serving(&mut node.conn(), &["GET", first]);
        }
        let gets: Vec<Vec<&str>> = self.keys.iter().map(|k| vec!["GET", k.as_str()]).collect();
        self.keys
            .iter()
            .zip(node.conn().pipeline(&gets))
            .filter(|(_, got)| !matches!(got, Resp::Bulk(v) if v == self.value.as_bytes()))
            .map(|(k, _)| k.clone())
            .collect()
    }
}

/// The node that owns `slot` in `node`'s `CLUSTER NODES`.
fn owner_in_view_of(node: &Node, slot: u16) -> Option<String> {
    // `None` is "no owner" only from a `CLUSTER NODES` that answered: an
    // error reply is asked again for a while, then fails the test with it.
    let mut tries = 0;
    let nodes = loop {
        let reply = node.conn().cmd(&["CLUSTER", "NODES"]);
        match reply.err() {
            None => break reply.text(),
            Some(e) if tries < 50 => {
                tries += 1;
                eprintln!("CLUSTER NODES on {} answered {e}; asked again", node.port);
                std::thread::sleep(Duration::from_millis(100));
            }
            Some(e) => panic!("CLUSTER NODES on {} answered {e}", node.port),
        }
    };
    nodes.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(' ').collect();
        let owns = fields.iter().skip(8).any(|range| {
            let (a, b) = range.split_once('-').unwrap_or((range, range));
            matches!((a.parse::<u16>(), b.parse::<u16>()), (Ok(a), Ok(b)) if a <= slot && slot <= b)
        });
        owns.then(|| fields[0].to_string())
    })
}

/// A replica whose master handed slots over to another master, and that has
/// not heard of it, is refused votes when it stands for election (#524).
/// Five masters, so the three that are neither the source nor the
/// destination make a quorum without either. The replica takes in none of
/// the destination's claims (`KIVIDB_TEST_IGNORE_CLAIMS`); the source is
/// killed once the handover is done. The replica's request says which slots
/// it would take over, the moved ones among them, at its master's old epoch,
/// and every master knows a newer owner of those. It used to be elected,
/// and claimed them at the election's epoch, newer than the destination's:
/// the destination's acknowledged writes to them were lost. The masters
/// that refuse it name the new owner (`UPDATE`, #742), and it is elected to
/// the slots its master still had, before it hears the destination's own
/// claim or after.
#[test]
fn a_replica_that_has_not_heard_its_master_gave_slots_away_is_refused_votes() {
    let (mut nodes, ranges) = form_cluster(5);
    let replica = add_replica_with_env(
        &nodes,
        &nodes[0],
        &[("KIVIDB_TEST_IGNORE_CLAIMS", "ignore-claims")],
    );
    let all = |nodes: &[Node]| -> Vec<String> {
        nodes
            .iter()
            .chain(std::iter::once(&replica))
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect()
    };
    {
        let both: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&both, 6);
    }
    let replica_id = replica.id();
    let dst_id = nodes[1].id();
    std::fs::write(replica.dir.join("ignore-claims"), &dst_id).unwrap();
    assert!(
        replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    let kept = Written::on(&nodes[0], 101..=ranges[0].1, "kept", 300);
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "every master to hear of the new owner",
        Duration::from_secs(20),
        || {
            nodes[1..]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    let src_id = nodes[0].id();
    assert_eq!(owner_in_view_of(&replica, 50), Some(src_id.clone()));
    // Acknowledged by the new owner.
    let moved = Written::on(&nodes[1], 0..=100, "moved", 300);

    nodes[0].kill();
    let refused = format!("Not voting for {replica_id} to take over from {src_id}: it claims slot");
    wait_until(
        "the masters to refuse the replica their votes",
        Duration::from_secs(60),
        || {
            nodes[1..]
                .iter()
                .filter(|n| n.log().contains(&refused))
                .count()
                >= 3
        },
    );
    // Refused, it is told the new owner (`UPDATE`, #742) and may be elected
    // at once, to the slots its master still had: never to the moved ones.
    if replica.is_master() {
        assert_eq!(
            owner_in_view_of(&replica, 50).as_deref(),
            Some(dst_id.as_str()),
            "elected with a claim of the moved slots\n{}",
            all(&nodes).join("\n")
        );
    }
    assert!(
        nodes[1..]
            .iter()
            .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str())),
        "{}",
        all(&nodes).join("\n")
    );

    // It hears of the new owner, and is elected to the rest.
    std::fs::remove_file(replica.dir.join("ignore-claims")).unwrap();
    wait_until("the replica to be elected", Duration::from_secs(60), || {
        replica.is_master()
    });
    wait_until(
        "the cluster to be up again",
        Duration::from_secs(30),
        || {
            nodes[1..]
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_state") == "ok")
        },
    );
    for n in nodes[1..].iter().chain(std::iter::once(&replica)) {
        assert_eq!(owner_in_view_of(n, 50).as_deref(), Some(dst_id.as_str()));
        assert_eq!(
            owner_in_view_of(n, 101).as_deref(),
            Some(replica_id.as_str())
        );
    }
    let lost = moved.missing_on(&nodes[1]);
    assert!(lost.is_empty(), "{} acknowledged writes lost", lost.len());
    let lost = kept.missing_on(&replica);
    assert!(
        lost.is_empty(),
        "{} keys lost on the new master",
        lost.len()
    );
}

/// A replica that asks for votes as an earlier version does, without its
/// claims (`KIVIDB_TEST_AUTH_REQUEST_WITHOUT_CLAIMS`), is elected as before
/// (#524): this version's voters decide such a request as they did.
#[test]
fn a_replica_that_sends_no_claims_is_elected_as_before() {
    let (mut nodes, ranges) = form_cluster(3);
    let replica = add_replica_with_env(
        &nodes,
        &nodes[0],
        &[("KIVIDB_TEST_AUTH_REQUEST_WITHOUT_CLAIMS", "1")],
    );
    {
        let both: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&both, 4);
    }
    let kept = Written::on(&nodes[0], ranges[0].0..=ranges[0].1, "kept", 200);
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    nodes[0].kill();
    wait_until(
        "the replica to be promoted",
        Duration::from_secs(60),
        || replica.is_master(),
    );
    let replica_id = replica.id();
    for n in [&nodes[1], &nodes[2], &replica] {
        wait_until("the new owner to be known", Duration::from_secs(20), || {
            owner_in_view_of(n, ranges[0].0).as_deref() == Some(replica_id.as_str())
        });
    }
    assert!(kept.missing_on(&replica).is_empty());
}

/// A replica refused votes because the masters know a newer owner of slots
/// it claims, and that cannot hear that owner itself, is told it by the
/// masters that refuse it (`UPDATE`), and is elected to what its master
/// still had (#742). The setup of the test above, but the replica never
/// takes in the destination's own claims (`KIVIDB_TEST_IGNORE_CLAIMS` stays):
/// what the voters tell it is all it learns.
#[test]
fn a_refused_replica_learns_the_newer_owner_from_the_voters_and_is_elected() {
    let (mut nodes, ranges) = form_cluster(5);
    let replica = add_replica_with_env(
        &nodes,
        &nodes[0],
        &[("KIVIDB_TEST_IGNORE_CLAIMS", "ignore-claims")],
    );
    {
        let both: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&both, 6);
    }
    let replica_id = replica.id();
    let dst_id = nodes[1].id();
    std::fs::write(replica.dir.join("ignore-claims"), &dst_id).unwrap();
    assert!(
        replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    let kept = Written::on(&nodes[0], 101..=ranges[0].1, "kept", 300);
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "every master to hear of the new owner",
        Duration::from_secs(20),
        || {
            nodes[1..]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    let src_id = nodes[0].id();
    assert_eq!(owner_in_view_of(&replica, 50), Some(src_id.clone()));
    let moved = Written::on(&nodes[1], 0..=100, "moved", 300);

    let killed = Instant::now();
    nodes[0].kill();
    wait_until(
        "the replica to be elected without hearing the new owner",
        Duration::from_secs(40),
        || replica.is_master(),
    );
    eprintln!("elected {:?} after the kill", killed.elapsed());
    assert!(
        replica
            .log()
            .contains("answered this node's vote request with the newer owner"),
        "{}",
        replica.log()
    );
    wait_until(
        "the cluster to be up again",
        Duration::from_secs(30),
        || {
            nodes[1..]
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_state") == "ok")
        },
    );
    for n in nodes[1..].iter().chain(std::iter::once(&replica)) {
        assert_eq!(owner_in_view_of(n, 50).as_deref(), Some(dst_id.as_str()));
        assert_eq!(
            owner_in_view_of(n, 101).as_deref(),
            Some(replica_id.as_str())
        );
    }
    assert!(
        moved.missing_on(&nodes[1]).is_empty(),
        "acknowledged writes lost"
    );
    assert!(
        kept.missing_on(&replica).is_empty(),
        "keys lost on the new master"
    );
}

/// A manual failover (`CLUSTER FAILOVER`, `FORCE`) of a replica that has not
/// heard its master handed slots over takes only the slots its master still
/// has (#742). Its request carries its claims to the masters that read them,
/// they refuse it with the newer owner, and it asks again with them put
/// right. The moved slots stay with their owner, with every write it
/// acknowledged to them.
fn a_manual_failover_unaware_of_a_handover_takes_only_its_masters_slots(mode: Option<&str>) {
    let (nodes, ranges) = form_cluster(3);
    let replica = add_replica_with_env(
        &nodes,
        &nodes[0],
        &[("KIVIDB_TEST_IGNORE_CLAIMS", "ignore-claims")],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let replica_id = replica.id();
    let dst_id = nodes[1].id();
    std::fs::write(replica.dir.join("ignore-claims"), &dst_id).unwrap();
    let kept = Written::on(&nodes[0], 101..=ranges[0].1, "kept", 200);
    wait_until("the replica to have them", Duration::from_secs(60), || {
        nodes[0].conn().cmd(&["WAIT", "1", "1000"]).int() == 1
    });
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "every master to hear of the new owner",
        Duration::from_secs(20),
        || {
            nodes
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    assert_eq!(owner_in_view_of(&replica, 50), Some(nodes[0].id()));
    let moved = Written::on(&nodes[1], 0..=100, "moved", 200);
    // Past the master's grace after a handover, in which it refuses one.
    std::thread::sleep(Duration::from_secs(4));

    let mut args = vec!["CLUSTER", "FAILOVER"];
    args.extend(mode);
    // The master refuses one for three seconds after it has noted the end of
    // the handover, which it does once that is on disk: asked again until it
    // is taken. Each is given up after five seconds.
    let deadline = Instant::now() + Duration::from_secs(90);
    while !replica.is_master() {
        assert!(
            Instant::now() < deadline,
            "the replica did not take over\n{}\n{}",
            nodes[0].log(),
            replica.log()
        );
        let reply = replica.conn().cmd(&args);
        assert!(reply.is_ok(), "{reply:?}");
        wait_until_or(Duration::from_secs(7), || replica.is_master());
    }
    let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
    wait_until(
        "every node to agree on the owners",
        Duration::from_secs(30),
        || {
            all.iter().all(|n| {
                owner_in_view_of(n, 101).as_deref() == Some(replica_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
    for n in &all {
        assert_eq!(
            owner_in_view_of(n, 50).as_deref(),
            Some(dst_id.as_str()),
            "node {} gives the moved slot to another",
            n.port
        );
    }
    assert!(
        moved.missing_on(&nodes[1]).is_empty(),
        "acknowledged writes lost"
    );
    assert!(
        kept.missing_on(&replica).is_empty(),
        "keys lost on the new master"
    );
}

#[test]
fn a_manual_failover_unaware_of_a_handover_takes_only_its_masters_slots_default() {
    a_manual_failover_unaware_of_a_handover_takes_only_its_masters_slots(None);
}

#[test]
fn a_manual_failover_unaware_of_a_handover_takes_only_its_masters_slots_force() {
    a_manual_failover_unaware_of_a_handover_takes_only_its_masters_slots(Some("FORCE"));
}

/// Attach `replica`, a node started and in no cluster yet, as a replica of
/// `master`, as [`add_replica`] does.
fn attach_replica(cluster: &[Node], master: &Node, replica: Node) -> Node {
    let r = cluster[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &replica.port.to_string()]);
    assert!(r.is_ok(), "MEET: {r:?}");
    let master_id = master.id();
    wait_until(
        "replica to learn of its master",
        Duration::from_secs(15),
        || {
            replica
                .conn()
                .cmd(&["CLUSTER", "NODES"])
                .text()
                .lines()
                .any(|l| l.starts_with(&master_id))
        },
    );
    let r = replica.conn().cmd(&["CLUSTER", "REPLICATE", &master_id]);
    assert!(r.is_ok(), "REPLICATE: {r:?}");
    wait_until("replica to sync", Duration::from_secs(20), || {
        replica.repl_info("master_link_status").as_deref() == Some("up")
    });
    replica
}

/// A replica's `CLUSTER FAILOVER TAKEOVER` picks its epoch alone. Its
/// master, cut off, had taken that same epoch unannounced (`BUMPEPOCH`
/// here; the end of an import does the same) and died. When the master
/// comes back, the two collide (#743). The replica keeps the slots, and the
/// writes it took, on every node, whichever id is lower: the master gives
/// the slots up at the tie, and it is the replica that moves.
fn a_takeover_at_an_epoch_its_master_took_unannounced_keeps_its_slots(master_id_lower: bool) {
    let (mut nodes, ranges) = form_cluster_with_env(3, &[BUS_CONTROL, STREAM_STALL]);
    let master_id = nodes[0].id();
    let replica = loop {
        let n = Node::start(&[]);
        if (n.id() > master_id) == master_id_lower {
            break n;
        }
    };
    let replica = attach_replica(&nodes, &nodes[0], replica);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let replica_id = replica.id();
    // Another master holds the highest epoch, known to all, so that the
    // master's bump below is to one above it that nobody hears of.
    wait_until(
        "another master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[1].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[1].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
                && nodes[0].cluster_info("cluster_my_epoch") != highest
        },
    );
    set_bus(&nodes[0], "mute");
    std::thread::sleep(Duration::from_millis(300));
    // Its replica hears nothing of what follows (the stream to it is held
    // back): the epoch is taken unannounced, to its replica too.
    std::fs::write(nodes[0].dir.join(STREAM_STALL.1), "").unwrap();
    let bumped = nodes[0].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    let epoch = bumped
        .strip_prefix("BUMPED ")
        .unwrap_or_else(|| panic!("{bumped}"))
        .to_string();
    nodes[0].kill();
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(
        replica.cluster_info("cluster_my_epoch"),
        epoch,
        "the takeover is at the epoch the master took unannounced"
    );
    let live: Vec<&Node> = nodes[1..].iter().chain(std::iter::once(&replica)).collect();
    wait_until(
        "the others to follow the takeover",
        Duration::from_secs(20),
        || {
            live.iter().all(|n| {
                owner_in_view_of(n, ranges[0].0).as_deref() == Some(replica_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
    let written = Written::on(&replica, ranges[0].0..=ranges[0].1, "taken", 200);

    set_bus(&nodes[0], "run");
    let _ = std::fs::remove_file(nodes[0].dir.join(STREAM_STALL.1));
    nodes[0].spawn();
    let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
    let settled = || {
        all.iter().all(|n| {
            owner_in_view_of(n, ranges[0].0).as_deref() == Some(replica_id.as_str())
                && n.cluster_info("cluster_state") == "ok"
        }) && !nodes[0].is_master()
            && nodes[0].my_row()[3] == replica_id
    };
    let restarted = Instant::now();
    wait_until(
        "the old master to follow the replica",
        Duration::from_secs(30),
        settled,
    );
    eprintln!("settled {:?} after the restart", restarted.elapsed());
    // And it stays so.
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        settled(),
        "{}",
        all.iter()
            .map(|n| n.conn().cmd(&["CLUSTER", "NODES"]).text())
            .collect::<Vec<_>>()
            .join("\n")
    );
    // Every node holds every master at one epoch.
    let epochs = |n: &Node| -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = n
            .conn()
            .cmd(&["CLUSTER", "NODES"])
            .text()
            .lines()
            .map(|l| l.split(' ').map(String::from).collect::<Vec<_>>())
            .filter(|f| f[2].contains("master"))
            .map(|f| (f[0].clone(), f[6].clone()))
            .collect();
        rows.sort();
        rows
    };
    let first = epochs(all[0]);
    for n in &all[1..] {
        assert_eq!(epochs(n), first);
    }
    let lost = written.missing_on(&replica);
    assert!(lost.is_empty(), "{} acknowledged writes lost", lost.len());
}

#[test]
fn a_takeover_at_an_epoch_its_master_took_unannounced_keeps_its_slots_master_id_lower() {
    a_takeover_at_an_epoch_its_master_took_unannounced_keeps_its_slots(true);
}

#[test]
fn a_takeover_at_an_epoch_its_master_took_unannounced_keeps_its_slots_master_id_higher() {
    a_takeover_at_an_epoch_its_master_took_unannounced_keeps_its_slots(false);
}

/// The PING `of` would send as the master of `range` at `epoch`, given to
/// `to`'s bus on a connection of its own; returns once `to` has taken it in
/// and answered.
fn ping_as_master(to: &Node, of: &Node, of_id: &str, range: (u16, u16), epoch: &str) {
    let bulk = |s: &str| format!("${}\r\n{s}\r\n", s.len());
    let endpoint = format!("127.0.0.1:{}:{}:{epoch}", of.port, of.port + 10_000);
    let frame = [
        "*7\r\n".to_string(),
        bulk("PING"),
        bulk(of_id),
        bulk(&endpoint),
        bulk("master"),
        bulk(""),
        "*0\r\n*1\r\n*3\r\n".to_string(),
        bulk(&range.0.to_string()),
        bulk(&range.1.to_string()),
        bulk(epoch),
    ]
    .concat();
    let mut bus = TcpStream::connect(("127.0.0.1", to.port + 10_000)).unwrap();
    bus.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    bus.write_all(frame.as_bytes()).unwrap();
    assert!(bus.read(&mut [0u8; 64]).unwrap() > 0, "no answer");
}

/// The takeover of the test above, and one heartbeat its old master made
/// while it was still a master that comes to every node after the ones that
/// say it follows the replica: its PING and its answers to theirs are on
/// two connections. It takes nothing back. The old master's bus is muted
/// until it follows the replica, so that no other word of it as a master is
/// heard and the replica is still at the epoch the two share.
fn a_late_heartbeat_of_the_old_master_leaves_the_slots(master_id_lower: bool) {
    let (mut nodes, ranges) = form_cluster_with_env(3, &[BUS_CONTROL, STREAM_STALL]);
    let master_id = nodes[0].id();
    let replica = loop {
        let n = Node::start(&[]);
        if (n.id() > master_id) == master_id_lower {
            break n;
        }
    };
    let replica = attach_replica(&nodes, &nodes[0], replica);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let replica_id = replica.id();
    wait_until(
        "another master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[1].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[1].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
                && nodes[0].cluster_info("cluster_my_epoch") != highest
        },
    );
    set_bus(&nodes[0], "mute");
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(nodes[0].dir.join(STREAM_STALL.1), "").unwrap();
    let bumped = nodes[0].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    let epoch = bumped
        .strip_prefix("BUMPED ")
        .unwrap_or_else(|| panic!("{bumped}"))
        .to_string();
    nodes[0].kill();
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(replica.cluster_info("cluster_my_epoch"), epoch);
    let owned_by_replica =
        |n: &Node| owner_in_view_of(n, ranges[0].0).as_deref() == Some(replica_id.as_str());
    wait_until(
        "the others to follow the takeover",
        Duration::from_secs(20),
        || {
            [&nodes[1], &nodes[2], &replica]
                .iter()
                .all(|n| owned_by_replica(n) && n.cluster_info("cluster_state") == "ok")
        },
    );
    let written = Written::on(&replica, ranges[0].0..=ranges[0].1, "taken", 200);

    let _ = std::fs::remove_file(nodes[0].dir.join(STREAM_STALL.1));
    nodes[0].spawn();
    wait_until(
        "the old master to follow the replica",
        Duration::from_secs(30),
        || !nodes[0].is_master() && nodes[0].my_row()[3] == replica_id,
    );
    set_bus(&nodes[0], "run");
    let peers = [&replica, &nodes[1], &nodes[2]];
    wait_until(
        "every node to hear that it does",
        Duration::from_secs(30),
        || {
            peers.iter().all(|n| {
                n.conn()
                    .cmd(&["CLUSTER", "NODES"])
                    .text()
                    .lines()
                    .map(|l| l.split(' ').collect::<Vec<_>>())
                    .any(|f| f[0] == master_id && f[2].contains("slave") && f[3] == replica_id)
            })
        },
    );
    assert_eq!(replica.cluster_info("cluster_my_epoch"), epoch);
    for n in peers {
        ping_as_master(n, &nodes[0], &master_id, ranges[0], &epoch);
        assert!(owned_by_replica(n), "taken back on the node at {}", n.port);
    }
    assert!(replica.is_master());
    let after = Written::on(&replica, ranges[0].0..=ranges[0].1, "after", 50);
    // And it stays so, the old master a replica in sync.
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        assert!(replica.is_master() && peers.iter().all(|n| owned_by_replica(n)));
        std::thread::sleep(Duration::from_millis(200));
    }
    wait_until("the old master to sync", Duration::from_secs(20), || {
        nodes[0].repl_info("master_link_status").as_deref() == Some("up")
            && nodes[0].conn().cmd(&["DBSIZE"]).int() == 250
    });
    assert!(written.missing_on(&replica).is_empty());
    assert!(after.missing_on(&replica).is_empty());
}

#[test]
fn a_late_heartbeat_of_the_old_master_leaves_the_slots_master_id_lower() {
    a_late_heartbeat_of_the_old_master_leaves_the_slots(true);
}

#[test]
fn a_late_heartbeat_of_the_old_master_leaves_the_slots_master_id_higher() {
    a_late_heartbeat_of_the_old_master_leaves_the_slots(false);
}

/// The takeover of the tests above, with the replica restarted before its
/// master comes back, and the master, of the lower id, owning a slot the
/// replica never heard it take: it keeps that one and gives the replica
/// the rest at the tie, staying a master at the epoch they share. The node
/// that took over still moves on the collision after its restart (it is
/// in its nodes.conf), so the two end at different epochs, the same on
/// every node, each owning its own slots (#743).
#[test]
fn a_takeover_still_moves_on_the_collision_after_a_restart() {
    let (mut nodes, ranges) = form_cluster_with_env(3, &[BUS_CONTROL, STREAM_STALL]);
    let master_id = nodes[0].id();
    let replica = loop {
        let n = Node::start(&[]);
        if n.id() > master_id {
            break n;
        }
    };
    let mut replica = attach_replica(&nodes, &nodes[0], replica);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 4);
    }
    let replica_id = replica.id();
    // A slot no one owns, for the master to take unannounced.
    let spare = ranges[2].1;
    let spare_s = spare.to_string();
    assert!(
        nodes[2]
            .conn()
            .cmd(&["CLUSTER", "DELSLOTS", &spare_s])
            .is_ok()
    );
    for n in nodes[..2].iter().chain(std::iter::once(&replica)) {
        let _ = n.conn().cmd(&["CLUSTER", "DELSLOTS", &spare_s]);
    }
    wait_until("the slot to be no one's", Duration::from_secs(10), || {
        nodes
            .iter()
            .chain(std::iter::once(&replica))
            .all(|n| owner_in_view_of(n, spare).is_none())
    });
    wait_until(
        "another master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[1].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[1].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
                && nodes[0].cluster_info("cluster_my_epoch") != highest
        },
    );
    set_bus(&nodes[0], "mute");
    std::thread::sleep(Duration::from_millis(300));
    // Its replica hears nothing of what follows (the stream to it is held
    // back): the epoch is taken unannounced, to its replica too.
    std::fs::write(nodes[0].dir.join(STREAM_STALL.1), "").unwrap();
    assert!(
        nodes[0]
            .conn()
            .cmd(&["CLUSTER", "ADDSLOTS", &spare_s])
            .is_ok()
    );
    let bumped = nodes[0].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    let epoch = bumped
        .strip_prefix("BUMPED ")
        .unwrap_or_else(|| panic!("{bumped}"))
        .to_string();
    nodes[0].kill();
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(replica.cluster_info("cluster_my_epoch"), epoch);
    wait_until(
        "the others to follow the takeover",
        Duration::from_secs(20),
        || {
            nodes[1..]
                .iter()
                .all(|n| owner_in_view_of(n, ranges[0].0).as_deref() == Some(replica_id.as_str()))
        },
    );
    // Restarted before its master is back.
    replica.restart();
    wait_until(
        "the replica to serve again",
        Duration::from_secs(20),
        || {
            replica.is_master()
                && owner_in_view_of(&replica, ranges[0].0).as_deref() == Some(replica_id.as_str())
        },
    );

    set_bus(&nodes[0], "run");
    let _ = std::fs::remove_file(nodes[0].dir.join(STREAM_STALL.1));
    nodes[0].spawn();
    let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
    let epoch_in = |n: &Node, id: &str| row_of(n, id).map(|r| r[6].clone());
    let settled = || {
        all.iter().all(|n| {
            owner_in_view_of(n, ranges[0].0).as_deref() == Some(replica_id.as_str())
                && owner_in_view_of(n, spare).as_deref() == Some(master_id.as_str())
        }) && {
            let first = (epoch_in(all[0], &master_id), epoch_in(all[0], &replica_id));
            first.0 != first.1
                && all
                    .iter()
                    .all(|n| (epoch_in(n, &master_id), epoch_in(n, &replica_id)) == first)
        }
    };
    wait_until(
        "the two to end at different epochs, each with its own slots, on every node",
        Duration::from_secs(40),
        settled,
    );
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        settled(),
        "{}",
        all.iter()
            .map(|n| n.conn().cmd(&["CLUSTER", "NODES"]).text())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// A source whose `.handovers` record cannot be read whole (cut short, or
/// with a line that does not read) does not start: it cannot tell which
/// slots it may have been handing over, and serving them could take writes
/// that belong to another node. The file is left as it is (#743).
#[test]
fn a_node_whose_handovers_record_does_not_read_does_not_start() {
    let (mut nodes, _) = form_cluster(2);
    let id = nodes[1].id();
    nodes[0].kill();
    let path = nodes[0].dir.join("nodes.conf.handovers");
    for content in [
        format!("{} {id} 0-100\n", "a".repeat(40)),
        format!("{} {id} 0-100\ngarbage\nend\n", "a".repeat(40)),
    ] {
        std::fs::write(&path, &content).unwrap();
        let err = nodes[0].try_spawn().unwrap_err();
        assert!(
            err.contains("cluster handovers file") && err.contains("is unreadable"),
            "{err}"
        );
        nodes[0].kill();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    }
    std::fs::remove_file(&path).unwrap();
    nodes[0].spawn();
    assert!(nodes[0].is_master());
}

/// A handover whose outcome the source could not save to nodes.conf stays
/// recorded until it is saved (`fail.nodes-conf` makes every save fail):
/// killed before then, the source finds it at its restart, asks the
/// destination, and hands the slots over, rather than serve them from its
/// nodes.conf of before (#743).
#[test]
fn a_handover_stays_recorded_until_the_source_has_saved_its_outcome() {
    let src = Node::start_with_env(&[], &[FAILING_SAVES]);
    let dst = Node::start(&[]);
    let (mut nodes, _) = form_cluster_of(vec![src, dst]);
    let before = Written::on(&nodes[0], 0..=100, "before", 50);
    fail_saves(&nodes[0], true);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    wait_task_completed(&nodes[0], &task_id, "the source to finish its side");
    let path = nodes[0].dir.join("nodes.conf.handovers");
    assert!(
        std::fs::read_to_string(&path).is_ok_and(|t| t.contains(&task_id)),
        "the record went before nodes.conf had the outcome"
    );
    nodes[0].kill();
    fail_saves(&nodes[0], false);
    nodes[0].spawn();
    let dst_id = nodes[1].id();
    wait_until(
        "the restarted source to settle the handover",
        Duration::from_secs(30),
        || {
            !path.exists()
                && nodes
                    .iter()
                    .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    let mut c = nodes[0].conn();
    let reply = cmd_when_serving(&mut c, &["SET", &key_in(0..=100, "late"), "v"]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
    assert!(before.missing_on(&nodes[1]).is_empty());
}

/// A source restarted during a handover whose outcome it then cannot save
/// (`fail.nodes-conf` makes every save fail) settles the handover in
/// memory and lets writes go: its other slots are served, the slots handed
/// over answer `-MOVED`, and the record stays until a save works, rather
/// than writes held for as long as nodes.conf cannot be saved (#743). A
/// save that fails at startup stops a node, so the saves are made to fail
/// once it is up: the destination is down meanwhile, and the source waits
/// for it, holding writes; then the destination comes back and says it
/// took the slots.
#[test]
fn a_source_that_cannot_save_the_settled_handover_still_lets_writes_go() {
    let src = Node::start_with_env(&["--appendonly", "yes"], &[FAILING_SAVES]);
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_LOST_MS", "8000")]);
    let (mut nodes, ranges) = form_cluster_of(vec![src, dst]);
    assert!(
        nodes[0]
            .conn()
            .cmd(&[
                "CONFIG",
                "SET",
                "cluster-slot-migration-write-pause-timeout",
                "60000"
            ])
            .is_ok()
    );
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the destination to take the slots over",
        Duration::from_secs(30),
        || {
            nodes[1]
                .log()
                .contains("TAKEOVER's reply and claim are held back")
        },
    );
    nodes[0].kill();
    nodes[1].kill();
    nodes[0].spawn();
    wait_until(
        "the restarted source to wait for the destination",
        Duration::from_secs(20),
        || {
            nodes[0]
                .log()
                .contains("This node stopped during the handover")
        },
    );
    fail_saves(&nodes[0], true);
    nodes[1].spawn();
    // A write to another of its slots is answered, in a bounded time.
    let other = key_in(200..=ranges[0].1, "other");
    let port = nodes[0].port;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut c = Conn::connect(port);
        let _ = tx.send(cmd_when_serving(&mut c, &["SET", &other, "v"]));
    });
    let reply = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("writes still held while nodes.conf cannot be saved");
    assert!(reply.is_ok(), "{reply:?}");
    let mut c = nodes[0].conn();
    let reply = cmd_when_serving(&mut c, &["SET", &key_in(0..=100, "moved"), "v"]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
    let path = nodes[0].dir.join("nodes.conf.handovers");
    assert!(
        std::fs::read_to_string(&path).is_ok_and(|t| t.contains(&task_id)),
        "the record went before nodes.conf had the outcome"
    );
    fail_saves(&nodes[0], false);
    wait_until(
        "the record to go once a save works",
        Duration::from_secs(20),
        || !path.exists(),
    );
}

/// A destination that took slots over and failed before it answered the
/// source: its replica, which heard it claim them, is elected and takes
/// them over with the rest, with the writes the destination took to them,
/// and the source waits for that instead of claiming them back the moment
/// the destination is marked FAIL (#743). The source hears none of the
/// destination's claims (`KIVIDB_TEST_IGNORE_CLAIMS`); the destination
/// holds its answer back (`KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS`), takes
/// writes to the slots, and is killed. Every write the destination
/// acknowledged is on the slots' owner afterwards.
#[test]
fn a_source_waits_for_the_failover_of_a_destination_that_failed_mid_handover() {
    source_waits_for_the_failover_of_a_failed_destination(false);
}

/// The same with a new, empty destination, as a scale-out has: it owns
/// nothing but the slots it took, and nothing at all in the source's view.
/// Its replica is elected with just those (its claims are the destination's
/// slots in its view: the ones it heard it take), and the source waits for
/// that as well.
#[test]
fn a_source_waits_for_the_failover_of_an_empty_destination_that_failed_mid_handover() {
    source_waits_for_the_failover_of_a_failed_destination(true);
}

fn source_waits_for_the_failover_of_a_failed_destination(empty_destination: bool) {
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_IGNORE_CLAIMS", "ignore-claims")]);
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS", "60000")]);
    let third = Node::start(&[]);
    let mut nodes = if empty_destination {
        let (mut nodes, _) = form_cluster_of(vec![src, third, Node::start(&[])]);
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &dst.port.to_string()]);
        assert!(r.is_ok(), "MEET: {r:?}");
        nodes.insert(1, dst);
        nodes
    } else {
        form_cluster_of(vec![src, dst, third]).0
    };
    let dst_replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&dst_replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    if empty_destination {
        assert_eq!(nodes[1].my_row().len(), 8, "the destination owns no slot");
    }
    let dst_id = nodes[1].id();
    std::fs::write(nodes[0].dir.join("ignore-claims"), &dst_id).unwrap();
    assert!(
        nodes[0]
            .conn()
            .cmd(&[
                "CONFIG",
                "SET",
                "cluster-slot-migration-write-pause-timeout",
                "60000"
            ])
            .is_ok()
    );
    assert!(
        dst_replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    let before = Written::on(&nodes[0], 0..=100, "before", 100);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the destination to take the slots over and its replica to hear it",
        Duration::from_secs(30),
        || owner_in_view_of(&dst_replica, 50).as_deref() == Some(dst_id.as_str()),
    );
    assert_eq!(owner_in_view_of(&nodes[0], 50), Some(nodes[0].id()));
    let after = Written::on(&nodes[1], 0..=100, "after", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    nodes[1].kill();

    let replica_id = dst_replica.id();
    wait_until(
        "the destination's replica to be elected",
        Duration::from_secs(40),
        || dst_replica.is_master(),
    );
    let live: Vec<&Node> = nodes
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 1)
        .map(|(_, n)| n)
        .chain(std::iter::once(&dst_replica))
        .collect();
    // Settled on one owner of the slots, whichever.
    let mut owner = None;
    wait_until(
        "every node to agree on the slots' owner",
        Duration::from_secs(40),
        || {
            let first = owner_in_view_of(live[0], 50);
            owner = first.clone();
            first.is_some()
                && live.iter().all(|n| {
                    owner_in_view_of(n, 50) == first && n.cluster_info("cluster_state") == "ok"
                })
        },
    );
    let owner = owner.unwrap();
    let owner_node = live.iter().find(|n| n.id() == owner).unwrap();
    // Every write acknowledged to the slots is on their owner.
    let lost = after.missing_on(owner_node);
    assert!(
        lost.is_empty(),
        "{} acknowledged writes lost: the slots went to {}, the destination's replica is {}",
        lost.len(),
        if owner == nodes[0].id() {
            "the source"
        } else {
            owner.as_str()
        },
        replica_id
    );
    assert_eq!(
        owner, replica_id,
        "the replica elected with the slots keeps them"
    );
    let lost = before.missing_on(&dst_replica);
    assert!(lost.is_empty(), "{} imported keys lost", lost.len());
    // The source is writable again, and redirects the slots.
    let mut c = nodes[0].conn();
    let reply = cmd_when_serving(&mut c, &["SET", &key_in(0..=100, "late"), "v"]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
}

/// A destination that took slots over and failed before any node heard its
/// claim of them (`KIVIDB_TEST_TAKEOVER_LOST_MS`: neither its answer to the
/// source nor its heartbeats go out), after it acknowledged writes to them
/// with `WAIT 1` answered 1. Its replica has the claim with the writes, from
/// the replication stream, is elected with the slots, and keeps them: the
/// source, which waits for the failover (#743), gives them up rather than
/// claim them back. Every write the destination acknowledged, and every key
/// it imported, is on the slots' owner afterwards.
#[test]
fn a_replica_elected_after_its_master_took_slots_unannounced_has_them_with_their_writes() {
    let src = Node::start(&[]);
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_LOST_MS", "60000")]);
    let (mut nodes, _) = form_cluster_of(vec![src, dst, Node::start(&[])]);
    let dst_replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&dst_replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    assert!(
        nodes[0]
            .conn()
            .cmd(&[
                "CONFIG",
                "SET",
                "cluster-slot-migration-write-pause-timeout",
                "60000"
            ])
            .is_ok()
    );
    assert!(
        dst_replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    let before = Written::on(&nodes[0], 0..=100, "before", 100);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the destination to take the slots over",
        Duration::from_secs(30),
        || {
            nodes[1]
                .log()
                .contains("TAKEOVER's reply and claim are held back")
        },
    );
    let after = Written::on(&nodes[1], 0..=100, "after", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    nodes[1].kill();

    let replica_id = dst_replica.id();
    let live = [&nodes[0], &nodes[2], &dst_replica];
    let logs = || -> String {
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        wait_until_or(Duration::from_secs(40), || dst_replica.is_master()),
        "the destination's replica was not elected\n{}",
        logs()
    );
    let settled = wait_until_or(Duration::from_secs(40), || {
        live.iter().all(|n| {
            owner_in_view_of(n, 50).as_deref() == Some(replica_id.as_str())
                && n.cluster_info("cluster_state") == "ok"
        })
    });
    assert!(
        settled,
        "the slots did not settle on the destination's replica\n{}",
        logs()
    );
    let absent = after.missing_on(&dst_replica);
    assert!(
        absent.is_empty(),
        "{} acknowledged writes not on the owner\n{}",
        absent.len(),
        logs()
    );
    let absent = before.missing_on(&dst_replica);
    assert!(
        absent.is_empty(),
        "{} imported keys not on the owner",
        absent.len()
    );
    // The source redirects the slots, and serves its own.
    let mut c = nodes[0].conn();
    let reply = cmd_when_serving(&mut c, &["SET", &key_in(0..=100, "late"), "v"]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
}

/// A destination whose replica is behind in the stream
/// (`KIVIDB_TEST_STREAM_STALL`: the destination sends it nothing of the
/// stream, which stays queued there) does not take the slots over until
/// the replica has acknowledged what the import brought: the handoff is refused in the meantime, and the source
/// keeps the slots and tries again. Once the replica runs, the slots are
/// taken over; the destination is killed, its replica elected with them,
/// and every imported key is on it, and on the destination once it comes
/// back and follows it.
#[test]
fn a_destination_takes_slots_over_once_its_replicas_have_what_arrived() {
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_STREAM_STALL", "stream-stall")]);
    let (mut nodes, _) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    for node in [&nodes[0], &nodes[1]] {
        let r = node.conn().cmd(&[
            "CONFIG",
            "SET",
            "cluster-slot-migration-write-pause-timeout",
            "4000",
        ]);
        assert!(r.is_ok(), "{r:?}");
    }
    assert!(
        replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let stall = nodes[1].dir.join("stream-stall");
    std::fs::write(&stall, "").unwrap();
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the destination to refuse to take the slots over while its replica is behind",
        Duration::from_secs(30),
        || {
            nodes[1]
                .log()
                .contains("has not acknowledged what arrived in time")
        },
    );
    let state = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
    assert!(
        state
            .array()
            .first()
            .is_some_and(|task| task_field(task, "state").text() != "completed"),
        "{state:?}"
    );
    let src_id = nodes[0].id();
    assert_eq!(owner_in_view_of(&nodes[0], 50), Some(src_id.clone()));
    assert!(before.missing_on(&nodes[0]).is_empty());

    std::fs::remove_file(&stall).unwrap();
    wait_import_completed(&nodes[1], &task_id);
    let dst_id = nodes[1].id();
    wait_until(
        "every node to hold the destination as the owner",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &replica]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    nodes[1].kill();
    let replica_id = replica.id();
    let live = [&nodes[0], &nodes[2], &replica];
    wait_until(
        "the destination's replica to be elected with the slots",
        Duration::from_secs(40),
        || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, 50).as_deref() == Some(replica_id.as_str())
                        && n.cluster_info("cluster_state") == "ok"
                })
        },
    );
    let absent = before.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} imported keys not on the owner",
        absent.len()
    );
    nodes[1].spawn();
    wait_until(
        "the destination to follow its replica",
        Duration::from_secs(40),
        || !nodes[1].is_master() && nodes[1].my_row()[3] == replica_id,
    );
    let absent = before.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} imported keys not on the owner",
        absent.len()
    );
}

/// A slot moved key by key (`SETSLOT IMPORTING` / `MIGRATING`, `MIGRATE`,
/// `SETSLOT NODE`): the new owner tells its replicas in the replication
/// stream that it owns the slot, ahead of any write to it. The replica here
/// takes in none of its master's heartbeat claims (`KIVIDB_TEST_IGNORE_CLAIMS`),
/// and holds the slot as its master's all the same.
#[test]
fn a_slot_set_to_this_node_is_claimed_to_its_replicas_in_the_stream() {
    let (nodes, ranges) = form_cluster(3);
    let replica = add_replica_with_env(&nodes, &nodes[1], &[IGNORE_CLAIMS]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (src_id, dst_id) = (nodes[0].id(), nodes[1].id());
    std::fs::write(replica.dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    let slot = ranges[0].0 + 7;
    let key = key_in(slot..=slot, "moved");
    let slot = slot.to_string();
    let mut s = nodes[0].conn();
    assert!(s.cmd(&["SET", &key, "v"]).is_ok());
    assert!(
        nodes[1]
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );
    let port = nodes[1].port.to_string();
    let reply = s.cmd(&["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS", &key]);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    for node in [&nodes[1], &nodes[0]] {
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
                .is_ok()
        );
    }
    let slot: u16 = slot.parse().unwrap();
    wait_until(
        "the replica to hold the slot as its master's",
        Duration::from_secs(10),
        || owner_in_view_of(&replica, slot).as_deref() == Some(dst_id.as_str()),
    );
}

/// The pause timeout of the handoff, on the source and the destination.
fn set_pause_timeout(nodes: &[&Node], ms: &str) {
    for node in nodes {
        let r = node.conn().cmd(&[
            "CONFIG",
            "SET",
            "cluster-slot-migration-write-pause-timeout",
            ms,
        ]);
        assert!(r.is_ok(), "{r:?}");
    }
}

/// `CLUSTER MIGRATION CANCEL` on the destination while its takeover waits
/// for its replica (the stream to it held back, `KIVIDB_TEST_STREAM_STALL`):
/// the takeover is refused, the import canceled, and the source keeps the
/// slots and every key of them; the destination never owns them.
#[test]
fn a_cancel_during_the_takeover_wait_leaves_the_slots_with_the_source() {
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_STREAM_STALL", "stream-stall")]);
    let (nodes, _) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    set_pause_timeout(&[&nodes[0], &nodes[1]], "20000");
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let stall = nodes[1].dir.join("stream-stall");
    std::fs::write(&stall, "").unwrap();
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the takeover to wait for the replica",
        Duration::from_secs(30),
        || nodes[1].log().contains("Taking slots 0-100 over once"),
    );
    let r = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ID", &task_id]);
    assert_eq!(r, Resp::Int(1), "{r:?}");
    std::thread::sleep(Duration::from_secs(1));
    std::fs::remove_file(&stall).unwrap();
    wait_until(
        "the import to end canceled",
        Duration::from_secs(30),
        || {
            nodes[1]
                .conn()
                .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id])
                .array()
                .first()
                .is_some_and(|task| task_field(task, "state").text() == "canceled")
        },
    );
    let src_id = nodes[0].id();
    wait_until(
        "every node to hold the source as the owner",
        Duration::from_secs(30),
        || {
            [&nodes[0], &nodes[1], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(src_id.as_str()))
        },
    );
    let absent = before.missing_on(&nodes[0]);
    assert!(absent.is_empty(), "{} keys not on the source", absent.len());
    assert!(!nodes[1].log().contains("Slots 0-100 imported from"));
}

/// Takeovers refused for the replica (the stream to it held back) for
/// longer than the import's limit on the source's silence: the import acts
/// on the silence between takeovers, never during one, and once the replica
/// has what arrived, the slots are taken with every key, on the destination
/// and on its replica.
#[test]
fn a_takeover_that_waits_past_the_source_silence_keeps_what_arrived() {
    let dst = Node::start_with_env(
        &[],
        &[
            ("KIVIDB_TEST_STREAM_STALL", "stream-stall"),
            ("KIVIDB_TEST_SOURCE_SILENCE_MS", "3000"),
        ],
    );
    let (nodes, _) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    set_pause_timeout(&[&nodes[0], &nodes[1]], "20000");
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let stall = nodes[1].dir.join("stream-stall");
    std::fs::write(&stall, "").unwrap();
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the takeover to wait for the replica",
        Duration::from_secs(30),
        || nodes[1].log().contains("Taking slots 0-100 over once"),
    );
    // Well past the 3 s the import waits for a silent source here
    // (`KIVIDB_TEST_SOURCE_SILENCE_MS`).
    std::thread::sleep(Duration::from_secs(8));
    std::fs::remove_file(&stall).unwrap();
    wait_import_completed(&nodes[1], &task_id);
    let dst_id = nodes[1].id();
    wait_until(
        "every node to hold the destination as the owner",
        Duration::from_secs(30),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &replica]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    // And its replica has everything it was sent.
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "10000"]).int(), 1);
}

/// A link to the destination that is not one of its replicas as the
/// cluster knows them (a `PSYNC` from a test, which never acknowledges)
/// does not hold the takeover up: the slots are taken over once the
/// destination's replica has what arrived.
#[test]
fn a_link_that_is_no_replica_of_this_node_does_not_hold_the_takeover_up() {
    let (nodes, _) = form_cluster(3);
    let replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let mut other = Conn::connect(nodes[1].port);
    other
        .stream
        .write_all(b"*3\r\n$5\r\nPSYNC\r\n$1\r\n?\r\n$2\r\n-1\r\n")
        .unwrap();
    let mut line = String::new();
    other.reader.read_line(&mut line).unwrap();
    assert!(line.starts_with("+FULLRESYNC"), "{line}");
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    assert!(
        !nodes[1].log().contains("has not acknowledged what arrived"),
        "{}",
        nodes[1].log()
    );
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    drop(other);
}

/// Nor does such a link stand in for a replica of the destination that is
/// down and not yet marked failed: a `PSYNC` from a test acknowledges
/// everything, the destination's replica is stopped while the takeover
/// waits (the stream held back, `KIVIDB_TEST_STREAM_STALL`), and the
/// takeover is refused, naming the replica, until the replica is marked
/// failed.
#[test]
fn a_link_that_is_no_replica_of_this_node_does_not_stand_in_for_one() {
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_STREAM_STALL", "stream-stall")]);
    let (nodes, _) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let mut replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    set_pause_timeout(&[&nodes[0], &nodes[1]], "2000");
    let mut other = Conn::connect(nodes[1].port);
    other
        .stream
        .write_all(b"*3\r\n$5\r\nPSYNC\r\n$1\r\n?\r\n$2\r\n-1\r\n")
        .unwrap();
    let mut line = String::new();
    other.reader.read_line(&mut line).unwrap();
    assert!(line.starts_with("+FULLRESYNC"), "{line}");
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let acker = {
        let stop = std::sync::Arc::clone(&stop);
        let mut stream = other.stream.try_clone().unwrap();
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = stream
                    .write_all(b"*3\r\n$8\r\nREPLCONF\r\n$3\r\nACK\r\n$13\r\n1000000000000\r\n");
                std::thread::sleep(Duration::from_millis(50));
            }
        })
    };
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let replica_port = replica.port;
    let stall = nodes[1].dir.join("stream-stall");
    std::fs::write(&stall, "").unwrap();
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the takeover to wait for the replica",
        Duration::from_secs(30),
        || nodes[1].log().contains("Taking slots 0-100 over once"),
    );
    let replica_id = replica.id();
    replica.kill();
    let refused = format!(":{replica_port} has not acknowledged what arrived in time");
    assert!(
        wait_until_or(Duration::from_secs(30), || nodes[1]
            .log()
            .contains(&refused)),
        "the takeover was not refused for the stopped replica\n{}",
        nodes[1].log()
    );
    let status = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
    let task = status.array().first().cloned().unwrap();
    assert!(
        task_field(&task, "takeover_refused")
            .text()
            .contains(&refused),
        "{status:?}"
    );
    // Once the replica is marked failed, the slots are taken over.
    wait_until(
        "the stopped replica to be marked failed",
        Duration::from_secs(60),
        || flags_of(&nodes[1], &replica_id).contains("fail"),
    );
    std::fs::remove_file(&stall).unwrap();
    wait_import_completed(&nodes[1], &task_id);
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = acker.join();
}

/// A replica of the destination that was down when the destination took
/// slots over, and comes back after the destination has failed, with
/// `cluster-replica-validity-factor 0`: it is elected to the destination's
/// own slots, and the voters' `UPDATE` does not give it the slots it never
/// saw arrive. The destination, back, keeps those, with their keys (its
/// AOF).
#[test]
fn a_replica_down_when_its_master_took_slots_is_not_given_them_by_the_voters() {
    let dst = Node::start(&["--appendonly", "yes"]);
    let (mut nodes, ranges) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let mut replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (dst_id, replica_id) = (nodes[1].id(), replica.id());
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    replica.kill();
    wait_until(
        "the replica to be marked failed",
        Duration::from_secs(30),
        || row_of(&nodes[1], &replica_id).is_some_and(|row| row[2].split(',').any(|f| f == "fail")),
    );
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "the other masters to hear of the new owner",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    nodes[1].kill();
    replica.spawn();
    let own = ranges[1].0;
    wait_until(
        "the replica to be elected to the destination's own slots",
        Duration::from_secs(60),
        || {
            replica.is_master()
                && owner_in_view_of(&nodes[0], own).as_deref() == Some(replica_id.as_str())
        },
    );
    for _ in 0..20 {
        assert_ne!(
            owner_in_view_of(&replica, 50).as_deref(),
            Some(replica_id.as_str()),
            "given slots it never saw arrive"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    nodes[1].spawn();
    wait_until(
        "the destination, back, to hold the slots it took",
        Duration::from_secs(60),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &replica].iter().all(|n| {
                owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
}

/// `KIVIDB_TEST_REPLICA_LINK_DOWN`: the file, in a replica's directory, while
/// which it has no replication link to its master.
const LINK_DOWN: (&str, &str) = ("KIVIDB_TEST_REPLICA_LINK_DOWN", "link-down");

/// Cut `node` off, still running, or let it reach the others again: its
/// replication link down, and its cluster bus stalled (`heard` false: it
/// sends and decides nothing, and takes in what comes only once the cut
/// heals) or muted (`heard` true: it sends nothing, and takes in what comes,
/// its master's claims among it, as when only the replication link is cut).
fn cut_off(node: &Node, cut: bool, heard: bool) {
    let link = node.dir.join(LINK_DOWN.1);
    if cut {
        std::fs::write(&link, "").unwrap();
        set_bus(node, if heard { "mute" } else { "stall" });
    } else {
        let _ = std::fs::remove_file(&link);
        set_bus(node, "run");
    }
}

/// How a replica cut off during an import ([`replica_cut_off_during_an_import`])
/// comes to stand.
#[derive(Clone, Copy, PartialEq)]
enum Stands {
    /// Elected, after the cut heals.
    Elected,
    /// `CLUSTER FAILOVER TAKEOVER` on it, before the cut heals.
    ByHand,
}

/// A replica of the destination cut off from it part way through an import
/// ([`cut_off`], `heard`), once it holds some of what the import brought.
/// It is marked failed, and the destination takes the slots over without
/// it, with writes to them that reached the destination meanwhile. The
/// destination then fails, and the replica, with
/// `cluster-replica-validity-factor 0`, stands (`stands`). It takes the
/// destination's own slots, and not those of the import, whose data it does
/// not all hold: not from the voters' `UPDATE`, nor, when it heard its
/// master's claim of them, from its own table. The destination, back, holds
/// them, with every key (its AOF).
fn replica_cut_off_during_an_import(heard: bool, stands: Stands, restarted: bool) {
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_HANDOFF_DELAY_MS", "10000")]);
    let dst = Node::start(&["--appendonly", "yes"]);
    let (mut nodes, ranges) = form_cluster_of(vec![src, dst, Node::start(&[])]);
    let mut replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[LINK_DOWN, BUS_CONTROL],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (dst_id, replica_id) = (nodes[1].id(), replica.id());
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the replica to hold some of what the import brought",
        Duration::from_secs(30),
        || replica.conn().cmd(&["DBSIZE"]).int() > 0,
    );
    cut_off(&replica, true, heard);
    wait_until(
        "the replica to be marked failed",
        Duration::from_secs(30),
        || flags_of(&nodes[1], &replica_id).contains("fail"),
    );
    let during = Written::on(&nodes[0], 0..=100, "during", 100);
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "the other masters to hear of the new owner",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    if heard {
        wait_until(
            "the cut-off replica to hear its master's claim",
            Duration::from_secs(20),
            || owner_in_view_of(&replica, 50).as_deref() == Some(dst_id.as_str()),
        );
        // It says which of its master's slots it does not hold.
        assert_eq!(
            replica.cluster_info("cluster_slots_not_held_ranges"),
            "0-100"
        );
        assert_eq!(replica.cluster_info("cluster_slots_not_held"), "101");
    }
    if restarted {
        // Its nodes.conf has the slots as its master's, as it heard; that
        // it does not hold them is kept over the restart.
        replica.restart();
        assert!(
            wait_until_or(Duration::from_secs(20), || {
                replica.cluster_info("cluster_slots_not_held_ranges") == "0-100"
            }),
            "the replica does not say it holds none of slots 0-100 after its restart: {}\n{}",
            replica.cluster_info("cluster_slots_not_held_ranges"),
            replica.log()
        );
    }
    nodes[1].kill();
    let own = ranges[1].0;
    if stands == Stands::ByHand {
        let r = replica.conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
        assert!(r.is_ok(), "{r:?}");
        wait_until("the replica to take over", Duration::from_secs(20), || {
            replica.is_master()
        });
    }
    cut_off(&replica, false, heard);
    wait_until(
        "the replica to stand for the destination's own slots",
        Duration::from_secs(60),
        || {
            replica.is_master()
                && owner_in_view_of(&nodes[0], own).as_deref() == Some(replica_id.as_str())
        },
    );
    for _ in 0..20 {
        assert_ne!(
            owner_in_view_of(&replica, 50).as_deref(),
            Some(replica_id.as_str()),
            "given slots whose data it does not hold\n{}",
            replica.log()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let left = replica.log().contains("promoted without slots 0-100");
    eprintln!("the replica left slots 0-100 with the destination at its promotion: {left}");
    if heard {
        assert!(left, "{}", replica.log());
    }
    nodes[1].spawn();
    wait_until(
        "the destination, back, to hold the slots it took",
        Duration::from_secs(60),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &replica].iter().all(|n| {
                owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
    for written in [&before, &during] {
        let absent = written.missing_on(&nodes[1]);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// [`replica_cut_off_during_an_import`]: the replica's bus stalled, what its
/// master sends reaches it only once the cut heals; it is elected then.
#[test]
fn a_replica_cut_off_part_way_through_an_import_is_not_given_its_slots_by_the_voters() {
    replica_cut_off_during_an_import(false, Stands::Elected, false);
}

/// [`replica_cut_off_during_an_import`]: only its replication link is cut,
/// and it hears its master take the slots; it is elected once the cut
/// heals, with the slots it holds.
#[test]
fn a_replica_that_hears_its_master_take_slots_it_does_not_hold_is_elected_without_them() {
    replica_cut_off_during_an_import(true, Stands::Elected, false);
}

/// [`replica_cut_off_during_an_import`]: only its replication link is cut,
/// it hears its master take the slots, and it is restarted before its
/// master fails: it still does not hold them (`<nodes.conf>.not-held`), and
/// is elected without them.
#[test]
fn a_replica_restarted_after_hearing_its_master_take_slots_is_elected_without_them() {
    replica_cut_off_during_an_import(true, Stands::Elected, true);
}

/// [`replica_cut_off_during_an_import`]: only its replication link is cut,
/// it hears its master take the slots, and `CLUSTER FAILOVER TAKEOVER` is
/// sent to it: it takes the slots it holds, and logs the others.
#[test]
fn a_takeover_by_hand_takes_only_the_slots_the_replica_holds() {
    replica_cut_off_during_an_import(true, Stands::ByHand, false);
}

/// A node that imports slots and hands others over at once: its takeover
/// and its handover never overlap, nor does its takeover come within a few
/// heartbeats after its handover, so that the two claims are at epochs that
/// order them. `takeover_first` false: the takeover is held after its
/// replica acknowledged (failpoint `takeover-acknowledged`), the handover
/// away from the node runs and ends, and the takeover is refused, then
/// taken once the handover's grace is over. True: the handover is held
/// before it pauses writes (`handoff-pausing`), the takeover raises the
/// node's config epoch, and the handover is given up for it, then made at
/// the next attempt. Either way every node ends with each slot's owner, and
/// every key on it.
fn importing_and_handing_over_at_once(takeover_first: bool) {
    let dst = Node::start_with_env(
        &[],
        &[(
            "KIVIDB_TEST_FAILPOINTS",
            "takeover-acknowledged,handoff-pausing",
        )],
    );
    let (nodes, ranges) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    set_pause_timeout(&[&nodes[0], &nodes[1], &nodes[2]], "30000");
    let (d_id, e_id) = (nodes[1].id(), nodes[2].id());
    let (a, b) = (ranges[1].0, ranges[1].0 + 100);
    let coming = Written::on(&nodes[0], 0..=100, "coming", 100);
    let going = Written::on(&nodes[1], a..=b, "going", 100);
    let failpoint = |name: &str, n: u32| nodes[1].dir.join(format!("failpoint.{name}.{n}"));
    let wait_for = |what: &str, file: &std::path::Path| {
        wait_until(what, Duration::from_secs(30), || file.exists());
    };
    let task_in = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    wait_for(
        "the takeover into the node to be held",
        &failpoint("takeover-acknowledged", 1),
    );
    let task_out = nodes[2]
        .conn()
        .cmd(&[
            "CLUSTER",
            "MIGRATION",
            "IMPORT",
            &a.to_string(),
            &b.to_string(),
        ])
        .text();
    wait_for(
        "the handover away from the node to be held",
        &failpoint("handoff-pausing", 1),
    );
    if takeover_first {
        std::fs::remove_file(failpoint("takeover-acknowledged", 1)).unwrap();
        wait_import_completed(&nodes[1], &task_in);
        std::fs::remove_file(failpoint("handoff-pausing", 1)).unwrap();
        wait_until(
            "the handover to be given up for the node's new epoch",
            Duration::from_secs(20),
            || nodes[1].log().contains("config epoch went from"),
        );
        wait_for(
            "the next attempt of the handover",
            &failpoint("handoff-pausing", 2),
        );
        std::fs::remove_file(failpoint("handoff-pausing", 2)).unwrap();
        wait_import_completed(&nodes[2], &task_out);
    } else {
        std::fs::remove_file(failpoint("handoff-pausing", 1)).unwrap();
        wait_import_completed(&nodes[2], &task_out);
        std::fs::remove_file(failpoint("takeover-acknowledged", 1)).unwrap();
        wait_until(
            "the takeover to be refused for the handover",
            Duration::from_secs(20),
            || {
                let log = nodes[1].log();
                log.contains("handing its slots over")
                    || log.contains("destination's claim may not have reached every node")
            },
        );
        wait_for(
            "the next attempt of the takeover",
            &failpoint("takeover-acknowledged", 2),
        );
        std::fs::remove_file(failpoint("takeover-acknowledged", 2)).unwrap();
        wait_import_completed(&nodes[1], &task_in);
    }
    wait_until(
        "every node to hold the owner of both moves",
        Duration::from_secs(30),
        || {
            nodes.iter().chain(std::iter::once(&replica)).all(|n| {
                owner_in_view_of(n, 50).as_deref() == Some(d_id.as_str())
                    && owner_in_view_of(n, a).as_deref() == Some(e_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
    let absent = coming.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the node", absent.len());
    let absent = going.missing_on(&nodes[2]);
    assert!(
        absent.is_empty(),
        "{} keys not on the new owner",
        absent.len()
    );
}

/// [`importing_and_handing_over_at_once`]: the handover first.
#[test]
fn a_takeover_into_a_node_that_just_handed_slots_over_waits_for_the_grace() {
    importing_and_handing_over_at_once(false);
}

/// [`importing_and_handing_over_at_once`]: the takeover first.
#[test]
fn a_handover_away_from_a_node_that_just_took_slots_over_is_made_again() {
    importing_and_handing_over_at_once(true);
}

/// A KiviDB 1.2 source (`KIVIDB_1_2_BIN`), whose `TAKEOVER` does not say its
/// config epoch: the destination takes the slots over at an epoch above the
/// ones it knows, with every key.
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn an_import_from_a_1_2_source_is_taken_over() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_NODE_BIN", bin.as_str())]);
    let (nodes, _) = form_cluster_of(vec![src, Node::start(&[])]);
    let version = nodes[0].conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    let dst_id = nodes[1].id();
    wait_until(
        "both to hold the destination as the owner",
        Duration::from_secs(20),
        || {
            nodes
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
}

/// A KiviDB 1.2 destination (`KIVIDB_1_2_BIN`), which reads no more of a
/// `TAKEOVER` than its task id: the source of this release, which sends its
/// config epoch after it, hands the slots over all the same, with every key.
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn an_import_into_a_1_2_destination_is_taken_over() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_NODE_BIN", bin.as_str())]);
    let (nodes, _) = form_cluster_of(vec![Node::start(&[]), dst]);
    let version = nodes[1].conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    let dst_id = nodes[1].id();
    wait_until(
        "both to hold the destination as the owner",
        Duration::from_secs(20),
        || {
            nodes
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
}

/// A takeover whose reserved epoch another master reaches while it waits:
/// held after its replica acknowledged what arrived (failpoint
/// `takeover-acknowledged`). The source takes no new config epoch while it
/// hands the slots over (its `CLUSTER BUMPEPOCH` is refused); another master
/// takes the very epoch reserved (`CLUSTER BUMPEPOCH`: no node hears of an
/// epoch taken for a takeover before a claim at it), and the destination
/// hears of it. The takeover is refused, the source keeps the slots, and the
/// next attempt takes them at a newer epoch, with every key, on every node and
/// on the destination's replica.
#[test]
fn a_takeover_is_refused_when_another_master_reaches_its_epoch_meanwhile() {
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_FAILPOINTS", "takeover-acknowledged")]);
    let (nodes, _) = form_cluster_of(vec![
        Node::start(&[]),
        dst,
        Node::start(&[]),
        Node::start(&[]),
    ]);
    let replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    set_pause_timeout(&[&nodes[0], &nodes[1]], "30000");
    // A third master holds the highest epoch, known to all as the current
    // one: the epoch reserved for the takeover, and the fourth master's bump
    // below, are both the one above it.
    wait_until(
        "a third master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[2].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[2].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
        },
    );
    let other = &nodes[3];
    let (src_id, dst_id, other_id) = (nodes[0].id(), nodes[1].id(), other.id());
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    let held = nodes[1].dir.join("failpoint.takeover-acknowledged.1");
    wait_until("the takeover to be held", Duration::from_secs(30), || {
        held.exists()
    });
    let r = nodes[0].conn().cmd(&["CLUSTER", "BUMPEPOCH"]);
    assert!(
        r.err()
            .is_some_and(|e| e.contains("handing its slots over")),
        "{r:?}"
    );
    // The epoch the destination took for the takeover is its current one,
    // one above every config epoch it knew. No other node hears of it before
    // a claim at it: another master's bump, from what it knows, takes that
    // same epoch.
    let reserved: u64 = nodes[1]
        .cluster_info("cluster_current_epoch")
        .parse()
        .unwrap();
    let bumped = other.conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    let other_epoch: u64 = bumped
        .strip_prefix("BUMPED ")
        .unwrap_or_else(|| panic!("{bumped}"))
        .parse()
        .unwrap();
    assert!(other_epoch >= reserved, "{other_epoch} {reserved}");
    wait_until(
        "the destination to hear the other master's new epoch",
        Duration::from_secs(10),
        || row_of(&nodes[1], &other_id).is_some_and(|row| row[6] == other_epoch.to_string()),
    );
    std::fs::remove_file(&held).unwrap();
    wait_until(
        "the takeover to be refused for the other master's epoch",
        Duration::from_secs(20),
        || nodes[1].log().contains("at or above the epoch"),
    );
    assert_eq!(owner_in_view_of(&nodes[0], 50), Some(src_id.clone()));
    let again = nodes[1].dir.join("failpoint.takeover-acknowledged.2");
    wait_until(
        "the next attempt to be held",
        Duration::from_secs(30),
        || again.exists(),
    );
    std::fs::remove_file(&again).unwrap();
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "every node, the replica too, to hold the destination as the owner",
        Duration::from_secs(20),
        || {
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    let dst_epoch: u64 = nodes[1].cluster_info("cluster_my_epoch").parse().unwrap();
    assert!(dst_epoch > other_epoch, "{dst_epoch} {other_epoch}");
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
}

/// Two imports into one destination, whose takeovers end in the other order
/// than the one they took their epochs in (both held at the failpoint
/// `takeover-acknowledged`, the later one let go first). The first one's
/// claim then reaches the destination's replica late (its stream held back,
/// `KIVIDB_TEST_STREAM_STALL`), after the heartbeat that claims the slots at
/// the destination's newer config epoch: the claim in the stream is at that
/// epoch too, and the replica holds both imports' slots.
#[test]
fn a_replica_holds_the_slots_of_two_takeovers_that_end_in_the_other_order() {
    let dst = Node::start_with_env(
        &[],
        &[
            ("KIVIDB_TEST_STREAM_STALL", "stream-stall"),
            ("KIVIDB_TEST_FAILPOINTS", "takeover-acknowledged"),
        ],
    );
    let (nodes, ranges) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let replica = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
        // The first takeover is to take the slots at the epoch it reserves:
        // a master still to move on a collision could reach that epoch
        // meanwhile, and the takeover would be refused and tried again, its
        // next marker held back with the stream below.
        wait_epochs_settled(&all);
    }
    set_pause_timeout(&[&nodes[0], &nodes[1], &nodes[2]], "30000");
    let dst_id = nodes[1].id();
    let (b0, b1) = (ranges[2].0, ranges[2].0 + 100);
    let first = Written::on(&nodes[0], 0..=100, "first", 100);
    let second = Written::on(&nodes[2], b0..=b1, "second", 100);
    let held = |n: u32| {
        nodes[1]
            .dir
            .join(format!("failpoint.takeover-acknowledged.{n}"))
    };
    let task_a = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    wait_until(
        "the first takeover to be held",
        Duration::from_secs(30),
        || held(1).exists(),
    );
    assert_eq!(std::fs::read_to_string(held(1)).unwrap(), task_a);
    let task_b = nodes[1]
        .conn()
        .cmd(&[
            "CLUSTER",
            "MIGRATION",
            "IMPORT",
            &b0.to_string(),
            &b1.to_string(),
        ])
        .text();
    wait_until(
        "the second takeover to be held",
        Duration::from_secs(30),
        || held(2).exists(),
    );
    std::fs::remove_file(held(2)).unwrap();
    wait_import_completed(&nodes[1], &task_b);
    wait_until(
        "the replica to hold the second import's slots",
        Duration::from_secs(20),
        || owner_in_view_of(&replica, b0).as_deref() == Some(dst_id.as_str()),
    );
    std::fs::write(nodes[1].dir.join("stream-stall"), "").unwrap();
    std::fs::remove_file(held(1)).unwrap();
    wait_import_completed(&nodes[1], &task_a);
    wait_until(
        "the replica to hear the first import's slots from the heartbeats",
        Duration::from_secs(20),
        || owner_in_view_of(&replica, 50).as_deref() == Some(dst_id.as_str()),
    );
    assert_eq!(
        replica.cluster_info("cluster_slots_not_held_ranges"),
        "0-100"
    );
    std::fs::remove_file(nodes[1].dir.join("stream-stall")).unwrap();
    wait_until(
        "the replica to hold both imports' slots",
        Duration::from_secs(20),
        || replica.cluster_info("cluster_slots_not_held") == "0",
    );
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "10000"]).int(), 1);
    for written in [&first, &second] {
        let absent = written.missing_on(&nodes[1]);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// A master that takes a slot with `CLUSTER ADDSLOTS` and then a new config
/// epoch with `CLUSTER BUMPEPOCH` (as `redis-cli --cluster fix` does), its
/// replica's link down meanwhile (`KIVIDB_TEST_REPLICA_LINK_DOWN`): the
/// replica hears the slot from the heartbeats at the new epoch, and once its
/// link is back the stream's claims (the one `BUMPEPOCH` sends among them)
/// confirm it.
#[test]
fn a_replica_holds_a_slot_its_master_added_and_then_bumped_the_epoch_of() {
    let (nodes, ranges) = form_cluster(3);
    let replica = add_replica_with(&nodes, &nodes[1], &[], &[LINK_DOWN]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let m_id = nodes[1].id();
    let spare = ranges[2].1;
    let spare_s = spare.to_string();
    for n in nodes.iter().chain(std::iter::once(&replica)) {
        let _ = n.conn().cmd(&["CLUSTER", "DELSLOTS", &spare_s]);
    }
    wait_until("the slot to be no one's", Duration::from_secs(20), || {
        let mut none = true;
        for n in nodes.iter().chain(std::iter::once(&replica)) {
            if owner_in_view_of(n, spare).is_some() {
                none = false;
                let _ = n.conn().cmd(&["CLUSTER", "DELSLOTS", &spare_s]);
            }
        }
        none
    });
    // Another master holds the highest epoch, so that the master's bump
    // below takes a new one.
    let r = nodes[0].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
    let highest = nodes[0].cluster_info("cluster_my_epoch");
    wait_until(
        "the master to know the highest epoch",
        Duration::from_secs(10),
        || nodes[1].cluster_info("cluster_current_epoch") == highest,
    );
    std::fs::write(replica.dir.join(LINK_DOWN.1), "").unwrap();
    wait_until(
        "the replica's link to be down",
        Duration::from_secs(20),
        || replica.repl_info("master_link_status").as_deref() == Some("down"),
    );
    assert!(
        nodes[1]
            .conn()
            .cmd(&["CLUSTER", "ADDSLOTS", &spare_s])
            .is_ok()
    );
    let bumped = nodes[1].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    assert!(bumped.starts_with("BUMPED"), "{bumped}");
    wait_until(
        "the replica to hear the slot from the heartbeats",
        Duration::from_secs(20),
        || owner_in_view_of(&replica, spare).as_deref() == Some(m_id.as_str()),
    );
    assert_eq!(
        replica.cluster_info("cluster_slots_not_held_ranges"),
        format!("{spare}-{spare}")
    );
    std::fs::remove_file(replica.dir.join(LINK_DOWN.1)).unwrap();
    wait_until(
        "the replica to hold the slot",
        Duration::from_secs(30),
        || replica.cluster_info("cluster_slots_not_held") == "0",
    );
}

/// A replica that does not hold slots its master took (cut off, only its
/// replication link: it heard the claim) while its master restarts: once
/// its link is back it is sent the dataset, and the claim the restarted
/// master sends ahead of it (every master sends its replicas its slots at
/// start-up, which the hub keeps) confirms them.
#[test]
fn a_replica_holds_its_masters_slots_after_a_full_sync_from_a_restarted_master() {
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_HANDOFF_DELAY_MS", "10000")]);
    let dst = Node::start(&["--appendonly", "yes"]);
    let (mut nodes, _) = form_cluster_of(vec![src, dst, Node::start(&[])]);
    let replica = add_replica_with(&nodes, &nodes[1], &[], &[LINK_DOWN, BUS_CONTROL]);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (dst_id, replica_id) = (nodes[1].id(), replica.id());
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the replica to hold some of what the import brought",
        Duration::from_secs(30),
        || replica.conn().cmd(&["DBSIZE"]).int() > 0,
    );
    cut_off(&replica, true, true);
    wait_until(
        "the replica to be marked failed",
        Duration::from_secs(30),
        || flags_of(&nodes[1], &replica_id).contains("fail"),
    );
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "the cut-off replica to hear its master's claim",
        Duration::from_secs(20),
        || owner_in_view_of(&replica, 50).as_deref() == Some(dst_id.as_str()),
    );
    assert_eq!(
        replica.cluster_info("cluster_slots_not_held_ranges"),
        "0-100"
    );
    nodes[1].kill();
    nodes[1].spawn();
    cut_off(&replica, false, true);
    wait_until(
        "the replica to hold its master's slots",
        Duration::from_secs(60),
        || {
            replica.repl_info("master_link_status").as_deref() == Some("up")
                && replica.cluster_info("cluster_slots_not_held") == "0"
        },
    );
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "10000"]).int(), 1);
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
}

/// The destination fails after its replica acknowledged what arrived, and
/// before the replica took in its claim of the slots: the takeover held at
/// the failpoint `takeover-acknowledged` meanwhile, the stream to the replica
/// held back from there (`KIVIDB_TEST_STREAM_STALL`), and the replica taking
/// in none of the destination's heartbeat claims (`KIVIDB_TEST_IGNORE_CLAIMS`).
/// The replica, which holds what arrived (the stream told it, `ARRIVED`), is
/// elected with the slots the destination took, the voters' `UPDATE` telling
/// it the destination's claims, and has every key of them.
#[test]
fn a_replica_that_holds_what_arrived_is_given_the_slots_its_master_took_before_failing() {
    let dst = Node::start_with_env(
        &[],
        &[
            ("KIVIDB_TEST_STREAM_STALL", "stream-stall"),
            ("KIVIDB_TEST_FAILPOINTS", "takeover-acknowledged"),
        ],
    );
    let (mut nodes, ranges) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[IGNORE_CLAIMS],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    set_pause_timeout(&[&nodes[0], &nodes[1]], "30000");
    let (src_id, dst_id, replica_id) = (nodes[0].id(), nodes[1].id(), replica.id());
    // The third master holds the highest epoch, known to all as the
    // current one, and every config epoch differs: no collision moves the
    // destination's epoch between what arrived and the kill (checked below).
    wait_until(
        "a master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[2].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[2].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
        },
    );
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    let held = nodes[1].dir.join("failpoint.takeover-acknowledged.1");
    wait_until(
        "the takeover to be held once its replica has acknowledged what arrived",
        Duration::from_secs(30),
        || held.exists(),
    );
    let reserved = nodes[1].cluster_info("cluster_current_epoch");
    let arrived = format!(
        "this node holds what arrived of slots 0-100 on its master, for a takeover at epoch \
         {reserved}"
    );
    wait_until(
        "the replica to hold what arrived",
        Duration::from_secs(10),
        || replica.log().contains(&arrived),
    );
    std::fs::write(nodes[1].dir.join("stream-stall"), "").unwrap();
    std::fs::write(replica.dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    std::fs::remove_file(&held).unwrap();
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "the other masters to hear of the new owner",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    assert_eq!(
        owner_in_view_of(&replica, 50).as_deref(),
        Some(src_id.as_str()),
        "the replica took in its master's claim"
    );
    // The destination's epoch is still the one what arrived was for.
    assert_eq!(nodes[1].cluster_info("cluster_my_epoch"), reserved);
    nodes[1].kill();
    let live = [&nodes[0], &nodes[2], &replica];
    let logs = || -> String {
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        wait_until_or(Duration::from_secs(60), || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, 50).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, ranges[1].0).as_deref() == Some(replica_id.as_str())
                        && n.cluster_info("cluster_state") == "ok"
                })
        }),
        "the replica was not elected with the slots its master took\n{}",
        logs()
    );
    let absent = before.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} imported keys not on the owner",
        absent.len()
    );
}

/// A takeover refused, its replica holding what arrived for it, and a later
/// one that succeeds while the replica is cut off (`cut_off`): the first is
/// refused for another replica of the destination, stopped (`SIGSTOP`), and
/// writes to the slots reach the destination between the two. The
/// destination and that other replica fail, and the cut heals: the replica,
/// with `cluster-replica-validity-factor 0`, is elected to the destination's
/// own slots, and the voters' `UPDATE` does not give it the imported ones,
/// which the destination took at a newer epoch than the one it holds what
/// arrived for. The destination, back, holds them, with every key.
#[test]
fn a_replica_cut_off_between_two_takeovers_is_not_given_the_slots_by_the_voters() {
    let dst = Node::start(&["--appendonly", "yes"]);
    let (mut nodes, ranges) = form_cluster_of(vec![Node::start(&[]), dst, Node::start(&[])]);
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[LINK_DOWN, BUS_CONTROL],
    );
    let mut other = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain([&replica, &other]).collect();
        wait_cluster_ok(&all, all.len());
    }
    set_pause_timeout(&[&nodes[0], &nodes[1]], "4000");
    let (dst_id, replica_id) = (nodes[1].id(), replica.id());
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    signal(&other, "-STOP");
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    let refused = format!(":{} has not acknowledged what arrived in time", other.port);
    wait_until(
        "a takeover to be refused for the stopped replica",
        Duration::from_secs(30),
        || nodes[1].log().contains(&refused),
    );
    assert!(
        replica
            .log()
            .contains("this node holds what arrived of slots 0-100"),
        "{}",
        replica.log()
    );
    cut_off(&replica, true, false);
    let between = Written::on(&nodes[0], 0..=100, "between", 100);
    signal(&other, "-CONT");
    wait_until(
        "the cut-off replica to be marked failed",
        Duration::from_secs(30),
        || flags_of(&nodes[1], &replica_id).contains("fail"),
    );
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "the other masters to hear of the new owner",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    other.kill();
    nodes[1].kill();
    cut_off(&replica, false, false);
    let own = ranges[1].0;
    wait_until(
        "the replica to be elected to the destination's own slots",
        Duration::from_secs(60),
        || {
            replica.is_master()
                && owner_in_view_of(&nodes[0], own).as_deref() == Some(replica_id.as_str())
        },
    );
    for _ in 0..20 {
        assert_ne!(
            owner_in_view_of(&replica, 50).as_deref(),
            Some(replica_id.as_str()),
            "given slots whose data it does not hold\n{}",
            replica.log()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    nodes[1].spawn();
    wait_until(
        "the destination, back, to hold the slots it took",
        Duration::from_secs(60),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &replica].iter().all(|n| {
                owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
    for written in [&before, &between] {
        let absent = written.missing_on(&nodes[1]);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// A source silent for longer than the destination waits for it (its
/// handoff held 8 s, `KIVIDB_TEST_HANDOFF_DELAY_MS`, with no write to the
/// slots meanwhile, past the destination's 3 s,
/// `KIVIDB_TEST_SOURCE_SILENCE_MS`): the destination gives the attempt up, and the source's
/// `TAKEOVER` that comes after is refused: the source keeps the slots with
/// every key meanwhile. The import is tried again, and completes, with every
/// key on the destination.
#[test]
fn a_takeover_after_the_source_went_silent_is_refused() {
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_HANDOFF_DELAY_MS", "8000")]);
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_SOURCE_SILENCE_MS", "3000")]);
    let (nodes, _) = form_cluster_of(vec![src, dst, Node::start(&[])]);
    let before = Written::on(&nodes[0], 0..=100, "before", 200);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the destination to give the attempt up for the silence",
        Duration::from_secs(45),
        || nodes[1].log().contains("the source went silent"),
    );
    let src_id = nodes[0].id();
    assert_eq!(owner_in_view_of(&nodes[0], 50), Some(src_id));
    assert!(before.missing_on(&nodes[0]).is_empty());
    wait_until(
        "the source's late TAKEOVER to be refused",
        Duration::from_secs(30),
        || {
            nodes[1]
                .log()
                .contains("the source has given this attempt up")
        },
    );
    wait_import_completed(&nodes[1], &task_id);
    let absent = before.missing_on(&nodes[1]);
    assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
}

/// A replica attached after its master took slots over is sent the kept
/// claim with its dataset: it takes in none of its master's heartbeat
/// claims (`KIVIDB_TEST_IGNORE_CLAIMS`), and holds the slots as its
/// master's all the same.
#[test]
fn a_replica_sent_the_dataset_in_full_is_told_the_claim_with_it() {
    let (nodes, _) = form_cluster(3);
    let dst_id = nodes[1].id();
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    let replica = Node::start_with_env(&[], &[IGNORE_CLAIMS]);
    std::fs::write(replica.dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &replica.port.to_string()]);
    assert!(r.is_ok(), "MEET: {r:?}");
    wait_until(
        "the new node to know the destination",
        Duration::from_secs(15),
        || row_of(&replica, &dst_id).is_some(),
    );
    let r = replica.conn().cmd(&["CLUSTER", "REPLICATE", &dst_id]);
    assert!(r.is_ok(), "REPLICATE: {r:?}");
    wait_until(
        "the replica to hold the slots as its master's",
        Duration::from_secs(20),
        || owner_in_view_of(&replica, 50).as_deref() == Some(dst_id.as_str()),
    );
}

/// A master that handed its last slots over owns none and does not vote. A
/// replica of the destination that has not heard the destination take them
/// still has that master as their owner: it takes in none of the
/// destination's claims, neither in its heartbeats (`KIVIDB_TEST_IGNORE_CLAIMS`)
/// nor in the stream (`KIVIDB_TEST_IGNORE_STREAM_CLAIMS`), and it holds what
/// arrived (the stream told it so, `ARRIVED`). Once the destination fails, the replica is
/// elected all the same, with the slots the destination took: the masters
/// it asks tell it the destination's own claims (`UPDATE`), and it counts
/// the masters that own slots as they do, three, not four. Four masters, the
/// source's slots all moved to the destination; then the destination is
/// killed.
#[test]
fn a_replica_that_has_not_heard_its_master_take_slots_counts_the_masters_that_own_slots() {
    let (mut nodes, ranges) = form_cluster(4);
    let replica = add_replica_with_env(
        &nodes,
        &nodes[1],
        &[IGNORE_CLAIMS, ("KIVIDB_TEST_IGNORE_STREAM_CLAIMS", "1")],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 5);
    }
    assert!(
        replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    let (src_id, dst_id, replica_id) = (nodes[3].id(), nodes[1].id(), replica.id());
    std::fs::write(replica.dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    let (a, b) = ranges[3];
    let before = Written::on(&nodes[3], a..=b, "before", 100);
    let task_id = nodes[1]
        .conn()
        .cmd(&[
            "CLUSTER",
            "MIGRATION",
            "IMPORT",
            &a.to_string(),
            &b.to_string(),
        ])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "the other masters to hear of the new owner",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[2], &nodes[3]]
                .iter()
                .all(|n| owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str()))
        },
    );
    // It takes in none of the destination's claims: the slots are not the
    // destination's in its view, whenever it is looked at. They are the
    // source's in its table; `CLUSTER NODES` lists them on the source's
    // line while the source is a master, and on no line once the source,
    // left with no slots, follows the destination as a replica (when the
    // destination's claim reaches it before its own handover ends; see
    // `a_replica_that_has_not_heard_its_master_take_slots_is_elected_with_them_after_the_source_follows_its_master`).
    for _ in 0..10 {
        let owner = owner_in_view_of(&replica, a);
        // No line only while the source is a replica in its view.
        let source_follows = owner.is_none()
            && row_of(&replica, &src_id).is_some_and(|row| row[2].contains("slave"));
        assert!(
            owner.as_deref() == Some(src_id.as_str()) || source_follows,
            "{owner:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    // Acknowledged by the destination, and on its replica.
    let after = Written::on(&nodes[1], a..=b, "after", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    nodes[1].kill();

    let live = [&nodes[0], &nodes[2], &nodes[3], &replica];
    let logs = || -> String {
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        wait_until_or(Duration::from_secs(30), || replica.is_master()),
        "the replica was not elected in 30 s\n{}",
        logs()
    );
    assert!(
        wait_until_or(Duration::from_secs(30), || {
            live.iter().all(|n| {
                owner_in_view_of(n, a).as_deref() == Some(replica_id.as_str())
                    && owner_in_view_of(n, ranges[1].0).as_deref() == Some(replica_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        }),
        "not every node has it as the owner of both sets of slots in 30 s\n{}",
        logs()
    );
    let absent = after.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} acknowledged writes not on the owner",
        absent.len()
    );
    let absent = before.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} imported keys not on the owner",
        absent.len()
    );
}

/// How the destination's config epoch moves after its takeover, in
/// [`replica_follows_its_masters_claim_after_its_epoch_moved`].
#[derive(Clone, Copy, PartialEq, Debug)]
enum EpochMoves {
    /// A config epoch collision with another master that took the
    /// takeover's very epoch meanwhile, unheard (its cluster bus held,
    /// `KIVIDB_TEST_BUS_CONTROL`): of two
    /// masters at one epoch the one with the lower node id moves, and the
    /// destination is given the lowest.
    Collision,
    /// `CLUSTER BUMPEPOCH` on the destination.
    BumpEpoch,
}

/// [`a_replica_that_has_not_heard_its_master_take_slots_counts_the_masters_that_own_slots`],
/// with the destination's config epoch moved after its takeover (`moves`):
/// the masters the replica asks for its vote tell it the destination's
/// claims at that newer epoch, not at the one its stream told it what
/// arrived for (`ARRIVED`). Its stream carried the destination's claim at
/// the newer epoch too (`TAKEN`, which a collision and `BUMPEPOCH` send),
/// ahead of the writes that follow it: the replica holds the slots as of
/// that claim, and is elected with them in the normal time, with every
/// acknowledged write and imported key.
///
/// When the destination's claim reaches the source ahead of the takeover's
/// reply, the source follows the destination as a second replica (see
/// `hand_over_slots`): the writes are acknowledged by both replicas, either
/// may be elected, and the one elected owns both sets of slots with every
/// acknowledged write and imported key.
fn replica_follows_its_masters_claim_after_its_epoch_moved(moves: EpochMoves) {
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "takeover-acknowledged"),
        BUS_CONTROL,
    ];
    let started: Vec<Node> = (0..4).map(|_| Node::start_with_env(&[], &env)).collect();
    let (mut nodes, ranges) = form_cluster_of(started);
    // By node id: the destination the lowest, the master that collides with
    // it the highest, the source and a master that holds the highest epoch
    // between them.
    let mut by_id: Vec<usize> = (0..nodes.len()).collect();
    by_id.sort_by_cached_key(|&i| nodes[i].id());
    let (d, y, s, x) = (by_id[0], by_id[1], by_id[2], by_id[3]);
    let replica = add_replica_with_env(
        &nodes,
        &nodes[d],
        &[IGNORE_CLAIMS, ("KIVIDB_TEST_IGNORE_STREAM_CLAIMS", "1")],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    assert!(
        replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    set_pause_timeout(&[&nodes[s], &nodes[d]], "30000");
    let (src_id, dst_id, x_id, replica_id) =
        (nodes[s].id(), nodes[d].id(), nodes[x].id(), replica.id());
    std::fs::write(replica.dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    // A master between them holds the highest epoch, known to all as the
    // current one: the epoch reserved for the takeover, and the colliding
    // master's bump below, are both the one above it.
    wait_until(
        "a master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[y].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[y].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
        },
    );
    let (a, b) = ranges[s];
    let before = Written::on(&nodes[s], a..=b, "before", 100);
    let task_id = nodes[d]
        .conn()
        .cmd(&[
            "CLUSTER",
            "MIGRATION",
            "IMPORT",
            &a.to_string(),
            &b.to_string(),
        ])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    let held = nodes[d].dir.join("failpoint.takeover-acknowledged.1");
    wait_until(
        "the takeover to be held once its replica has acknowledged what arrived",
        Duration::from_secs(30),
        || held.exists(),
    );
    let reserved: u64 = nodes[d]
        .cluster_info("cluster_current_epoch")
        .parse()
        .unwrap();
    let arrived = format!(
        "this node holds what arrived of slots {a}-{b} on its master, for a takeover at epoch \
         {reserved}"
    );
    wait_until(
        "the replica to hold what arrived",
        Duration::from_secs(10),
        || replica.log().contains(&arrived),
    );
    if moves == EpochMoves::Collision {
        // It takes the reserved epoch without the destination hearing of
        // it before the takeover.
        set_bus(&nodes[x], "stall");
        wait_until(
            "the colliding master's bus to be held",
            Duration::from_secs(10),
            || nodes[x].log().contains("(test) the bus is stalled"),
        );
        let bumped = nodes[x].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
        assert_eq!(bumped, format!("BUMPED {reserved}"));
    }
    std::fs::remove_file(&held).unwrap();
    wait_import_completed(&nodes[d], &task_id);
    assert_eq!(
        nodes[d].cluster_info("cluster_my_epoch"),
        reserved.to_string(),
        "the takeover's epoch"
    );
    let moved = match moves {
        EpochMoves::Collision => {
            set_bus(&nodes[x], "run");
            wait_until(
                "the destination to move on the collision",
                Duration::from_secs(20),
                || nodes[d].cluster_info("cluster_my_epoch") != reserved.to_string(),
            );
            let moved = nodes[d].cluster_info("cluster_my_epoch");
            let collided = format!("config epoch collision with {x_id} — moved to {moved}");
            assert!(nodes[d].log().contains(&collided), "{}", nodes[d].log());
            moved
        }
        EpochMoves::BumpEpoch => {
            // Another master above it first: BUMPEPOCH moves only a master
            // that does not hold the highest epoch.
            wait_until(
                "the other master to know the takeover's epoch",
                Duration::from_secs(10),
                || row_of(&nodes[y], &dst_id).is_some_and(|row| row[6] == reserved.to_string()),
            );
            let r = nodes[y].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            let above: u64 = r
                .strip_prefix("BUMPED ")
                .unwrap_or_else(|| panic!("{r}"))
                .parse()
                .unwrap();
            wait_until(
                "the destination to know the other master's epoch",
                Duration::from_secs(10),
                || nodes[d].cluster_info("cluster_current_epoch") == above.to_string(),
            );
            let r = nodes[d].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            r.strip_prefix("BUMPED ")
                .unwrap_or_else(|| panic!("{r}"))
                .to_string()
        }
    };
    let moved: u64 = moved.parse().unwrap();
    assert!(moved > reserved, "{moved} {reserved}");
    wait_until(
        "the other masters to hear the destination claim the slots at its new epoch",
        Duration::from_secs(20),
        || {
            [y, s, x].iter().all(|&i| {
                owner_in_view_of(&nodes[i], a).as_deref() == Some(dst_id.as_str())
                    && row_of(&nodes[i], &dst_id).is_some_and(|row| row[6] == moved.to_string())
            })
        },
    );
    // It takes in none of the destination's claims. The slots are the
    // source's in its view, or nobody's: when the destination's claim reaches
    // the source ahead of the takeover's reply, the source follows the
    // destination as a replica, and `CLUSTER NODES` lists slots on master
    // rows only.
    let seen = owner_in_view_of(&replica, a);
    assert!(
        seen.is_none() || seen.as_deref() == Some(src_id.as_str()),
        "{seen:?}"
    );
    // Acknowledged by the destination, and on each of its replicas: its own,
    // and the source when it follows the destination.
    let source_follows = !nodes[s].is_master();
    let replicas: i64 = if source_follows { 2 } else { 1 };
    let after = Written::on(&nodes[d], a..=b, "after", 100);
    assert_eq!(
        nodes[d]
            .conn()
            .cmd(&["WAIT", &replicas.to_string(), "10000"])
            .int(),
        replicas,
        "source follows the destination: {source_follows}"
    );
    nodes[d].kill();

    let live: Vec<&Node> = [y, s, x]
        .iter()
        .map(|&i| &nodes[i])
        .chain(std::iter::once(&replica))
        .collect();
    // Either replica of the destination may be elected: the one that is
    // owns both sets of slots in every view, and holds every acknowledged
    // write and imported key.
    let mut candidates: Vec<(&Node, &str)> = vec![(&replica, replica_id.as_str())];
    if source_follows {
        candidates.push((&nodes[s], src_id.as_str()));
    }
    let logs = || -> String {
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        wait_until_or(Duration::from_secs(30), || candidates
            .iter()
            .any(|(n, _)| n.is_master())),
        "no replica of the destination was elected in 30 s ({moves:?}, epoch {reserved} moved to \
         {moved}, source follows the destination: {source_follows})\n{}",
        logs()
    );
    let mut owner: Option<&Node> = None;
    assert!(
        wait_until_or(Duration::from_secs(30), || {
            owner = candidates
                .iter()
                .find(|(_, id)| {
                    live.iter().all(|n| {
                        owner_in_view_of(n, a).as_deref() == Some(*id)
                            && owner_in_view_of(n, ranges[d].0).as_deref() == Some(*id)
                            && n.cluster_info("cluster_state") == "ok"
                    })
                })
                .map(|&(n, _)| n);
            owner.is_some()
        }),
        "not every node has one replica of the destination as the owner of both sets of slots \
         in 30 s\n{}",
        logs()
    );
    let owner = owner.unwrap();
    let absent = after.missing_on(owner);
    assert!(
        absent.is_empty(),
        "{} acknowledged writes not on the owner",
        absent.len()
    );
    let absent = before.missing_on(owner);
    assert!(
        absent.is_empty(),
        "{} imported keys not on the owner",
        absent.len()
    );
}

#[test]
fn a_replica_holds_the_slots_its_master_took_when_a_collision_moved_its_epoch() {
    replica_follows_its_masters_claim_after_its_epoch_moved(EpochMoves::Collision);
}

#[test]
fn a_replica_holds_the_slots_its_master_took_when_bumpepoch_moved_its_epoch() {
    replica_follows_its_masters_claim_after_its_epoch_moved(EpochMoves::BumpEpoch);
}

/// The other side of the tests above, for a replica that has not taken its
/// master's `TAKEN` into its table (`KIVIDB_TEST_IGNORE_CLAIMS`,
/// `KIVIDB_TEST_IGNORE_STREAM_CLAIMS`): a claim the voters relay at a newer
/// epoch than the last `TAKEN` it read is not taken in from the `UPDATE`
/// (`master_claims_arrived`). Four masters, the source's slots all imported
/// into the destination; the replica reads the takeover's `ARRIVED` and
/// `TAKEN`, and acknowledges writes after it. Then it is cut off
/// (`cut_off`) and marked failed; the slots go back to the source, take
/// writes there, and are imported into the destination again, at a newer
/// epoch. The destination fails and the cut heals: the voters tell the
/// replica the destination's claims at that newer epoch, which it does not
/// take, and it is not elected (the source, which owns no slots, has no
/// vote, and the replica still counts it). The destination, back, owns the
/// slots with every key and acknowledged write.
#[test]
fn an_update_at_a_newer_epoch_than_the_streams_claim_is_not_taken_in_by_a_replica_without_it() {
    let (mut nodes, ranges) = form_cluster_of(vec![
        Node::start(&[]),
        Node::start(&["--appendonly", "yes"]),
        Node::start(&[]),
        Node::start(&[]),
    ]);
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[
            IGNORE_CLAIMS,
            ("KIVIDB_TEST_IGNORE_STREAM_CLAIMS", "1"),
            LINK_DOWN,
            BUS_CONTROL,
        ],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (src_id, dst_id, replica_id) = (nodes[3].id(), nodes[1].id(), replica.id());
    std::fs::write(replica.dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    let (a, b) = ranges[3];
    let (a_s, b_s) = (a.to_string(), b.to_string());
    let import = ["CLUSTER", "MIGRATION", "IMPORT", a_s.as_str(), b_s.as_str()];
    // Sent until it is taken: the source of the import before may still be
    // finishing its side.
    let import_into = |n: &Node| -> String {
        let mut task_id = String::new();
        wait_until("the import to be taken", Duration::from_secs(30), || {
            task_id = n.conn().cmd(&import).text();
            task_id.len() == 40
        });
        task_id
    };
    let owned_by = |id: &str, on: &[usize]| {
        let id = id.to_string();
        let on = on.to_vec();
        move |nodes: &[Node]| {
            on.iter()
                .all(|&i| owner_in_view_of(&nodes[i], a).as_deref() == Some(id.as_str()))
        }
    };
    let before = Written::on(&nodes[3], a..=b, "before", 100);
    let task_id = import_into(&nodes[1]);
    wait_import_completed(&nodes[1], &task_id);
    let to_dst = owned_by(&dst_id, &[0, 2, 3]);
    wait_until(
        "the other masters to hear of the new owner",
        Duration::from_secs(20),
        || to_dst(&nodes),
    );
    assert!(
        replica
            .log()
            .contains(&format!("this node holds what arrived of slots {a}-{b}")),
        "{}",
        replica.log()
    );
    let first = Written::on(&nodes[1], a..=b, "first", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    let first_epoch: u64 = nodes[1].cluster_info("cluster_my_epoch").parse().unwrap();

    cut_off(&replica, true, false);
    wait_until(
        "the cut-off replica to be marked failed",
        Duration::from_secs(30),
        || flags_of(&nodes[1], &replica_id).contains("fail"),
    );
    // Back to the source, with writes there.
    let task_id = import_into(&nodes[3]);
    wait_import_completed(&nodes[3], &task_id);
    let to_src = owned_by(&src_id, &[0, 1, 2]);
    wait_until(
        "the other masters to hear the source own the slots again",
        Duration::from_secs(20),
        || to_src(&nodes),
    );
    let between = Written::on(&nodes[3], a..=b, "between", 100);
    // And into the destination again: a takeover whose data the replica
    // does not hold.
    let task_id = import_into(&nodes[1]);
    wait_import_completed(&nodes[1], &task_id);
    wait_until(
        "the other masters to hear of the new owner again",
        Duration::from_secs(20),
        || to_dst(&nodes),
    );
    let again_epoch: u64 = nodes[1].cluster_info("cluster_my_epoch").parse().unwrap();
    assert!(again_epoch > first_epoch, "{again_epoch} {first_epoch}");
    nodes[1].kill();
    cut_off(&replica, false, false);

    wait_until(
        "the replica to stand for election",
        Duration::from_secs(30),
        || replica.log().contains("Starting election"),
    );
    for _ in 0..150 {
        assert!(
            !replica.is_master(),
            "elected while it does not hold the slots' writes\n{}",
            replica.log()
        );
        for n in [&nodes[0], &nodes[2], &nodes[3], &replica] {
            assert_ne!(
                owner_in_view_of(n, a).as_deref(),
                Some(replica_id.as_str()),
                "given slots whose data it does not hold\n{}",
                replica.log()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // It was told the destination's claim at the newer epoch, and did not
    // take it.
    let log = replica.log();
    assert!(
        log.lines()
            .any(|l| l.contains("answered this node's vote request")
                && l.contains(&format!("{a}-{b} at config epoch"))),
        "{log}"
    );
    assert_eq!(
        owner_in_view_of(&replica, a).as_deref(),
        Some(src_id.as_str())
    );

    nodes[1].spawn();
    wait_until(
        "the destination, back, to own the slots again",
        Duration::from_secs(60),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &nodes[3]]
                .iter()
                .all(|n| {
                    owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str())
                        && n.cluster_info("cluster_state") == "ok"
                })
        },
    );
    for written in [&before, &first, &between] {
        let absent = written.missing_on(&nodes[1]);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// `CLUSTER MIGRATION IMPORT a b` on `node`, sent until it is taken (the
/// source of an import just before may still be finishing its side), and
/// waited for until it completes.
fn import_until_taken(node: &Node, a: u16, b: u16) {
    let (a, b) = (a.to_string(), b.to_string());
    let mut task_id = String::new();
    wait_until("the import to be taken", Duration::from_secs(30), || {
        task_id = node
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &a, &b])
            .text();
        task_id.len() == 40
    });
    wait_import_completed(node, &task_id);
}

/// The node that owns `slot` in `node`'s nodes.conf on disk.
fn owner_in_conf_of(node: &Node, slot: u16) -> Option<String> {
    let conf = std::fs::read_to_string(node.dir.join("nodes.conf")).ok()?;
    conf.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(' ').collect();
        let owns = fields.iter().skip(8).any(|range| {
            let (a, b) = range.split_once('-').unwrap_or((range, range));
            matches!((a.parse::<u16>(), b.parse::<u16>()), (Ok(a), Ok(b)) if a <= slot && slot <= b)
        });
        owns.then(|| fields[0].to_string())
    })
}

/// Which slots leave the destination and come back while its replica is
/// cut off, in [`replica_stopped_while_slots_leave_and_come_back`].
#[derive(Clone, Copy, PartialEq, Debug)]
enum Moved {
    /// Slots imported from the source first, the replica holding them.
    Imported,
    /// Some of the destination's own slots.
    Own,
}

/// How the masters that vote stand, in
/// [`replica_stopped_while_slots_leave_and_come_back`].
#[derive(Clone, Copy, PartialEq, Debug)]
enum Voters {
    /// Both check when the slots a candidate claims came to its master.
    Checking,
    /// The source votes without that
    /// check (`KIVIDB_TEST_VOTER_SKIPS_CAME_AT`); the third master checks.
    SourceSkips,
    /// As `SourceSkips`, the third master restarted after the slots came
    /// back, with its `<cluster-config-file>.came-at`.
    SourceSkipsThirdRestarted,
    /// As `SourceSkips`, the third master restarted after the slots came
    /// back without its `.came-at` (moved aside): it takes each slot to have
    /// come at its owner's config epoch.
    SourceSkipsThirdRestartedWithoutFile,
}

/// How the replica is kept away while the slots leave and come back, in
/// [`replica_stopped_while_slots_leave_and_come_back`].
#[derive(Clone, Copy, PartialEq, Debug)]
enum Away {
    /// Stopped (its process down, its AOF keeping what it had): it hears
    /// nothing of the slots' moves, its table still has them as its
    /// master's, and it claims them; the voters refuse them for when they
    /// came (`came_at`).
    Stopped,
    /// Cut off (`cut_off`: replication link down, bus held): the claims sent
    /// to it meanwhile are taken in when the cut heals, the slots' coming
    /// back among them, a gain its stream has not confirmed: it does not
    /// hold them, and does not claim them (`followed_imports::NotHeld`).
    Cut,
}

/// How the replica stands, in
/// [`replica_stopped_while_slots_leave_and_come_back`].
#[derive(Clone, Copy, PartialEq, Debug)]
enum Standing {
    /// Elected, once the cut heals.
    Elected,
    /// `CLUSTER FAILOVER FORCE` on it, once the cut heals (too stale to
    /// stand of its own accord: `cluster-replica-validity-factor 1`).
    Force,
}

/// A replica of the destination D, an ordinary one (it takes its master's
/// claims into its table from the stream and the heartbeats), holds slots
/// R of D (`moved`: slots imported from the source S, or some of D's own)
/// and reads D's claim of them. It is stopped (its process down: it hears
/// nothing, its AOF keeps what it had) and marked failed; R goes to S,
/// takes writes there, and is imported into D again. D fails and the
/// replica starts again: its table still has R as D's, and it claims R at
/// the epoch of the last claim of D it read (written down, `.not-held`).
/// The voters, which know R came to D at a newer epoch since, refuse it and
/// say so (`came_at`, `UPDATE`): it is elected only for D's other slots,
/// whose writes it holds. D, back, owns R with every write, S's included.
fn replica_stopped_while_slots_leave_and_come_back(
    moved: Moved,
    voters: Voters,
    stands: Standing,
    away: Away,
) {
    let skips: &[(&str, &str)] = match voters {
        Voters::Checking => &[],
        _ => &[("KIVIDB_TEST_VOTER_SKIPS_CAME_AT", "1")],
    };
    let (mut nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(&[], skips),
        Node::start(&["--appendonly", "yes"]),
        Node::start(&[]),
    ]);
    let factor = match stands {
        Standing::Elected => "0",
        Standing::Force => "1",
    };
    let env: &[(&str, &str)] = match away {
        Away::Stopped => &[],
        Away::Cut => &[LINK_DOWN, BUS_CONTROL],
    };
    let mut replica = add_replica_with(
        &nodes,
        &nodes[1],
        &[
            "--cluster-replica-validity-factor",
            factor,
            "--appendonly",
            "yes",
        ],
        env,
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (src_id, dst_id, replica_id) = (nodes[0].id(), nodes[1].id(), replica.id());
    let (a, b) = match moved {
        Moved::Imported => (0, 100),
        Moved::Own => (ranges[1].0, ranges[1].0 + 100),
    };
    let own = ranges[1].1;
    let before = Written::on(
        if moved == Moved::Imported {
            &nodes[0]
        } else {
            &nodes[1]
        },
        a..=b,
        "before",
        100,
    );
    if moved == Moved::Imported {
        import_until_taken(&nodes[1], a, b);
    }
    wait_until(
        "every node, the replica too, to have the destination as the owner",
        Duration::from_secs(20),
        || {
            nodes
                .iter()
                .chain(std::iter::once(&replica))
                .all(|n| owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str()))
                && replica.cluster_info("cluster_slots_not_held") == "0"
        },
    );
    let first = Written::on(&nodes[1], a..=b, "first", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    match away {
        Away::Stopped => {
            // Its AOF has the writes before it is stopped.
            std::thread::sleep(Duration::from_millis(1500));
            replica.kill();
        }
        Away::Cut => cut_off(&replica, true, false),
    }
    wait_until(
        "the replica to be marked failed",
        Duration::from_secs(30),
        || flags_of(&nodes[1], &replica_id).contains("fail"),
    );
    // To the source, with writes there, and back to the destination.
    import_until_taken(&nodes[0], a, b);
    wait_until(
        "the other masters to have the source as the owner",
        Duration::from_secs(20),
        || {
            [&nodes[1], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, a).as_deref() == Some(src_id.as_str()))
        },
    );
    let between = Written::on(&nodes[0], a..=b, "between", 100);
    import_until_taken(&nodes[1], a, b);
    wait_until(
        "the other masters to have the destination as the owner again",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str()))
        },
    );
    if matches!(
        voters,
        Voters::SourceSkipsThirdRestarted | Voters::SourceSkipsThirdRestartedWithoutFile
    ) {
        // Restarted once its nodes.conf has the destination as the owner
        // again: the restart is to start from that view.
        wait_until(
            "the third master's nodes.conf to have the destination as the owner",
            Duration::from_secs(10),
            || owner_in_conf_of(&nodes[2], a).as_deref() == Some(dst_id.as_str()),
        );
    }
    match voters {
        Voters::SourceSkipsThirdRestarted => {
            nodes[2].kill();
            nodes[2].spawn();
        }
        Voters::SourceSkipsThirdRestartedWithoutFile => {
            nodes[2].kill();
            let file = nodes[2].dir.join("nodes.conf.came-at");
            assert!(file.exists(), "no {}", file.display());
            std::fs::rename(&file, nodes[2].dir.join("came-at.aside")).unwrap();
            nodes[2].spawn();
        }
        _ => {}
    }
    if matches!(
        voters,
        Voters::SourceSkipsThirdRestarted | Voters::SourceSkipsThirdRestartedWithoutFile
    ) {
        let all: Vec<&Node> = nodes.iter().collect();
        wait_cluster_ok(&all, 4);
    }
    nodes[1].kill();
    // Started again, it has not been in step with its master since: with
    // `cluster-replica-validity-factor 1` it does not stand of its own
    // accord, and is asked to by `CLUSTER FAILOVER FORCE`.
    match away {
        Away::Stopped => replica.spawn(),
        Away::Cut => cut_off(&replica, false, false),
    }
    if stands == Standing::Force {
        wait_until(
            "the destination to be marked failed",
            Duration::from_secs(30),
            || flags_of(&nodes[0], &dst_id).contains("fail"),
        );
        let r = replica.conn().cmd(&["CLUSTER", "FAILOVER", "FORCE"]);
        assert!(r.is_ok(), "{r:?}");
    }
    let live = [&nodes[0], &nodes[2], &replica];
    let logs = || -> String {
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    if voters == Voters::SourceSkipsThirdRestartedWithoutFile {
        // The third master takes every slot of the destination to have come
        // at its config epoch, newer than the last claim the replica read:
        // it refuses each of them, and the replica is not elected.
        wait_until("the replica to stand", Duration::from_secs(30), || {
            replica.log().contains("Starting election")
                || replica.log().contains("Manual failover: starting")
        });
        for _ in 0..150 {
            assert!(
                !replica.is_master(),
                "the restarted voter refuses every slot of the master: no election is to be won\n{}",
                logs()
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    } else {
        assert!(
            wait_until_or(Duration::from_secs(60), || {
                replica.is_master()
                    && owner_in_view_of(&nodes[0], own).as_deref() == Some(replica_id.as_str())
            }),
            "the replica was not elected for the destination's other slots\n{}",
            logs()
        );
        for _ in 0..20 {
            for n in live {
                assert_ne!(
                    owner_in_view_of(n, a).as_deref(),
                    Some(replica_id.as_str()),
                    "slots that came to the master after the claim the replica read stay with the master\n{}",
                    logs()
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if away == Away::Stopped {
            assert!(
                replica.log().contains("came to its master after the epoch"),
                "{}",
                replica.log()
            );
        }
    }
    nodes[1].spawn();
    wait_until(
        "the destination, back, to own the slots that came back to it",
        Duration::from_secs(60),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &replica].iter().all(|n| {
                owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str())
                    && n.cluster_info("cluster_state") == "ok"
            })
        },
    );
    for written in [&before, &first, &between] {
        let absent = written.missing_on(&nodes[1]);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// The replica is stopped rather than cut off: a cut's claims, queued meanwhile, would
/// reach it when the cut heals and tell it the slots moved (that route is
/// `a_replica_cut_off_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others`);
/// stopped, it hears nothing, and what refuses the slots is the voters' check (`Away`).
#[test]
fn a_replica_stopped_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others() {
    replica_stopped_while_slots_leave_and_come_back(
        Moved::Imported,
        Voters::Checking,
        Standing::Elected,
        Away::Stopped,
    );
}

/// As the test before, the replica cut off rather than stopped: the claims
/// sent to it meanwhile reach it when the cut heals, and it takes the
/// slots' coming back to its master as a gain its stream has not
/// confirmed. It does not claim them, and is elected only for the others.
#[test]
fn a_replica_cut_off_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others() {
    replica_stopped_while_slots_leave_and_come_back(
        Moved::Imported,
        Voters::Checking,
        Standing::Elected,
        Away::Cut,
    );
}

/// The replica is stopped rather than cut off: a cut's claims, queued meanwhile, would
/// reach it when the cut heals and tell it the slots moved (that route is
/// `a_replica_cut_off_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others`);
/// stopped, it hears nothing, and what refuses the slots is the voters' check (`Away`).
#[test]
fn a_replica_stopped_while_its_masters_own_slots_leave_and_come_back_is_elected_only_for_the_others()
 {
    replica_stopped_while_slots_leave_and_come_back(
        Moved::Own,
        Voters::Checking,
        Standing::Elected,
        Away::Stopped,
    );
}

/// The replica is stopped rather than cut off: a cut's claims, queued meanwhile, would
/// reach it when the cut heals and tell it the slots moved (that route is
/// `a_replica_cut_off_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others`);
/// stopped, it hears nothing, and what refuses the slots is the voters' check (`Away`).
#[test]
fn a_voter_restarted_with_its_came_at_file_refuses_slots_that_came_after_the_claim() {
    replica_stopped_while_slots_leave_and_come_back(
        Moved::Imported,
        Voters::SourceSkipsThirdRestarted,
        Standing::Elected,
        Away::Stopped,
    );
}

/// The replica is stopped rather than cut off: a cut's claims, queued meanwhile, would
/// reach it when the cut heals and tell it the slots moved (that route is
/// `a_replica_cut_off_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others`);
/// stopped, it hears nothing, and what refuses the slots is the voters' check (`Away`).
#[test]
fn a_voter_restarted_without_its_came_at_file_refuses_a_claim_older_than_the_owners_epoch() {
    replica_stopped_while_slots_leave_and_come_back(
        Moved::Imported,
        Voters::SourceSkipsThirdRestartedWithoutFile,
        Standing::Elected,
        Away::Stopped,
    );
}

/// The replica is stopped rather than cut off: a cut's claims, queued meanwhile, would
/// reach it when the cut heals and tell it the slots moved (that route is
/// `a_replica_cut_off_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others`);
/// stopped, it hears nothing, and what refuses the slots is the voters' check (`Away`).
#[test]
fn a_voter_that_does_not_check_when_slots_came_is_outvoted_by_one_that_does() {
    replica_stopped_while_slots_leave_and_come_back(
        Moved::Imported,
        Voters::SourceSkips,
        Standing::Elected,
        Away::Stopped,
    );
}

/// The replica is stopped rather than cut off: a cut's claims, queued meanwhile, would
/// reach it when the cut heals and tell it the slots moved (that route is
/// `a_replica_cut_off_while_imported_slots_leave_and_come_back_is_elected_only_for_the_others`);
/// stopped, it hears nothing, and what refuses the slots is the voters' check (`Away`).
#[test]
fn a_forced_failover_is_refused_slots_that_came_after_the_claim() {
    replica_stopped_while_slots_leave_and_come_back(
        Moved::Imported,
        Voters::Checking,
        Standing::Force,
        Away::Stopped,
    );
}

/// The other half of a voter restarted without its `.came-at`: it takes
/// each slot to have come at its owner's config epoch, and a replica that
/// read its master's newest claim is elected with every slot of it. Three
/// masters; the third is restarted with its file moved aside; the second
/// fails; its replica, in step, is elected for all its slots.
#[test]
fn a_voter_restarted_without_its_came_at_file_elects_a_replica_that_read_the_newest_claim() {
    let (mut nodes, ranges) = form_cluster(3);
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let replica_id = replica.id();
    let (a, b) = ranges[1];
    let written = Written::on(&nodes[1], a..=b, "written", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    nodes[2].kill();
    let file = nodes[2].dir.join("nodes.conf.came-at");
    assert!(file.exists(), "no {}", file.display());
    std::fs::rename(&file, nodes[2].dir.join("came-at.aside")).unwrap();
    nodes[2].spawn();
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    nodes[1].kill();
    let live = [&nodes[0], &nodes[2], &replica];
    assert!(
        wait_until_or(Duration::from_secs(30), || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, a).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, b).as_deref() == Some(replica_id.as_str())
                })
        }),
        "the replica was not elected for every slot of its master\n{}",
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let absent = written.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} writes not on the owner",
        absent.len()
    );
}

/// A replica restarted after it read its master's newest claim, and before
/// the election: the epoch of that claim is written down with the slots it
/// does not hold (`<cluster-config-file>.not-held`), and it claims the
/// slots at it once back. Its master took slots over (an import) and its
/// epoch moved since the replica attached; the replica, with its AOF,
/// restarts while its master is killed, and is elected with every slot of
/// it and every acknowledged write.
#[test]
fn a_replica_restarted_before_the_election_claims_at_the_epoch_it_read() {
    let (mut nodes, ranges) = form_cluster(3);
    let mut replica = add_replica_with(
        &nodes,
        &nodes[1],
        &[
            "--cluster-replica-validity-factor",
            "0",
            "--appendonly",
            "yes",
        ],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (dst_id, replica_id) = (nodes[1].id(), replica.id());
    let before = Written::on(&nodes[0], 0..=100, "before", 100);
    import_until_taken(&nodes[1], 0, 100);
    wait_until(
        "the replica to hold the slots its master took",
        Duration::from_secs(20),
        || {
            owner_in_view_of(&replica, 50).as_deref() == Some(dst_id.as_str())
                && replica.cluster_info("cluster_slots_not_held") == "0"
        },
    );
    let after = Written::on(&nodes[1], 0..=100, "after", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    let conf = replica.dir.join("nodes.conf.not-held");
    let epoch = nodes[1].cluster_info("cluster_my_epoch");
    wait_until(
        "the replica to have written down the claim it read",
        Duration::from_secs(10),
        || {
            std::fs::read_to_string(&conf)
                .is_ok_and(|t| t.lines().any(|l| l == format!("confirmed {epoch}")))
        },
    );
    // Its AOF has the writes before it is stopped.
    std::thread::sleep(Duration::from_millis(1500));
    replica.kill();
    nodes[1].kill();
    replica.spawn();
    let live = [&nodes[0], &nodes[2], &replica];
    assert!(
        wait_until_or(Duration::from_secs(60), || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, 50).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, ranges[1].0).as_deref() == Some(replica_id.as_str())
                })
        }),
        "the restarted replica was not elected with every slot of its master\n{}",
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    );
    for written in [&before, &after] {
        let absent = written.missing_on(&replica);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// [`a_replica_that_has_not_heard_its_master_take_slots_counts_the_masters_that_own_slots`],
/// with the source left with no slots following the destination as a
/// replica: the destination answers its `TAKEOVER` late
/// (`KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS`), so its claim reaches the source
/// first. The destination's replica, which takes in none of the
/// destination's claims, still has the slots as the source's in its table
/// (`CLUSTER NODES` lists them on no line, the source being a replica now).
/// Once the destination and the source (its replica now) are stopped,
/// the masters it asks tell it the
/// destination's claims; it holds what arrived, takes them in, and is
/// elected with the imported slots and every acknowledged write.
#[test]
fn a_replica_that_has_not_heard_its_master_take_slots_is_elected_with_them_after_the_source_follows_its_master()
 {
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS", "3000")]);
    let (mut nodes, ranges) = form_cluster_of(vec![
        Node::start(&[]),
        dst,
        Node::start(&[]),
        Node::start(&[]),
    ]);
    let replica = add_replica_with_env(
        &nodes,
        &nodes[1],
        &[IGNORE_CLAIMS, ("KIVIDB_TEST_IGNORE_STREAM_CLAIMS", "1")],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 5);
    }
    assert!(
        replica
            .conn()
            .cmd(&["CONFIG", "SET", "cluster-replica-validity-factor", "0"])
            .is_ok()
    );
    let dst_id = nodes[1].id();
    std::fs::write(replica.dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    let (a, b) = ranges[3];
    let before = Written::on(&nodes[3], a..=b, "before", 100);
    import_until_taken(&nodes[1], a, b);
    wait_until(
        "the source, left with no slots, to follow the destination",
        Duration::from_secs(30),
        || !nodes[3].is_master() && nodes[3].my_row()[3] == dst_id,
    );
    wait_until(
        "the other masters to hear of the new owner",
        Duration::from_secs(20),
        || {
            [&nodes[0], &nodes[2]]
                .iter()
                .all(|n| owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str()))
        },
    );
    let src_id = nodes[3].id();
    wait_until(
        "the destination's replica to know the source as a replica",
        Duration::from_secs(20),
        || row_of(&replica, &src_id).is_some_and(|row| row[2].contains("slave")),
    );
    for _ in 0..10 {
        assert_eq!(owner_in_view_of(&replica, a), None);
        std::thread::sleep(Duration::from_millis(100));
    }
    let after = Written::on(&nodes[1], a..=b, "after", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "2", "5000"]).int(), 2);
    // The source, a replica of the destination now, is stopped too: the
    // replica that stands is the one whose table has the slots as the
    // source's.
    nodes[3].kill();
    nodes[1].kill();
    let replica_id = replica.id();
    let live = [&nodes[0], &nodes[2], &replica];
    let logs = || -> String {
        live.iter()
            .map(|n| {
                format!(
                    "==== node {}
{}",
                    n.port,
                    n.log()
                )
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            )
    };
    assert!(
        wait_until_or(Duration::from_secs(30), || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, a).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, ranges[1].0).as_deref() == Some(replica_id.as_str())
                })
        }),
        "the replica was not elected with both sets of slots in 30 s
{}",
        logs()
    );
    let absent = after.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} acknowledged writes not on the owner",
        absent.len()
    );
    let absent = before.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} imported keys not on the owner",
        absent.len()
    );
}

/// Restart every master but `except` with its `<cluster-config-file>.came-at`
/// moved aside (each then takes a slot to have come at its owner's config
/// epoch), and wait
/// for the cluster (`all`, `known` nodes) to be whole again.
fn restart_without_came_at(nodes: &mut [Node], except: usize) {
    for (i, node) in nodes.iter_mut().enumerate() {
        if i == except {
            continue;
        }
        node.kill();
        let file = node.dir.join("nodes.conf.came-at");
        if file.exists() {
            std::fs::rename(&file, node.dir.join("came-at.aside")).unwrap();
        }
        node.spawn();
    }
}

/// A replica in step with its master D holds every acknowledged write of
/// it, and is elected for every slot of D, when every other master has
/// started again without its `.came-at` (each takes a slot to have come at
/// its owner's config epoch) and D's config epoch then moves (`moves`: a
/// collision, `CLUSTER BUMPEPOCH`, or not at all): every change of D's
/// epoch reaches the replica in its stream (`TAKEN`), and it claims at it.
fn replica_in_step_after_the_voters_started_without_their_came_at(moves: Option<EpochMoves>) {
    let env = [BUS_CONTROL];
    let started: Vec<Node> = (0..4).map(|_| Node::start_with_env(&[], &env)).collect();
    let (mut nodes, ranges) = form_cluster_of(started);
    let mut by_id: Vec<usize> = (0..nodes.len()).collect();
    by_id.sort_by_cached_key(|&i| nodes[i].id());
    let (d, y, x) = (by_id[0], by_id[1], by_id[3]);
    let replica = add_replica_with(
        &nodes,
        &nodes[d],
        &["--cluster-replica-validity-factor", "0"],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let replica_id = replica.id();
    let (a, b) = ranges[d];
    let written = Written::on(&nodes[d], a..=b, "written", 100);
    assert_eq!(nodes[d].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    restart_without_came_at(&mut nodes, d);
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    if let Some(moves) = moves {
        // A master between them holds the highest epoch, known to all: D's
        // bump below takes a new one.
        wait_until(
            "a master to hold the highest epoch, known to all",
            Duration::from_secs(30),
            || {
                let r = nodes[y].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
                assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
                let highest = nodes[y].cluster_info("cluster_my_epoch");
                std::thread::sleep(Duration::from_millis(1500));
                nodes
                    .iter()
                    .chain(std::iter::once(&replica))
                    .all(|n| n.cluster_info("cluster_current_epoch") == highest)
            },
        );
        if moves == EpochMoves::Collision {
            set_bus(&nodes[x], "stall");
            wait_until(
                "the colliding master's bus to be held",
                Duration::from_secs(10),
                || nodes[x].log().contains("(test) the bus is stalled"),
            );
        }
        let r = nodes[d].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
        let bumped: u64 = r
            .strip_prefix("BUMPED ")
            .unwrap_or_else(|| panic!("{r}"))
            .parse()
            .unwrap();
        if moves == EpochMoves::Collision {
            // It takes the same epoch without hearing of D's; on the
            // collision D, of the lower id, moves.
            let r = nodes[x].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert_eq!(r, format!("BUMPED {bumped}"));
            set_bus(&nodes[x], "run");
            wait_until(
                "D to move on the collision",
                Duration::from_secs(20),
                || nodes[d].cluster_info("cluster_my_epoch") != bumped.to_string(),
            );
        }
        let epoch = nodes[d].cluster_info("cluster_my_epoch");
        let dst_id = nodes[d].id();
        wait_until(
            "every master to know D's epoch",
            Duration::from_secs(20),
            || {
                (0..nodes.len())
                    .filter(|&i| i != d)
                    .all(|i| row_of(&nodes[i], &dst_id).is_some_and(|row| row[6] == epoch))
            },
        );
        let conf = replica.dir.join("nodes.conf.not-held");
        wait_until(
            "the replica to hold D's slots as of its new epoch",
            Duration::from_secs(10),
            || {
                std::fs::read_to_string(&conf)
                    .is_ok_and(|t| t.lines().any(|l| l == format!("confirmed {epoch}")))
            },
        );
    }
    nodes[d].kill();
    let live: Vec<&Node> = (0..nodes.len())
        .filter(|&i| i != d)
        .map(|i| &nodes[i])
        .chain(std::iter::once(&replica))
        .collect();
    assert!(
        wait_until_or(Duration::from_secs(60), || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, a).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, b).as_deref() == Some(replica_id.as_str())
                })
        }),
        "the replica in step is to be elected for every slot of its master\n{}",
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let absent = written.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} writes not on the owner",
        absent.len()
    );
}

#[test]
fn a_replica_in_step_is_elected_for_every_slot_after_every_voter_started_without_its_came_at_file()
{
    replica_in_step_after_the_voters_started_without_their_came_at(None);
}

#[test]
fn a_replica_in_step_is_elected_for_every_slot_after_a_collision_moved_its_masters_epoch_past_the_voters_history()
 {
    replica_in_step_after_the_voters_started_without_their_came_at(Some(EpochMoves::Collision));
}

#[test]
fn a_replica_in_step_is_elected_for_every_slot_after_bumpepoch_moved_its_masters_epoch_past_the_voters_history()
 {
    replica_in_step_after_the_voters_started_without_their_came_at(Some(EpochMoves::BumpEpoch));
}

/// Three masters formed as `redis-cli --cluster create` forms them
/// ([`form_cluster_as_redis_cli_does`]), a replica of the first attached
/// after (`MEET`, `REPLICATE`), and a key of the first master's that the
/// replica has. No slot moves after: the first master's slots came to it at
/// the epoch `SET-CONFIG-EPOCH` gave it, as the other masters heard them,
/// and its replica holds them at that epoch (the master's claim at it,
/// sent ahead of the full sync's dataset).
fn redis_cli_cluster_with_a_replica() -> (Vec<Node>, (u16, u16), Node, String) {
    let (nodes, ranges) = form_cluster_as_redis_cli_does(3);
    let replica = add_replica(&nodes, &nodes[0]);
    let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
    wait_cluster_ok(&all, all.len());
    let key = key_in(ranges[0].0..=ranges[0].1, "formed");
    assert!(nodes[0].conn().cmd(&["SET", &key, "v"]).is_ok());
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    (nodes, ranges[0], replica, key)
}

/// In a cluster formed as `redis-cli --cluster create` forms one, a master
/// that dies with no slot moved since is replaced by its replica: the other
/// masters vote for it for every slot of its master (each slot came to the
/// master at the epoch the replica claims it at), and the cluster serves
/// them all again.
#[test]
fn a_replica_is_elected_when_its_master_dies_in_a_cluster_formed_as_redis_cli_does() {
    let (mut nodes, (a, b), replica, key) = redis_cli_cluster_with_a_replica();
    let replica_id = replica.id();
    nodes[0].kill();
    let live = [&nodes[1], &nodes[2], &replica];
    assert!(
        wait_until_or(Duration::from_secs(30), || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, a).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, b).as_deref() == Some(replica_id.as_str())
                        && n.cluster_info("cluster_state") == "ok"
                })
        }),
        "the replica is to be elected for every slot of its master, and the cluster to be up\n{}",
        all_logs(&live)
    );
    for n in &live[..2] {
        assert!(
            !n.log().contains("Not voting"),
            "a master refused its vote\n{}",
            all_logs(&live)
        );
    }
    let got = cmd_when_serving(&mut replica.conn(), &["GET", &key]);
    assert_eq!(got, Resp::Bulk(b"v".to_vec()));
}

/// In a cluster formed as `redis-cli --cluster create` forms one, with no
/// slot moved since, `CLUSTER FAILOVER` on a replica completes: the replica
/// takes every slot of its master, the master follows it, and the replica
/// serves writes.
#[test]
fn a_manual_failover_completes_in_a_cluster_formed_as_redis_cli_does() {
    let (nodes, (a, b), replica, key) = redis_cli_cluster_with_a_replica();
    let replica_id = replica.id();
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let all = [&nodes[0], &nodes[1], &nodes[2], &replica];
    assert!(
        wait_until_or(Duration::from_secs(20), || {
            replica.is_master()
                && !nodes[0].is_master()
                && nodes[0].my_row()[3] == replica_id
                && all.iter().all(|n| {
                    owner_in_view_of(n, a).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, b).as_deref() == Some(replica_id.as_str())
                        && n.cluster_info("cluster_state") == "ok"
                })
        }),
        "the manual failover is to complete\n{}",
        all_logs(&all)
    );
    assert_eq!(
        replica.conn().cmd(&["GET", &key]),
        Resp::Bulk(b"v".to_vec())
    );
    assert!(replica.conn().cmd(&["SET", &key, "w"]).is_ok());
}

/// One master asked for its vote takes the master's slots to have come
/// later than they did (it started without its `.came-at` after the
/// master's epoch moved), the others know when they came: the replica,
/// which holds every acknowledged write of its master but did not read the
/// claim at the master's newest epoch (its stream held back by the test hook
/// before `CLUSTER BUMPEPOCH` on the master), is
/// refused its slots by that one and keeps them, as the others are a
/// quorum: it is elected for every slot of its master. Five masters.
#[test]
fn a_replica_keeps_its_slots_when_one_voter_takes_them_to_have_come_later() {
    let dst = Node::start_with_env(&[], &[STREAM_STALL, BUS_CONTROL]);
    let (mut nodes, ranges) = form_cluster_of(vec![
        Node::start(&[]),
        dst,
        Node::start(&[]),
        Node::start(&[]),
        Node::start(&[]),
    ]);
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (dst_id, replica_id) = (nodes[1].id(), replica.id());
    let (a, b) = ranges[1];
    let written = Written::on(&nodes[1], a..=b, "written", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    // Another master above D, so that D's bump takes a new epoch.
    wait_until(
        "another master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[2].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[2].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
        },
    );
    // The replica does not read the claim at D's new epoch.
    std::fs::write(nodes[1].dir.join(STREAM_STALL.1), "").unwrap();
    let r = nodes[1].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    let bumped = r
        .strip_prefix("BUMPED ")
        .unwrap_or_else(|| panic!("{r}"))
        .to_string();
    wait_until(
        "every master to know D's new epoch",
        Duration::from_secs(20),
        || {
            [0, 2, 3, 4]
                .iter()
                .all(|&i| row_of(&nodes[i], &dst_id).is_some_and(|row| row[6] == bumped))
        },
    );
    // One master starts again without its file: it takes D's slots to have
    // come at D's new epoch. It does not hear D's own claim at that epoch,
    // which would settle when they came: D says nothing from here on.
    set_bus(&nodes[1], "mute");
    std::thread::sleep(Duration::from_millis(300));
    nodes[0].kill();
    let file = nodes[0].dir.join("nodes.conf.came-at");
    assert!(file.exists(), "no {}", file.display());
    std::fs::rename(&file, nodes[0].dir.join("came-at.aside")).unwrap();
    nodes[0].spawn();
    nodes[1].kill();
    let live = [&nodes[0], &nodes[2], &nodes[3], &nodes[4], &replica];
    assert!(
        wait_until_or(Duration::from_secs(60), || {
            replica.is_master()
                && live.iter().all(|n| {
                    owner_in_view_of(n, a).as_deref() == Some(replica_id.as_str())
                        && owner_in_view_of(n, b).as_deref() == Some(replica_id.as_str())
                })
        }),
        "the replica is to be elected for every slot of its master\n{}",
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let absent = written.missing_on(&replica);
    assert!(
        absent.is_empty(),
        "{} writes not on the owner",
        absent.len()
    );
}

/// A slot handed from the source S to the destination D is noted at S
/// above S's own epoch until D's claim of it comes, and the note is written
/// down and read back as such. Here D's claims never reach S (S takes in
/// none of them, `KIVIDB_TEST_IGNORE_CLAIMS`), S is restarted after the
/// handover, and the third master was held apart (its bus held) for the
/// whole time the slots were away: it still has them as D's from before.
/// D's replica, stopped after it read D's claim of the slots and before they
/// went to S, is started again once D fails, and claims them at that old
/// epoch. S refuses them for when they came; the third master, which knows
/// nothing of their trip, would grant them, but alone it is no quorum: the
/// replica is elected only for D's other slots. D, back, owns the slots
/// with every write, S's included.
#[test]
fn a_source_restarted_after_a_handover_refuses_a_replica_that_claims_the_slots_at_an_older_epoch() {
    let (mut nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(&[], &[IGNORE_CLAIMS]),
        Node::start(&["--appendonly", "yes"]),
        Node::start_with_env(&[], &[BUS_CONTROL]),
    ]);
    let mut replica = add_replica_with(
        &nodes,
        &nodes[1],
        &[
            "--cluster-replica-validity-factor",
            "0",
            "--appendonly",
            "yes",
        ],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    for n in &nodes[..2] {
        assert!(
            n.conn()
                .cmd(&["CONFIG", "SET", "cluster-require-full-coverage", "no"])
                .is_ok()
        );
    }
    let (dst_id, replica_id) = (nodes[1].id(), replica.id());
    let (a, b) = (ranges[1].0, ranges[1].0 + 100);
    let own = ranges[1].1;
    let first = Written::on(&nodes[1], a..=b, "first", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    // Its AOF has the writes before it is stopped.
    std::thread::sleep(Duration::from_millis(1500));
    replica.kill();
    set_bus(&nodes[2], "stall");
    wait_until(
        "the third master's bus to be held",
        Duration::from_secs(10),
        || nodes[2].log().contains("(test) the bus is stalled"),
    );
    // To S, written there, and back to D, whose claims S does not take in.
    import_until_taken(&nodes[0], a, b);
    let between = Written::on(&nodes[0], a..=b, "between", 100);
    std::fs::write(nodes[0].dir.join(IGNORE_CLAIMS.1), &dst_id).unwrap();
    import_until_taken(&nodes[1], a, b);
    wait_until(
        "S to have handed the slots to D",
        Duration::from_secs(20),
        || owner_in_view_of(&nodes[0], a).as_deref() == Some(dst_id.as_str()),
    );
    // S restarted: what it noted of the slots is read back.
    nodes[0].kill();
    nodes[0].spawn();
    nodes[1].kill();
    set_bus(&nodes[2], "run");
    replica.spawn();
    let live = [&nodes[0], &nodes[2], &replica];
    let logs = || -> String {
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        wait_until_or(Duration::from_secs(90), || {
            replica.is_master()
                && owner_in_view_of(&nodes[0], own).as_deref() == Some(replica_id.as_str())
        }),
        "the replica is to be elected for D's other slots\n{}",
        logs()
    );
    for _ in 0..20 {
        for n in live {
            assert_ne!(
                owner_in_view_of(n, a).as_deref(),
                Some(replica_id.as_str()),
                "slots that came to the master after the claim the replica read stay with the master\n{}",
                logs()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::write(nodes[0].dir.join(IGNORE_CLAIMS.1), "").unwrap();
    nodes[1].spawn();
    wait_until(
        "D, back, to own the slots that came back to it",
        Duration::from_secs(60),
        || {
            [&nodes[0], &nodes[1], &nodes[2], &replica]
                .iter()
                .all(|n| owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str()))
        },
    );
    for written in [&first, &between] {
        let absent = written.missing_on(&nodes[1]);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// A master that knows a slot came back refuses it decisively, whatever
/// the others grant. Five masters: slots of D's go to the source S, take
/// writes there, and come back to D; the three other masters take in none
/// of S's claims (`KIVIDB_TEST_IGNORE_CLAIMS`, as a master does that heard
/// D's epoch pass S's first), so they still have the slots as D's from
/// before, and D's claim of them changes nothing there. D's replica, stopped
/// after it read D's claim from before, is started again once D fails, and
/// claims them at that older epoch. S refuses them for when they came; the
/// replica gives them up at that refusal and is elected for D's other slots
/// only, with the votes of the others. D, back, owns the slots with every
/// write, S's included.
#[test]
fn a_refusal_from_a_master_that_saw_the_slots_come_back_gives_them_up_whatever_the_others_grant() {
    let (mut nodes, ranges) = form_cluster_of(vec![
        Node::start(&[]),
        Node::start(&["--appendonly", "yes"]),
        Node::start_with_env(&[], &[IGNORE_CLAIMS]),
        Node::start_with_env(&[], &[IGNORE_CLAIMS]),
        Node::start_with_env(&[], &[IGNORE_CLAIMS]),
    ]);
    let mut replica = add_replica_with(
        &nodes,
        &nodes[1],
        &[
            "--cluster-replica-validity-factor",
            "0",
            "--appendonly",
            "yes",
        ],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (src_id, dst_id, replica_id) = (nodes[0].id(), nodes[1].id(), replica.id());
    let (a, b) = (ranges[1].0, ranges[1].0 + 100);
    let own = ranges[1].1;
    let first = Written::on(&nodes[1], a..=b, "first", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    // Its AOF has the writes before it is stopped.
    std::thread::sleep(Duration::from_millis(1500));
    replica.kill();
    for node in &nodes[2..] {
        std::fs::write(node.dir.join(IGNORE_CLAIMS.1), &src_id).unwrap();
    }
    import_until_taken(&nodes[0], a, b);
    let between = Written::on(&nodes[0], a..=b, "between", 100);
    import_until_taken(&nodes[1], a, b);
    wait_until(
        "S to have the slots as D's again",
        Duration::from_secs(20),
        || owner_in_view_of(&nodes[0], a).as_deref() == Some(dst_id.as_str()),
    );
    for node in &nodes[2..] {
        assert_eq!(owner_in_view_of(node, a).as_deref(), Some(dst_id.as_str()));
    }
    nodes[1].kill();
    replica.spawn();
    let live = [&nodes[0], &nodes[2], &nodes[3], &nodes[4], &replica];
    let logs = || -> String {
        live.iter()
            .map(|n| format!("==== node {}\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        wait_until_or(Duration::from_secs(90), || {
            replica.is_master()
                && owner_in_view_of(&nodes[0], own).as_deref() == Some(replica_id.as_str())
        }),
        "the replica is to be elected for D's other slots\n{}",
        logs()
    );
    for _ in 0..20 {
        for n in live {
            assert_ne!(
                owner_in_view_of(n, a).as_deref(),
                Some(replica_id.as_str()),
                "slots that came to the master after the claim the replica read stay with the master\n{}",
                logs()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for node in &nodes[2..] {
        std::fs::write(node.dir.join(IGNORE_CLAIMS.1), "").unwrap();
    }
    nodes[1].spawn();
    wait_until(
        "D, back, to own the slots that came back to it",
        Duration::from_secs(60),
        || {
            nodes
                .iter()
                .all(|n| owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str()))
        },
    );
    for written in [&first, &between] {
        let absent = written.missing_on(&nodes[1]);
        assert!(absent.is_empty(), "{} keys not on the owner", absent.len());
    }
}

/// Refusals from a master that takes the slots to have come at their
/// owner's epoch are counted against the masters that can still vote: those
/// not marked failing or failed. Five masters; D's replica, its stream held
/// back before `CLUSTER BUMPEPOCH` on D, did not read D's claim at its new
/// epoch; one master starts again without its `.came-at` (it takes D's slots
/// to have come at that epoch), and another is stopped. D fails: that one
/// master's refusals leave the replica too few masters for a quorum, and it
/// gives D's slots up at once, without being elected for any. D, back, owns
/// them with every write.
#[test]
fn a_replica_gives_up_slots_that_refusals_leave_no_quorum_for_among_the_masters_up() {
    let dst = Node::start_with_env(&["--appendonly", "yes"], &[STREAM_STALL]);
    let (mut nodes, ranges) = form_cluster_of(vec![
        Node::start(&[]),
        dst,
        Node::start(&[]),
        Node::start(&[]),
        Node::start(&[]),
    ]);
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--cluster-replica-validity-factor", "0"],
        &[],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    let (dst_id, down_id) = (nodes[1].id(), nodes[4].id());
    let (a, b) = ranges[1];
    let written = Written::on(&nodes[1], a..=b, "written", 100);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    wait_until(
        "another master to hold the highest epoch, known to all",
        Duration::from_secs(30),
        || {
            let r = nodes[2].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
            assert!(r.starts_with("BUMPED") || r.starts_with("STILL"), "{r}");
            let highest = nodes[2].cluster_info("cluster_my_epoch");
            std::thread::sleep(Duration::from_millis(1500));
            nodes
                .iter()
                .all(|n| n.cluster_info("cluster_current_epoch") == highest)
        },
    );
    std::fs::write(nodes[1].dir.join(STREAM_STALL.1), "").unwrap();
    let r = nodes[1].conn().cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    let bumped = r
        .strip_prefix("BUMPED ")
        .unwrap_or_else(|| panic!("{r}"))
        .to_string();
    wait_until(
        "every master to know D's new epoch",
        Duration::from_secs(20),
        || {
            [0, 2, 3, 4]
                .iter()
                .all(|&i| row_of(&nodes[i], &dst_id).is_some_and(|row| row[6] == bumped))
        },
    );
    nodes[0].kill();
    let file = nodes[0].dir.join("nodes.conf.came-at");
    assert!(file.exists(), "no {}", file.display());
    std::fs::rename(&file, nodes[0].dir.join("came-at.aside")).unwrap();
    nodes[0].spawn();
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, all.len());
    }
    nodes[4].kill();
    wait_until(
        "the replica to have the stopped master as failing",
        Duration::from_secs(30),
        || row_of(&replica, &down_id).is_some_and(|row| row[2].contains("fail")),
    );
    nodes[1].kill();
    let given_up = format!("{a}-{b} given up");
    assert!(
        wait_until_or(Duration::from_secs(60), || replica
            .log()
            .contains(&given_up)),
        "the replica is to give D's slots up\n{}",
        replica.log()
    );
    for _ in 0..30 {
        assert!(
            !replica.is_master(),
            "no slot is left for the replica to be elected for\n{}",
            replica.log()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    nodes[4].spawn();
    nodes[1].spawn();
    wait_until("D, back, to own its slots", Duration::from_secs(60), || {
        nodes
            .iter()
            .all(|n| owner_in_view_of(n, a).as_deref() == Some(dst_id.as_str()))
    });
    let absent = written.missing_on(&nodes[1]);
    assert!(
        absent.is_empty(),
        "{} writes not on the owner",
        absent.len()
    );
}

/// A source killed while it waited to know whether the destination took
/// the slots over holds writes after its restart until it knows (#743).
/// The destination took them, and neither its answer nor its claim went
/// out for 8 s (`KIVIDB_TEST_TAKEOVER_LOST_MS`). The restarted source owns
/// them in its nodes.conf; it asks the destination before it takes writes,
/// and a write sent meanwhile is redirected to it, or, if acknowledged, is
/// on the slots' owner once they settle.
#[test]
fn a_source_restarted_during_a_handover_holds_writes_until_it_knows_where_the_slots_went() {
    let src = Node::start(&["--appendonly", "yes"]);
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_LOST_MS", "8000")]);
    let (mut nodes, _) = form_cluster_of(vec![src, dst]);
    assert!(
        nodes[0]
            .conn()
            .cmd(&[
                "CONFIG",
                "SET",
                "cluster-slot-migration-write-pause-timeout",
                "60000"
            ])
            .is_ok()
    );
    let before = Written::on(&nodes[0], 0..=100, "before", 100);
    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the destination to take the slots over",
        Duration::from_secs(30),
        || {
            nodes[1]
                .log()
                .contains("TAKEOVER's reply and claim are held back")
        },
    );
    let lost_at = Instant::now();
    nodes[0].kill();
    let recorded = std::fs::read_to_string(nodes[0].dir.join("nodes.conf.handovers"))
        .is_ok_and(|t| t.contains(&task_id));
    eprintln!("the handover under way is recorded: {recorded}");
    nodes[0].spawn();
    let key = key_in(0..=100, "written-after-restart");
    let port = nodes[0].port;
    let set = {
        let key = key.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            cmd_when_serving(&mut c, &["SET", &key, "v"])
        })
    };
    let reply = set.join().unwrap();
    eprintln!(
        "answered {reply:?}, {:?} after the takeover",
        lost_at.elapsed()
    );
    // Whatever it was answered, once the slots have settled an acknowledged
    // write is on their owner.
    let dst_id = nodes[1].id();
    wait_until(
        "both to agree the destination owns the slots",
        Duration::from_secs(30),
        || {
            nodes
                .iter()
                .all(|n| owner_in_view_of(n, 50).as_deref() == Some(dst_id.as_str()))
        },
    );
    if reply.is_ok() {
        let got = nodes[1].conn().cmd(&["GET", &key]);
        assert!(
            matches!(&got, Resp::Bulk(v) if v == b"v"),
            "a write acknowledged by the restarted source is lost: its owner answers {got:?}"
        );
    } else {
        assert!(
            reply.err().is_some_and(|e| e.starts_with("MOVED")),
            "{reply:?}"
        );
    }
    assert!(before.missing_on(&nodes[1]).is_empty());
    wait_until(
        "the record of the settled handover to go",
        Duration::from_secs(10),
        || !nodes[0].dir.join("nodes.conf.handovers").exists(),
    );
}

/// Manual and automatic failovers in a cluster with a master of 1.2
/// (`KIVIDB_1_2_BIN`): that master is asked as before (a manual one with
/// five fields, `force`), the others with the claims; the replica is
/// elected every time (#742).
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn failovers_beside_a_1_2_master_are_won() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let old = [("KIVIDB_TEST_NODE_BIN", bin.as_str())];
    let started = vec![
        Node::start(&[]),
        Node::start(&[]),
        Node::start_with_env(&[], &old),
    ];
    let (mut nodes, ranges) = form_cluster_of(started);
    let version = nodes[2].conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    let replica = add_replica(&nodes, &nodes[0]);
    let replica2 = add_replica(&nodes, &nodes[1]);
    {
        let all: Vec<&Node> = nodes.iter().chain([&replica, &replica2]).collect();
        wait_cluster_ok(&all, 5);
    }
    let kept = Written::on(&nodes[0], ranges[0].0..=ranges[0].1, "kept", 100);
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    for mode in [None, Some("FORCE")] {
        let candidate = if replica.is_master() {
            &nodes[0]
        } else {
            &replica
        };
        let mut args = vec!["CLUSTER", "FAILOVER"];
        args.extend(mode);
        let reply = candidate.conn().cmd(&args);
        assert!(reply.is_ok(), "{reply:?}");
        wait_until("the replica to take over", Duration::from_secs(30), || {
            candidate.is_master()
        });
        let id = candidate.id();
        for n in nodes.iter().chain([&replica, &replica2]) {
            wait_until("the new owner to be known", Duration::from_secs(20), || {
                owner_in_view_of(n, ranges[0].0).as_deref() == Some(id.as_str())
            });
        }
        // The next one, past the grace that follows a failover.
        std::thread::sleep(Duration::from_secs(4));
    }
    let owner = if replica.is_master() {
        &replica
    } else {
        &nodes[0]
    };
    assert!(kept.missing_on(owner).is_empty());
    nodes[1].kill();
    wait_until(
        "the second replica to be elected",
        Duration::from_secs(60),
        || replica2.is_master(),
    );
}

/// A write routed here before an atomic slot migration handed its slot
/// over, and held up before the write gate until the handoff had let writes
/// go again, is sent on with `-MOVED`. It used to run here, on a slot the
/// destination owned: deleted with the slot's keys, or left behind them
/// (#331). It waits at the failpoint `routed` (`KIVIDB_TEST_STALL_KEYS`).
#[test]
fn a_write_routed_before_a_slot_handoff_is_sent_on_not_run_here() {
    let key = key_in(0..=1000, "handoff");
    let other = key_in(0..=1000, "unheld");
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let (nodes, _) = form_cluster_of(vec![Node::start_with_env(&[], &env), Node::start(&[])]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let slot = slot_of(&key).to_string();
    let set = commands_in_background(src.port, &[&["SET", &key, "5"]]);
    std::fs::remove_file(routed_and_held(src, 1)).unwrap();
    assert!(set.join().unwrap().is_ok());

    let incr = commands_in_background(src.port, &[&["INCR", &key]]);
    let held = routed_and_held(src, 2);
    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    wait_import_completed(dst, &task_id);
    wait_until(
        "the source to hand the slots over and drop their keys",
        Duration::from_secs(30),
        || {
            src.conn()
                .cmd(&["GET", &other])
                .err()
                .is_some_and(|e| e.starts_with("MOVED"))
                && src.conn().cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int() == 0
        },
    );
    std::fs::remove_file(held).unwrap();
    let reply = incr.join().unwrap();
    let moved = format!("MOVED {slot} 127.0.0.1:{}", dst.port);
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&moved)),
        "the write is sent on: {reply:?}"
    );
    assert_eq!(
        src.conn().cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        0
    );
    assert_eq!(dst.conn().cmd(&["GET", &key]).text(), "5");
}

/// A transaction that got past the pause before an atomic slot migration's
/// handoff set it, and reaches its gates while the handoff holds writes, is
/// refused with `TRYAGAIN`. It used to run: its commands, run inside it,
/// do not look at the pause, and what it wrote missed what the handoff
/// sent, and was deleted with the slot's keys here.
#[test]
fn a_transaction_that_reaches_its_gates_during_a_slot_handoff_is_refused() {
    let reply = exec_reaching_its_gates_during_a_slot_handoff(|key| vec![vec!["INCR", key]]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("TRYAGAIN")),
        "the transaction is refused: {reply:?}"
    );
}

/// A transaction waiting, off its thread, for a script running beside
/// others (#882), while an atomic slot migration takes its keys' slot: it
/// runs whole here before the handoff, or is sent on whole, and the
/// destination has its two keys equal either way. The script is held 800 ms
/// on a tag of a slot that stays (`KIVIDB_TEST_SCRIPT_STALL_MS`), and the
/// destination's `TAKEOVER` waits 1.5 s, so the handoff holds writes
/// while the transaction is dispatched again.
#[cfg(feature = "lua")]
#[test]
fn a_transaction_waiting_for_a_script_during_a_slot_handoff_runs_whole_or_not_at_all() {
    let (nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(&[], &[("KIVIDB_TEST_SCRIPT_STALL_MS", "800")]),
        Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_DELAY_MS", "1500")]),
    ]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "10000",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let moving = key_in(0..=1000, "exec");
    let (a, b) = (format!("{{{moving}}}:a"), format!("{{{moving}}}:b"));
    let staying = key_in(1001..=ranges[0].1, "script");
    let held = format!("{{{staying}}}:k");
    let mut c = src.conn();
    assert!(c.cmd(&["SET", &a, "5"]).is_ok());
    assert!(c.cmd(&["SET", &b, "5"]).is_ok());
    let sha = c
        .cmd(&[
            "SCRIPT",
            "LOAD",
            "redis.call('SET', KEYS[1], ARGV[1]) redis.call('ECHO', ARGV[2]) return 1",
        ])
        .text();
    for _ in 0..3 {
        assert_eq!(
            c.cmd(&["EVALSHA", &sha, "1", &held, "warm", "no-stall"])
                .int(),
            1
        );
    }
    let script = commands_in_background(
        src.port,
        &[&["EVALSHA", &sha, "1", &held, "held", "script-stall:1"]],
    );
    let stall = src.dir.join("script-stall.held");
    wait_until("the script to be held", Duration::from_secs(10), || {
        stall.exists()
    });
    let exec = commands_in_background(
        src.port,
        &[&["MULTI"], &["SET", &a, "6"], &["SET", &b, "6"], &["EXEC"]],
    );
    std::thread::sleep(Duration::from_millis(100));
    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert!(
        stall.exists(),
        "the script was not held while the import began"
    );
    assert_eq!(script.join().unwrap().int(), 1);
    let reply = exec.join().unwrap();
    wait_import_completed(dst, &task_id);
    let mut d = dst.conn();
    let (got_a, got_b) = (d.cmd(&["GET", &a]).text(), d.cmd(&["GET", &b]).text());
    match reply.err() {
        None => {
            assert_eq!(reply.array().len(), 2, "{reply:?}");
            assert_eq!((got_a.as_str(), got_b.as_str()), ("6", "6"));
        }
        Some(e) => {
            assert!(
                e.starts_with("MOVED") || e.starts_with("ASK") || e.starts_with("TRYAGAIN"),
                "{e}"
            );
            assert_eq!((got_a.as_str(), got_b.as_str()), ("5", "5"));
        }
    }
}

/// A script that reaches its gates while an atomic slot migration's
/// handoff holds writes waits the handoff out outside its gates (#340):
/// connections of the other threads keep getting replies. It used to wait
/// holding the command gate alone (it runs alone on its first run), and
/// every other command on the node waited with it, until the handoff ended.
/// It is then dispatched again from the top, sent on, and its key is the
/// destination's, unchanged.
#[cfg(feature = "lua")]
#[test]
fn a_script_waiting_out_a_slot_handoff_holds_back_no_other_replies() {
    for model in io_models() {
        let (slowest, waiting) = script_waiting_out_a_slot_handoff_on(model, false);
        eprintln!("{model}: slowest probe while the script waited: {slowest:?}");
        assert!(
            waiting || slowest >= Duration::from_millis(200),
            "{model}: the script did not wait"
        );
        assert!(
            slowest < Duration::from_millis(200),
            "{model}: a probe waited {slowest:?} while the script waited out the handoff"
        );
    }
}

/// The same for a script seen to be quick, which runs alone in a run of the
/// thread that has the turn (`command_gate::for_a_run`, #880): the gate the
/// run keeps closed between scripts is open while it is held before its
/// gates and while it waits the handoff out.
#[cfg(feature = "lua")]
#[test]
fn a_quick_script_waiting_out_a_slot_handoff_holds_back_no_other_replies() {
    for model in io_models() {
        let (slowest, waiting) = script_waiting_out_a_slot_handoff_on(model, true);
        eprintln!("{model}: slowest probe while the quick script waited: {slowest:?}");
        assert!(
            waiting || slowest >= Duration::from_millis(200),
            "{model}: the script did not wait"
        );
        assert!(
            slowest < Duration::from_millis(200),
            "{model}: a probe waited {slowest:?} while the script waited out the handoff"
        );
    }
}

/// [`a_script_waiting_out_a_slot_handoff_holds_back_no_other_replies`] on
/// `model`, of a script seen to be `quick` first or not: the longest a probe of another thread waited for a `GET` while
/// the script waited the handoff out, and whether it was still waiting once
/// every probe had been answered. The import is held before writes are
/// paused (`handoff-pausing`), the script once it is routed (`routed`),
/// and the destination's `TAKEOVER` waits 3 s, so the handoff holds writes
/// when the script reaches its gates, and for long after.
#[cfg(feature = "lua")]
fn script_waiting_out_a_slot_handoff_on(model: &str, quick: bool) -> (Duration, bool) {
    let key = key_in(0..=1000, "handoff-script");
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed,handoff-pausing"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let args = ["--io-model", model, "--threads", "4"];
    let (nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(&args, &env),
        Node::start_with_env(&args, &[("KIVIDB_TEST_TAKEOVER_DELAY_MS", "3000")]),
    ]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "10000",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let set = commands_in_background(src.port, &[&["SET", &key, "5"]]);
    std::fs::remove_file(routed_and_held(src, 1)).unwrap();
    assert!(set.join().unwrap().is_ok());
    let staying = key_in(1001..=ranges[0].1, "probe");
    assert!(src.conn().cmd(&["SET", &staying, "p"]).is_ok());
    let body = "return redis.call('SET', KEYS[1], ARGV[1])";
    if quick {
        // Run on another key until it runs inline: seen to be quick.
        let mut c = src.conn();
        for _ in 0..4 {
            assert!(c.cmd(&["EVAL", body, "1", &staying, "p"]).is_ok());
        }
    }

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    let pausing = src.dir.join("failpoint.handoff-pausing.1");
    wait_until(
        "the handoff to be about to pause writes",
        Duration::from_secs(60),
        || pausing.exists(),
    );
    let script = patient_commands_in_background(
        src.port,
        Duration::from_secs(30),
        &[&["EVAL", body, "1", &key, "6"]],
    );
    let held = routed_and_held(src, 2);
    // Connections that answer while the script is held at `routed`: on
    // io_uring, not on its thread, which the hold and then the wait keep.
    let mut probes = answering_conns(src.port, 16);
    assert!(probes.len() >= 4, "only {} probes answered", probes.len());
    std::fs::remove_file(pausing).unwrap();
    wait_until(
        "the handoff to hold writes for the TAKEOVER",
        Duration::from_secs(60),
        || dst.log().contains("(test) TAKEOVER waits"),
    );
    std::fs::remove_file(held).unwrap();
    // The script reaches its gates, finds the handoff, and is sent out of
    // them to wait it out (logged in debug builds).
    wait_until(
        "the script to wait out the handoff outside its gates",
        Duration::from_secs(10),
        || src.log().contains("(test) EVAL waits outside its gates"),
    );
    let mut slowest = Duration::ZERO;
    for probe in &mut probes {
        probe
            .stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let asked = Instant::now();
        assert_eq!(probe.cmd(&["GET", &staying]).text(), "p");
        slowest = slowest.max(asked.elapsed());
    }
    // Measured while the script still waited, or the probes proved nothing.
    let waiting = !script.is_finished();

    let reply = script.join().unwrap();
    assert!(
        reply
            .err()
            .is_some_and(|e| e.starts_with("MOVED") || e.starts_with("ASK")),
        "{model}: the script after the handoff: {reply:?}"
    );
    wait_import_completed(dst, &task_id);
    assert_eq!(dst.conn().cmd(&["GET", &key]).text(), "5");
    (slowest, waiting)
}

/// A quick script on a hash tag, which runs beside other scripts, keeps
/// that leave when it waits out a handoff outside its gates and is
/// dispatched again (#340): the leave is one-shot
/// (`tag_locks::allow_next_script`), its first dispatch had used it up, and
/// it ran alone, holding every other command back for that run. The import
/// is canceled while the destination's `TAKEOVER` is held, so the slots
/// stay and the script runs here when it is dispatched again: counted
/// beside others both times, never alone for not being quick.
#[cfg(feature = "lua")]
#[test]
fn a_quick_tagged_script_dispatched_again_after_a_handoff_runs_beside_others() {
    let key = format!("{{{}}}:k", key_in(0..=1000, "handoff-tag"));
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed,handoff-pausing"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    // Tokio: on io_uring the destination's held `TAKEOVER` blocks its
    // worker, and the `CANCEL` below could land behind it. The test is
    // about the leave, not the loop.
    let tokio = ["--io-model", "tokio"];
    let (nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(&tokio, &env),
        Node::start_with_env(&tokio, &[("KIVIDB_TEST_TAKEOVER_DELAY_MS", "3000")]),
    ]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "10000",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let set = commands_in_background(src.port, &[&["SET", &key, "5"]]);
    std::fs::remove_file(routed_and_held(src, 1)).unwrap();
    assert!(set.join().unwrap().is_ok());
    // Run on another tag until it runs inline, beside others: quick.
    let body = "return redis.call('SET', KEYS[1], ARGV[1])";
    let warm = format!("{{{}}}:w", key_in(1001..=ranges[0].1, "warm-tag"));
    let mut c = src.conn();
    for _ in 0..4 {
        assert!(c.cmd(&["EVAL", body, "1", &warm, "w"]).is_ok());
    }
    let count = |field: &str| -> i64 {
        let info = src.conn().cmd(&["INFO", "everything"]).text();
        info.lines()
            .find_map(|line| line.strip_prefix(&format!("{field}:")))
            .unwrap_or_else(|| panic!("no {field} in INFO"))
            .trim()
            .parse()
            .unwrap()
    };
    let beside = count("scripts_run_beside_others");
    let not_quick = count("scripts_run_alone_not_quick");

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    let pausing = src.dir.join("failpoint.handoff-pausing.1");
    wait_until(
        "the handoff to be about to pause writes",
        Duration::from_secs(60),
        || pausing.exists(),
    );
    let script = patient_commands_in_background(
        src.port,
        Duration::from_secs(30),
        &[&["EVAL", body, "1", &key, "6"]],
    );
    let held = routed_and_held(src, 2);
    std::fs::remove_file(pausing).unwrap();
    wait_until(
        "the handoff to hold writes for the TAKEOVER",
        Duration::from_secs(60),
        || dst.log().contains("(test) TAKEOVER waits"),
    );
    std::fs::remove_file(held).unwrap();
    wait_until(
        "the script to wait out the handoff outside its gates",
        Duration::from_secs(10),
        || src.log().contains("(test) EVAL waits outside its gates"),
    );
    let canceled = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ID", &task_id]);
    assert_eq!(canceled.int(), 1, "{canceled:?}");

    let reply = script.join().unwrap();
    assert!(reply.is_ok(), "the script, here after all: {reply:?}");
    // Held at `routed` too, as it names the key: the third such command.
    assert_eq!(run_past_the_stall(src, 3, &["GET", &key]).text(), "6");
    assert_eq!(count("scripts_run_beside_others") - beside, 2);
    assert_eq!(
        count("scripts_run_alone_not_quick") - not_quick,
        0,
        "dispatched again, the quick script ran alone"
    );
}

/// A write sent with `ASKING` to a node importing its slot, that meets a
/// handoff of other slots of that node, keeps its `ASKING` when it waits the
/// handoff out and is dispatched again (#340): routing used it up the first
/// time, and dispatched again without it, it was sent back with `-MOVED` to
/// the slot's owner instead of being served here.
#[test]
fn an_asking_write_dispatched_again_after_a_handoff_is_served() {
    // Of a slot node 0 serves: found before the nodes start, as node 1's
    // stall names it.
    let per = 16384 / 3;
    let key = key_in(0..=(per - 1) as u16, "asked");
    let tokio = ["--io-model", "tokio"];
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed,handoff-pausing"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let (nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(&tokio, &[]),
        Node::start_with_env(&tokio, &env),
        Node::start_with_env(&tokio, &[("KIVIDB_TEST_TAKEOVER_DELAY_MS", "3000")]),
    ]);
    let (owner, src, dst) = (&nodes[0], &nodes[1], &nodes[2]);
    assert!((ranges[0].0..=ranges[0].1).contains(&slot_of(&key)));
    let slot = slot_of(&key).to_string();
    let r = src
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &owner.id()]);
    assert!(r.is_ok(), "SETSLOT IMPORTING: {r:?}");
    let r = owner
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &src.id()]);
    assert!(r.is_ok(), "SETSLOT MIGRATING: {r:?}");
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "10000",
    ]);
    assert!(r.is_ok(), "{r:?}");

    // Node 2 takes some of node 1's own slots, not the one it imports.
    let (lo, hi) = (ranges[1].0.to_string(), (ranges[1].0 + 100).to_string());
    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &lo, &hi])
        .text();
    let pausing = src.dir.join("failpoint.handoff-pausing.1");
    wait_until(
        "the handoff to be about to pause writes",
        Duration::from_secs(60),
        || pausing.exists(),
    );
    let write = patient_commands_in_background(
        src.port,
        Duration::from_secs(30),
        &[&["ASKING"], &["SET", &key, "asked"]],
    );
    let held = routed_and_held(src, 1);
    std::fs::remove_file(pausing).unwrap();
    wait_until(
        "the handoff to hold writes for the TAKEOVER",
        Duration::from_secs(60),
        || dst.log().contains("(test) TAKEOVER waits"),
    );
    std::fs::remove_file(held).unwrap();
    wait_until(
        "the write to wait out the handoff outside its gates",
        Duration::from_secs(10),
        || src.log().contains("(test) SET waits outside its gates"),
    );
    let reply = write.join().unwrap();
    assert!(
        reply.is_ok(),
        "the ASKING write, dispatched again: {reply:?}"
    );
    wait_import_completed(dst, &task_id);
    // Written here, in the slot it imports.
    assert_eq!(
        src.conn().cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(),
        1
    );
}

/// A script whose key a `MIGRATE` has on the wire waits, outside its
/// gates, until the key has moved (`WAIT_UNTIL_MOVED`, #340): connections
/// of the other threads keep getting replies meanwhile, and the script is
/// then dispatched again and sent on with `-ASK`, where it runs on the
/// moved key. It runs alone (its first run), so in its gates it would hold
/// every other command back for the whole round trip.
#[cfg(feature = "lua")]
#[test]
fn a_script_waiting_for_a_migrate_of_its_key_holds_back_no_other_replies() {
    for model in io_models() {
        // `KIVIDB_TEST_STALL_KEYS` names a key nothing uses: it only turns
        // on the log line of a command waiting outside its gates.
        let env = [
            ("KIVIDB_TEST_FAILPOINTS", "migrate-before-delete"),
            ("KIVIDB_TEST_STALL_KEYS", "never-named"),
        ];
        let args = ["--io-model", *model, "--threads", "4"];
        let (nodes, ranges) = form_cluster_of(vec![
            Node::start_with_env(&args, &env),
            Node::start_with_env(&args, &[]),
        ]);
        let (src, dst) = (&nodes[0], &nodes[1]);
        // No hash tag: a build with Lua locks a tagged key's tag for the
        // whole of a MIGRATE that names it, and the script would wait there.
        let key = key_in(ranges[0].0..=ranges[0].1, "moving");
        let staying = (0..)
            .map(|i| format!("probe:{i}"))
            .find(|k| {
                (ranges[0].0..=ranges[0].1).contains(&slot_of(k)) && slot_of(k) != slot_of(&key)
            })
            .unwrap();
        let slot = slot_of(&key).to_string();
        let mut s = src.conn();
        assert!(s.cmd(&["SET", &key, "1"]).is_ok());
        assert!(s.cmd(&["SET", &staying, "p"]).is_ok());
        let r = dst
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src.id()]);
        assert!(r.is_ok(), "SETSLOT IMPORTING: {r:?}");
        let r = s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst.id()]);
        assert!(r.is_ok(), "SETSLOT MIGRATING: {r:?}");

        let port = dst.port.to_string();
        let migrate: Vec<String> = ["MIGRATE", "127.0.0.1", &port, &key, "0", "5000"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        let mut script = None;
        let mut slowest = Duration::ZERO;
        let reply = migrate_with_writes_meanwhile(src, &migrate, 1, || {
            let mut probes = answering_conns(src.port, 17);
            assert!(probes.len() >= 5, "only {} probes answered", probes.len());
            // On a connection that answered: with io_uring, one made now can
            // land on the worker held at the failpoint and never be read.
            let mut on_a_free_worker = probes.pop().unwrap();
            on_a_free_worker
                .stream
                .set_read_timeout(Some(Duration::from_secs(30)))
                .unwrap();
            let moving = key.clone();
            let eval = std::thread::spawn(move || {
                on_a_free_worker.cmd(&["EVAL", "return redis.call('INCR', KEYS[1])", "1", &moving])
            });
            wait_until(
                "the script to wait for the move outside its gates",
                Duration::from_secs(10),
                || src.log().contains("(test) EVAL waits outside its gates"),
            );
            for probe in &mut probes {
                let asked = Instant::now();
                assert_eq!(probe.cmd(&["GET", &staying]).text(), "p");
                slowest = slowest.max(asked.elapsed());
            }
            assert!(
                !eval.is_finished(),
                "{model}: the script waits for the move"
            );
            script = Some(eval);
        });
        assert!(reply.is_ok(), "{model}: MIGRATE: {reply:?}");
        eprintln!("{model}: slowest probe while the script waited: {slowest:?}");
        assert!(
            slowest < Duration::from_millis(200),
            "{model}: a probe waited {slowest:?} while the script waited for the move"
        );
        let reply = script.unwrap().join().unwrap();
        let ask = format!("ASK {slot} 127.0.0.1:{}", dst.port);
        assert!(
            reply.err().is_some_and(|e| e.starts_with(&ask)),
            "{model}: the script is sent on: {reply:?}"
        );
        let mut d = dst.conn();
        assert!(d.cmd(&["ASKING"]).is_ok());
        assert_eq!(
            d.cmd(&["EVAL", "return redis.call('INCR', KEYS[1])", "1", &key])
                .int(),
            2
        );
        assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
    }
}

/// Of `want * 2` new connections to `port`, those that answer a `PING`
/// within a second: connections on threads that are not held.
#[cfg(feature = "lua")]
fn answering_conns(port: u16, want: usize) -> Vec<Conn> {
    let (tx, rx) = std::sync::mpsc::channel();
    for _ in 0..want * 2 {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            if c.cmd(&["PING"]).text() == "PONG" {
                let _ = tx.send(c);
            }
        });
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut answered = Vec::new();
    while answered.len() < want {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(c) => answered.push(c),
            Err(_) => break,
        }
    }
    answered
}

/// Of `want * 2` new connections to `port`, those that answer a `PING`
/// within a second: connections on threads that are not held (with
/// io_uring, a connection made while a thread is held at a failpoint may
/// land on it, and is not read until it goes on).
fn free_conns(port: u16, want: usize) -> Vec<Conn> {
    let (tx, rx) = std::sync::mpsc::channel();
    for _ in 0..want * 2 {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            if c.cmd(&["PING"]).text() == "PONG" {
                let _ = tx.send(c);
            }
        });
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut answered = Vec::new();
    while let Ok(c) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        answered.push(c);
        if answered.len() == want {
            break;
        }
    }
    answered
}

/// One write made while a `MIGRATE ... KEYS` has its keys on the way, for
/// [`keys_being_moved_are_held_for_scripts_and_transactions_whatever_their_tag`].
struct WhileMoving {
    what: &'static str,
    /// Whether the key written is the one with a hash tag.
    tagged: bool,
    /// The value an acknowledged write leaves, `None` for a deletion.
    leaves: Option<&'static str>,
    /// Its commands, on a connection of its own; `KEY` stands for the key.
    commands: Vec<Vec<&'static str>>,
}

/// Whether `reply`, the last reply to a write's commands, says it was
/// applied: a transaction's when none of its commands failed.
fn acknowledged(reply: &Resp) -> bool {
    match reply {
        Resp::Array(items) => items.iter().all(|r| r.err().is_none()),
        Resp::Error(_) | Resp::Nil => false,
        _ => true,
    }
}

/// A key with a hash tag and one without, of one slot, moved by one
/// `MIGRATE ... KEYS` while a write to one of them comes in on another
/// connection: a client's `SET`, a transaction, and in a build with Lua, a
/// script that runs alone (its first run). With the locks of hash tags on
/// (`lua-parallel-scripts yes`, which a build without Lua takes as locks of
/// tags only), a key being moved is held whatever its tag: the write is not
/// applied while the keys travel; it is answered once they have moved (sent
/// on with `-ASK`) or refused (`TRYAGAIN`), never left on both nodes, and
/// both keys are at the destination as they were sent. On both I/O models.
#[test]
fn keys_being_moved_are_held_for_scripts_and_transactions_whatever_their_tag() {
    let set = vec![vec!["SET", "KEY", "new"]];
    let in_transaction = |args: Vec<&'static str>| vec![vec!["MULTI"], args, vec!["EXEC"]];
    let mut writes = vec![
        WhileMoving {
            what: "client SET, tagged",
            tagged: true,
            leaves: Some("new"),
            commands: set.clone(),
        },
        WhileMoving {
            what: "client SET, no tag",
            tagged: false,
            leaves: Some("new"),
            commands: set.clone(),
        },
        WhileMoving {
            what: "transaction SET, tagged",
            tagged: true,
            leaves: Some("new"),
            commands: in_transaction(vec!["SET", "KEY", "new"]),
        },
        WhileMoving {
            what: "transaction DEL, tagged",
            tagged: true,
            leaves: None,
            commands: in_transaction(vec!["DEL", "KEY"]),
        },
    ];
    if cfg!(feature = "lua") {
        writes.push(WhileMoving {
            what: "script SET, tagged",
            tagged: true,
            leaves: Some("new"),
            commands: vec![vec![
                "EVAL",
                "return redis.call('SET', KEYS[1], ARGV[1])",
                "1",
                "KEY",
                "new",
            ]],
        });
        writes.push(WhileMoving {
            what: "script DEL, tagged",
            tagged: true,
            leaves: None,
            commands: vec![vec![
                "EVAL",
                "return redis.call('DEL', KEYS[1])",
                "1",
                "KEY",
            ]],
        });
    }
    for model in io_models() {
        let env = [("KIVIDB_TEST_FAILPOINTS", "migrate-before-delete")];
        let args = ["--io-model", *model, "--threads", "4"];
        let (nodes, ranges) = form_cluster_of(vec![
            Node::start_with_env(&args, &env),
            Node::start_with_env(&args, &[]),
        ]);
        let (src, dst) = (&nodes[0], &nodes[1]);
        let mut s = src.conn();
        let mut d = dst.conn();
        assert!(
            s.cmd(&["CONFIG", "SET", "lua-parallel-scripts", "yes"])
                .is_ok()
        );
        let tag = key_in(ranges[0].0..=ranges[0].1, "tag");
        let slot_number = slot_of(&tag);
        let slot = slot_number.to_string();
        // Each write's two keys, made before the slot is migrating (a key
        // made after that is sent to the destination with `-ASK`).
        let pairs: Vec<(String, String)> = (0..writes.len())
            .map(|i| {
                let plain = (0..)
                    .map(|n| format!("plain{i}-{n}"))
                    .find(|k| slot_of(k) == slot_number)
                    .unwrap();
                (format!("{{{tag}}}{i}"), plain)
            })
            .collect();
        for (tagged, plain) in &pairs {
            assert!(s.cmd(&["SET", tagged, "old"]).is_ok());
            assert!(s.cmd(&["SET", plain, "old"]).is_ok());
        }
        let r = d.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src.id()]);
        assert!(r.is_ok(), "SETSLOT IMPORTING: {r:?}");
        let r = s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst.id()]);
        assert!(r.is_ok(), "SETSLOT MIGRATING: {r:?}");
        let port = dst.port.to_string();
        // What each key holds on either node, `None` where it is not.
        let mut on_both = |key: &str| {
            let here = match s.cmd(&["GET", key]) {
                Resp::Bulk(v) => Some(String::from_utf8_lossy(&v).into_owned()),
                _ => None,
            };
            assert!(d.cmd(&["ASKING"]).is_ok());
            let there = match d.cmd(&["GET", key]) {
                Resp::Bulk(v) => Some(String::from_utf8_lossy(&v).into_owned()),
                _ => None,
            };
            (here, there)
        };

        let mut wrong: Vec<String> = Vec::new();
        for (i, write) in writes.iter().enumerate() {
            let (tagged, plain) = &pairs[i];
            let (key, other) = if write.tagged {
                (tagged.clone(), plain.clone())
            } else {
                (plain.clone(), tagged.clone())
            };
            let migrate: Vec<String> = [
                "MIGRATE",
                "127.0.0.1",
                &port,
                "",
                "0",
                "10000",
                "KEYS",
                tagged,
                plain,
            ]
            .iter()
            .map(|a| a.to_string())
            .collect();
            let commands: Vec<Vec<String>> = write
                .commands
                .iter()
                .map(|cmd| {
                    cmd.iter()
                        .map(|a| {
                            if *a == "KEY" {
                                key.clone()
                            } else {
                                a.to_string()
                            }
                        })
                        .collect()
                })
                .collect();
            let mut pending = None;
            let mut answered_while_moving = false;
            let migrated = migrate_with_writes_meanwhile(src, &migrate, i as u32 + 1, || {
                let mut c = free_conns(src.port, 4)
                    .pop()
                    .expect("a connection on a thread that is not held");
                let reply = std::thread::spawn(move || {
                    let mut last = Resp::Nil;
                    for cmd in &commands {
                        let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
                        last = c.cmd(&refs);
                    }
                    last
                });
                std::thread::sleep(Duration::from_millis(700));
                answered_while_moving = reply.is_finished();
                pending = Some(reply);
            });
            let reply = pending.unwrap().join().unwrap();
            let acked = acknowledged(&reply);
            let (here, there) = on_both(&key);
            eprintln!(
                "{model}: {}: answered while moving {answered_while_moving}, reply {reply:?}; \
                 source {here:?}, destination {there:?}; MIGRATE {migrated:?}",
                write.what
            );
            if answered_while_moving && acked {
                wrong.push(format!("{}: applied while its key was moving", write.what));
            }
            if here.is_some() && there.is_some() {
                wrong.push(format!(
                    "{}: on both nodes, source {here:?}, destination {there:?}",
                    write.what
                ));
            }
            // Where a client finds it: here while it is here, else there.
            let found = here.clone().or(there.clone());
            let expected = if acked { write.leaves } else { Some("old") };
            if found.as_deref() != expected {
                wrong.push(format!(
                    "{}: acknowledged {acked}, found {found:?}",
                    write.what
                ));
            }
            if !migrated.is_ok() {
                wrong.push(format!("{}: MIGRATE {migrated:?}", write.what));
            }
            let moved_with_it = on_both(&other);
            if moved_with_it != (None, Some("old".to_string())) {
                wrong.push(format!(
                    "{}: the other key, {other}: {moved_with_it:?}",
                    write.what
                ));
            }
        }
        assert!(wrong.is_empty(), "{model}: {wrong:#?}");
    }
}

/// A transaction that only reads is not refused during a handoff: it
/// writes nothing the handoff could miss (#339).
#[test]
fn a_read_only_transaction_that_reaches_its_gates_during_a_slot_handoff_runs() {
    let reply = exec_reaching_its_gates_during_a_slot_handoff(|key| vec![vec!["GET", key]]);
    assert_eq!(reply.array()[0].text(), "5", "{reply:?}");
}

/// Nor is one whose script is declared `no-writes`, which the handoff's
/// pause does not hold either. It was refused on every retry, for as long
/// as the handoff lasted (#339).
#[cfg(feature = "lua")]
#[test]
fn a_transaction_of_a_no_writes_script_during_a_slot_handoff_runs() {
    let reply = exec_reaching_its_gates_during_a_slot_handoff(|key| {
        vec![vec![
            "EVAL",
            "#!lua flags=no-writes\nreturn redis.call('GET', KEYS[1])",
            "1",
            key,
        ]]
    });
    assert_eq!(reply.array()[0].text(), "5", "{reply:?}");
}

/// A transaction is judged whole: a `no-writes` script beside a write
/// does not let the write through. It is refused with `TRYAGAIN`, none of
/// it run, and the key the destination has is unchanged (#339).
#[cfg(feature = "lua")]
#[test]
fn a_no_writes_script_beside_a_write_during_a_slot_handoff_is_refused_whole() {
    let key = key_in(0..=1000, "handoff");
    let counter = format!("{{{key}}}:counter");
    let reply = exec_on_key_reaching_its_gates_during_a_slot_handoff(
        &key,
        &[vec!["SET", &counter, "1"]],
        &[
            // Names the key the test holds the transaction up for.
            vec!["EVAL", NO_WRITES_SCRIPT, "1", &key],
            vec!["INCR", &counter],
        ],
        |dst| assert_eq!(dst.conn().cmd(&["GET", &counter]).text(), "1"),
    );
    assert!(
        reply.err().is_some_and(|e| e.starts_with("TRYAGAIN")),
        "the transaction is refused whole: {reply:?}"
    );
}

/// A script declared `no-writes`, and its SHA1, as `SCRIPT LOAD` gives it.
#[cfg(feature = "lua")]
const NO_WRITES_SCRIPT: &str = "#!lua flags=no-writes\nreturn redis.call('GET', KEYS[1])";
#[cfg(feature = "lua")]
const NO_WRITES_SCRIPT_SHA: &str = "d623bfea8e37744c1ffa709b62269c5db88a6bc0";

/// What decides is the script's own flags, not the command's name: an
/// `EVALSHA` of a loaded `no-writes` script, `EVAL_RO`, `FCALL_RO`, and an
/// `FCALL` of a function registered `no-writes` all run during a handoff
/// (#339).
#[cfg(feature = "lua")]
#[test]
fn read_only_scripts_and_functions_during_a_slot_handoff_run() {
    let key = key_in(0..=1000, "handoff");
    let library = "#!lua name=lib339\n\
         redis.register_function{function_name='get339', \
         callback=function(keys) return redis.call('GET', keys[1]) end, flags={'no-writes'}}";
    let get = "return redis.call('GET', KEYS[1])";
    let copy = format!("{{{key}}}:copy");
    let reply = exec_on_key_reaching_its_gates_during_a_slot_handoff(
        &key,
        &[
            vec!["SET", &copy, "5"],
            vec!["SCRIPT", "LOAD", NO_WRITES_SCRIPT],
            vec!["FUNCTION", "LOAD", library],
        ],
        &[
            // Only the first names the key the test holds the transaction
            // up for: it is held once for each command that does.
            vec!["EVALSHA", NO_WRITES_SCRIPT_SHA, "1", &key],
            vec!["EVAL_RO", get, "1", &copy],
            vec!["FCALL_RO", "get339", "1", &copy],
            vec!["FCALL", "get339", "1", &copy],
        ],
        |_| {},
    );
    let replies: Vec<String> = reply.array().iter().map(Resp::text).collect();
    assert_eq!(replies, ["5", "5", "5", "5"], "{reply:?}");
}

/// An `EVALSHA` of a script this node has not loaded cannot be told to
/// write nothing, and counts as a write: the transaction is refused with
/// `TRYAGAIN` during a handoff (#339).
#[cfg(feature = "lua")]
#[test]
fn an_evalsha_of_a_script_not_loaded_during_a_slot_handoff_is_refused() {
    let reply = exec_reaching_its_gates_during_a_slot_handoff(|key| {
        vec![vec!["EVALSHA", NO_WRITES_SCRIPT_SHA, "1", key]]
    });
    assert!(
        reply.err().is_some_and(|e| e.starts_with("TRYAGAIN")),
        "the transaction is refused: {reply:?}"
    );
}

/// A watched transaction of plain `SET`s, which `EXEC` applies on its fast
/// path, is refused with `TRYAGAIN` during a handoff, as any transaction
/// that writes is: not given the null of a transaction whose watched key
/// changed. The fast path used to check for a handoff itself and answer
/// that null (#339). On both I/O models, whose fast paths are their own.
#[test]
fn a_watched_transaction_of_sets_during_a_slot_handoff_is_refused_with_tryagain() {
    for model in io_models() {
        let key = key_in(0..=1000, "handoff");
        let watched = format!("{{{key}}}:watched");
        let reply = exec_reaching_its_gates_during_a_slot_handoff_on(
            &["--io-model", model],
            HandoffOrder::ImportFirst,
            &key,
            &[],
            &[vec!["WATCH", &watched]],
            &[vec!["SET", &key, "6"]],
            |_| {},
        );
        assert!(
            reply.err().is_some_and(|e| e.starts_with("TRYAGAIN")),
            "{model}: the transaction is refused: {reply:?}"
        );
    }
}

/// Moves `KEYS[1]` to the node at port `ARGV[1]`, or sets it when
/// `ARGV[1]` is empty: quick either way, so that once seen it runs beside
/// other scripts when its key has a hash tag.
#[cfg(feature = "lua")]
const MIGRATES: &str = "if ARGV[1] == '' then return redis.call('SET', KEYS[1], 'v') end \
                        return redis.call('MIGRATE', '127.0.0.1', ARGV[1], KEYS[1], '0', '5000')";

/// A script that runs beside others under its hash tag may not `MIGRATE`
/// (#340): it cannot take the hold a `MIGRATE` takes on the keys it moves.
/// It is refused, and the key stays.
/// A script that runs alone, on a key with no tag, still migrates, under
/// the hold a `MIGRATE` of a client's takes.
#[cfg(feature = "lua")]
#[test]
fn a_script_beside_others_may_not_migrate_and_one_alone_may() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let range = ranges[0].0..=ranges[0].1;
    // `slot_of` takes no hash tag: the tagged key's slot is its tag's.
    let tag = key_in(range.clone(), "mig");
    let tagged = format!("{{{tag}}}:k");
    let plain = key_in(range, "plain");
    let mut s = src.conn();
    let mut d = dst.conn();
    let (src_id, dst_id) = (src.id(), dst.id());
    // Before their slots migrate: a key not here then is sent on with ASK.
    assert!(s.cmd(&["SET", &tagged, "v"]).is_ok());
    assert!(s.cmd(&["SET", &plain, "w"]).is_ok());
    for key in [&tag, &plain] {
        let slot = slot_of(key).to_string();
        let r = d.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id]);
        assert!(r.is_ok(), "SETSLOT IMPORTING: {r:?}");
        let r = s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id]);
        assert!(r.is_ok(), "SETSLOT MIGRATING: {r:?}");
    }
    let sha = s.cmd(&["SCRIPT", "LOAD", MIGRATES]).text();
    let port = dst.port.to_string();

    // Seen to be quick, so that it is run beside others.
    for _ in 0..4 {
        let r = s.cmd(&["EVALSHA", &sha, "1", &tagged, ""]);
        assert!(r.is_ok(), "{r:?}");
    }
    let refused = s.cmd(&["EVALSHA", &sha, "1", &tagged, &port]);
    assert!(
        refused
            .err()
            .is_some_and(|e| e
                .contains("Script attempted to run 'migrate' while running beside other scripts")),
        "{refused:?}"
    );
    assert_eq!(s.cmd(&["GET", &tagged]).text(), "v");
    assert!(d.cmd(&["ASKING"]).is_ok());
    assert!(matches!(d.cmd(&["GET", &tagged]), Resp::Nil));

    // Alone, it migrates.
    let r = s.cmd(&["EVALSHA", &sha, "1", &plain, &port]);
    assert_eq!(r.text(), "OK", "{r:?}");
    assert!(d.cmd(&["ASKING"]).is_ok());
    assert_eq!(d.cmd(&["GET", &plain]).text(), "w");
}

/// The error a script's command gets for a key this node does not serve.
#[cfg(feature = "lua")]
const NON_LOCAL: &str = "Script attempted to access a non local key in a cluster node";

/// Two masters on `model`, started with `env`, and `n` keys without a hash
/// tag (so that a script naming them runs alone) in one slot of node 0's,
/// each set to its own name; node 0 migrating that slot to node 1, which
/// imports it. The nodes and the keys.
#[cfg(feature = "lua")]
fn a_slot_migrating_on(
    model: &str,
    env: &[(&str, &str)],
    prefix: &str,
    n: usize,
) -> (Vec<Node>, Vec<String>) {
    let (nodes, ranges) = form_cluster_of(
        (0..2)
            .map(|_| Node::start_with_env(&["--io-model", model], env))
            .collect(),
    );
    let slot_number = slot_of(&key_in(ranges[0].0..=ranges[0].1, prefix));
    let keys: Vec<String> = (0..)
        .map(|i| format!("{prefix}:{i}"))
        .filter(|key| slot_of(key) == slot_number)
        .take(n)
        .collect();
    let (src, dst) = (&nodes[0], &nodes[1]);
    let slot = slot_number.to_string();
    let mut s = src.conn();
    for key in &keys {
        assert!(s.cmd(&["SET", key, key]).is_ok());
    }
    let r = dst
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src.id()]);
    assert!(r.is_ok(), "SETSLOT IMPORTING: {r:?}");
    let r = s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst.id()]);
    assert!(r.is_ok(), "SETSLOT MIGRATING: {r:?}");
    (nodes, keys)
}

/// The end of the move [`a_slot_migrating_on`] began: the keys of the slot
/// still on node 0 are migrated to node 1, and the slot is node 1's on
/// both. `hit`: which time node 0 reaches the failpoint
/// `migrate-before-delete`, when it was started with it.
#[cfg(feature = "lua")]
fn finish_the_move(nodes: &[Node], slot: u16, hit: Option<u32>) {
    let (src, dst) = (&nodes[0], &nodes[1]);
    let slot = slot.to_string();
    let left = src.conn().cmd(&["CLUSTER", "GETKEYSINSLOT", &slot, "100"]);
    let left: Vec<String> = left.array().iter().map(Resp::text).collect();
    if !left.is_empty() {
        let mut args: Vec<String> = ["MIGRATE", "127.0.0.1", &dst.port.to_string(), "", "0"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        args.extend(["5000".to_string(), "KEYS".to_string()]);
        args.extend(left);
        let r = match hit {
            Some(hit) => migrate_with_writes_meanwhile(src, &args, hit, || {}),
            None => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                src.conn().cmd(&refs)
            }
        };
        assert!(r.is_ok(), "MIGRATE of the rest: {r:?}");
    }
    for node in [dst, src] {
        let r = node
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst.id()]);
        assert!(r.is_ok(), "SETSLOT NODE: {r:?}");
    }
}

/// A script that runs alone and deletes a key it did not declare while a
/// `MIGRATE` of that key is on the wire is refused with `TRYAGAIN`: what
/// the script is told it deleted stays deleted once the slot has moved,
/// and the key moves whole otherwise. On both I/O models.
#[cfg(feature = "lua")]
#[test]
fn a_scripts_delete_during_a_migrate_stays_deleted() {
    for model in io_models() {
        let env = [("KIVIDB_TEST_FAILPOINTS", "migrate-before-delete")];
        let (nodes, keys) = a_slot_migrating_on(model, &env, "sdel", 2);
        let (src, dst) = (&nodes[0], &nodes[1]);
        let (declared, moving) = (&keys[0], &keys[1]);
        let args: Vec<String> = [
            "MIGRATE",
            "127.0.0.1",
            &dst.port.to_string(),
            moving,
            "0",
            "5000",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        // With io_uring, the worker that runs the `MIGRATE` serves no other
        // connection while it is held at the failpoint. So, while it is
        // held, connections are made until one answers a `PING`: that one
        // is on another worker, and the script is sent on it.
        let mut during: Vec<Resp> = Vec::new();
        let mut on_the_held_worker: Vec<Conn> = Vec::new();
        let migrated = migrate_with_writes_meanwhile(src, &args, 1, || {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut free = None;
            while free.is_none() && on_the_held_worker.len() < 64 && Instant::now() < deadline {
                let mut c = src.conn();
                c.stream
                    .set_read_timeout(Some(Duration::from_millis(300)))
                    .unwrap();
                c.stream.write_all(b"*1\r\n$4\r\nPING\r\n").unwrap();
                match c.read() {
                    Ok(pong) => {
                        assert_eq!(pong.text(), "PONG", "{model}");
                        c.stream
                            .set_read_timeout(Some(Duration::from_secs(10)))
                            .unwrap();
                        free = Some(c);
                    }
                    Err(_) => on_the_held_worker.push(c),
                }
            }
            if let Some(mut c) = free {
                during.push(c.cmd(&[
                    "EVAL",
                    "return redis.call('DEL', ARGV[1])",
                    "1",
                    declared,
                    moving,
                ]));
            }
        });
        drop(on_the_held_worker);
        finish_the_move(&nodes, slot_of(declared), Some(2));
        let mut d = dst.conn();
        if during.contains(&Resp::Int(1)) {
            let now = d.cmd(&["GET", moving]);
            assert!(
                matches!(now, Resp::Nil),
                "{model}: the script was told the key was deleted, and the owner has {now:?} \
                 (MIGRATE: {migrated:?})"
            );
        }
        assert!(
            !during.is_empty(),
            "{model}: no connection was served while the MIGRATE was held"
        );
        for deleted in &during {
            assert!(
                deleted.err().is_some_and(|e| e.contains("TRYAGAIN")),
                "{model}: the script's DEL during the MIGRATE: {deleted:?}"
            );
        }
        assert!(migrated.is_ok(), "{model}: MIGRATE: {migrated:?}");
        assert_eq!(d.cmd(&["GET", moving]).text(), *moving, "{model}");
        assert_eq!(d.cmd(&["GET", declared]).text(), *declared, "{model}");
    }
}

/// While its slot migrates, a script's command on a key it did not declare
/// is routed as a client's would be: on a key that has left already it is
/// refused with Redis's error, read or write, and makes nothing here; on a
/// key still here it is served. The slot then moves whole. On both I/O
/// models.
#[cfg(feature = "lua")]
#[test]
fn a_scripts_command_on_an_undeclared_key_that_left_is_refused() {
    for model in io_models() {
        let (nodes, keys) = a_slot_migrating_on(model, &[], "sleft", 3);
        let (src, dst) = (&nodes[0], &nodes[1]);
        let (declared, here, left) = (&keys[0], &keys[1], &keys[2]);
        let slot = slot_of(declared);
        let port = dst.port.to_string();
        let mut s = src.conn();
        let r = s.cmd(&["MIGRATE", "127.0.0.1", &port, left, "0", "5000"]);
        assert!(r.is_ok(), "{model}: MIGRATE: {r:?}");
        for script in [
            "return redis.call('SET', ARGV[1], 'made here')",
            "return redis.call('GET', ARGV[1])",
        ] {
            let r = s.cmd(&["EVAL", script, "1", declared, left]);
            assert!(
                r.err().is_some_and(|e| e.contains(NON_LOCAL)),
                "{model}: {script}: {r:?}"
            );
        }
        assert_eq!(
            s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot.to_string()])
                .int(),
            2,
            "{model}: nothing is made here for the key that left"
        );
        let r = s.cmd(&[
            "EVAL",
            "return redis.call('GET', ARGV[1])",
            "1",
            declared,
            here,
        ]);
        assert_eq!(r.text(), *here, "{model}");
        finish_the_move(&nodes, slot, None);
        let mut d = dst.conn();
        for key in &keys {
            assert_eq!(d.cmd(&["GET", key]).text(), *key, "{model}");
        }
    }
}

/// On the node importing a slot, a script sent with `ASKING` may not run a
/// command over keys it did not declare of which some have arrived and
/// others not: it is refused, as a client's would be, and changes nothing.
/// One over keys that have all arrived is served. On both I/O models.
#[cfg(feature = "lua")]
#[test]
fn a_scripts_command_over_undeclared_keys_partly_arrived_is_refused() {
    for model in io_models() {
        let (nodes, keys) = a_slot_migrating_on(model, &[], "spart", 3);
        let (src, dst) = (&nodes[0], &nodes[1]);
        let (declared, arrived, not_yet) = (&keys[0], &keys[1], &keys[2]);
        let slot = slot_of(declared);
        let port = dst.port.to_string();
        let r = src.conn().cmd(&[
            "MIGRATE",
            "127.0.0.1",
            &port,
            "",
            "0",
            "5000",
            "KEYS",
            declared,
            arrived,
        ]);
        assert!(r.is_ok(), "{model}: MIGRATE: {r:?}");
        let mut d = dst.conn();
        assert!(d.cmd(&["ASKING"]).is_ok());
        let r = d.cmd(&[
            "EVAL",
            "return redis.call('DEL', ARGV[1], ARGV[2])",
            "1",
            declared,
            arrived,
            not_yet,
        ]);
        assert!(
            r.err().is_some_and(|e| e.contains(NON_LOCAL)),
            "{model}: {r:?}"
        );
        assert_eq!(
            d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot.to_string()])
                .int(),
            2,
            "{model}: nothing is deleted"
        );
        assert!(d.cmd(&["ASKING"]).is_ok());
        let r = d.cmd(&[
            "EVAL",
            "return redis.call('GET', ARGV[1])",
            "1",
            declared,
            arrived,
        ]);
        assert_eq!(r.text(), *arrived, "{model}");
        finish_the_move(&nodes, slot, None);
        let mut d = dst.conn();
        for key in &keys {
            assert_eq!(d.cmd(&["GET", key]).text(), *key, "{model}");
        }
    }
}

/// A script may delete a key it declared and make it again while the key's
/// slot migrates: its declared keys were routed with it, and its commands
/// on them are not routed again. On both I/O models.
#[cfg(feature = "lua")]
#[test]
fn a_script_makes_again_a_key_it_declared_while_its_slot_migrates() {
    for model in io_models() {
        let (nodes, keys) = a_slot_migrating_on(model, &[], "sagain", 1);
        let key = &keys[0];
        let r = nodes[0].conn().cmd(&[
            "EVAL",
            "redis.call('DEL', KEYS[1]); redis.call('SET', KEYS[1], 'again'); \
             return redis.call('GET', KEYS[1])",
            "1",
            key,
        ]);
        assert_eq!(r.text(), "again", "{model}: {r:?}");
        finish_the_move(&nodes, slot_of(key), None);
        assert_eq!(
            nodes[1].conn().cmd(&["GET", key]).text(),
            "again",
            "{model}"
        );
    }
}

/// A command an `EVAL_RO` runs is not held at the test hook that holds a
/// command between its routing and its gates (#340): it was routed with
/// the `EVAL_RO`, which was held there already. `EVAL_RO` holds no write
/// gate, which is what the hook asks to tell a command run inside a script
/// or a transaction from a client's; held again, the script would wait at
/// a failpoint no test lets go of.
#[cfg(feature = "lua")]
#[test]
fn a_command_inside_eval_ro_is_not_held_again_at_the_routing_hook() {
    let key = key_in(0..=8191, "stalled");
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let (nodes, _) = form_cluster_of(vec![Node::start_with_env(&[], &env), Node::start(&[])]);
    let node = &nodes[0];
    assert!(run_past_the_stall(node, 1, &["SET", &key, "5"]).is_ok());
    let reply = run_past_the_stall(
        node,
        2,
        &["EVAL_RO", "return redis.call('GET', KEYS[1])", "1", &key],
    );
    assert_eq!(reply.text(), "5", "{reply:?}");
    assert!(!node.dir.join("failpoint.routed.3").exists());
}

/// Nor does a `GEORADIUS … STORE` get through, though its name is a read's
/// (#407). The transaction was taken for one that only reads, and ran: it
/// stored its result after the handoff's cut, was answered, and the stored
/// key was lost with the slot. The destination keeps what it had.
#[test]
fn a_transaction_of_a_georadius_store_during_a_slot_handoff_is_refused() {
    let key = key_in(0..=1000, "handoff");
    let places = format!("{{{key}}}:places");
    let near = format!("{{{key}}}:near");
    let (key, places, near) = (key.as_str(), places.as_str(), near.as_str());
    let reply = exec_on_key_reaching_its_gates_during_a_slot_handoff(
        key,
        &[
            vec!["GEOADD", places, "13.361389", "38.115556", "Palermo"],
            vec!["SET", near, "before"],
        ],
        &[
            // Names the key the test holds the transaction up for.
            vec!["GET", key],
            vec!["GEORADIUS", places, "15", "37", "200", "km", "STORE", near],
        ],
        |dst| {
            assert_eq!(dst.conn().cmd(&["GET", near]).text(), "before");
            assert_eq!(dst.conn().cmd(&["ZCARD", places]).int(), 1);
        },
    );
    assert!(
        reply.err().is_some_and(|e| e.starts_with("TRYAGAIN")),
        "the transaction is refused: {reply:?}"
    );
}

/// `SCRIPT LOAD` during an atomic slot migration's handoff is answered at
/// once (#528). The pause does not hold it (#518), and it used to wait the
/// handoff out in the write gate instead, in a sleep loop on its worker
/// thread: on io_uring every other connection of that thread waited with
/// it. The destination's `TAKEOVER` waits 3 s, so the handoff lasts that
/// long; a write is still held for all of it.
#[cfg(feature = "lua")]
#[test]
fn script_load_during_a_slot_handoff_is_answered_at_once() {
    let (nodes, _) = form_cluster_of(vec![
        Node::start(&[]),
        Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_DELAY_MS", "3000")]),
    ]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "10000",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let key = key_in(0..=1000, "handoff");
    assert!(src.conn().cmd(&["SET", &key, "5"]).is_ok());

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    wait_until(
        "the handoff to hold writes for the TAKEOVER",
        Duration::from_secs(60),
        || dst.log().contains("(test) TAKEOVER waits"),
    );
    let write =
        patient_commands_in_background(src.port, Duration::from_secs(30), &[&["SET", &key, "6"]]);
    let started = Instant::now();
    let sha = src.conn().cmd(&["SCRIPT", "LOAD", "return 528"]);
    let took = started.elapsed();
    let finished = write.is_finished();
    assert_eq!(sha.text().len(), 40, "SCRIPT LOAD: {sha:?}");
    assert!(
        took < Duration::from_millis(1000),
        "SCRIPT LOAD waited {took:?} for the handoff"
    );
    assert!(!finished, "a write was not held by the handoff");

    wait_import_completed(dst, &task_id);
    let reply = write.join().unwrap();
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "the held write is sent on: {reply:?}"
    );
    assert_eq!(dst.conn().cmd(&["GET", &key]).text(), "5");
    let r = src.conn().cmd(&["EVALSHA", &sha.text(), "0"]);
    assert_eq!(r.int(), 528, "{r:?}");
}

/// `MULTI`, the commands `queued` makes of a key holding "5", and `EXEC`,
/// held up between its routing and its gates until an atomic slot
/// migration's handoff holds writes: `EXEC`'s reply. The destination's
/// `TAKEOVER` waits 1.5 s (`KIVIDB_TEST_TAKEOVER_DELAY_MS`), so the handoff
/// holds writes for that long. The key is the destination's afterwards,
/// unchanged.
fn exec_reaching_its_gates_during_a_slot_handoff(
    queued: impl FnOnce(&str) -> Vec<Vec<&str>>,
) -> Resp {
    let key = key_in(0..=1000, "handoff");
    exec_on_key_reaching_its_gates_during_a_slot_handoff(&key, &[], &queued(&key), |_| {})
}

/// [`exec_reaching_its_gates_during_a_slot_handoff`], for `key` (in slots
/// 0 to 1000), with the `setup` commands run on the source once the key
/// holds "5", and `afterwards` given the destination once it has the slots.
/// Only a command that names `key` itself holds `EXEC` up.
fn exec_on_key_reaching_its_gates_during_a_slot_handoff(
    key: &str,
    setup: &[Vec<&str>],
    queued: &[Vec<&str>],
    afterwards: impl FnOnce(&Node),
) -> Resp {
    exec_reaching_its_gates_during_a_slot_handoff_on(
        &[],
        HandoffOrder::ExecFirst,
        key,
        setup,
        &[],
        queued,
        afterwards,
    )
}

/// Which comes first in [`exec_reaching_its_gates_during_a_slot_handoff_on`]:
/// the transaction, held once it is routed, or the import.
#[derive(Clone, Copy, PartialEq)]
enum HandoffOrder {
    /// The transaction is held, then the import is asked for. On the Tokio
    /// loop only: on io_uring, a command held at `routed` holds its whole
    /// worker thread, and the import's `CLUSTER SYNCSLOTS START`, when the
    /// kernel hands its connection to that worker, is never read. The
    /// handoff never begins, and the transaction is never let go.
    ExecFirst,
    /// The import is asked for and held on the source's migration thread
    /// before writes are paused (the failpoint `handoff-pausing`), then the
    /// transaction is held, then the handoff goes on. Nothing from there to
    /// the `TAKEOVER` needs a connection to the source: for both I/O models.
    ImportFirst,
}

/// [`exec_on_key_reaching_its_gates_during_a_slot_handoff`], on nodes
/// started with `args`, in the `order` given, with the commands `before`
/// sent ahead of `MULTI` (a `WATCH`) on the same connection.
fn exec_reaching_its_gates_during_a_slot_handoff_on(
    args: &[&str],
    order: HandoffOrder,
    key: &str,
    setup: &[Vec<&str>],
    before: &[Vec<&str>],
    queued: &[Vec<&str>],
    afterwards: impl FnOnce(&Node),
) -> Resp {
    let key = key.to_string();
    let failpoints = match order {
        HandoffOrder::ExecFirst => "routed",
        HandoffOrder::ImportFirst => "routed,handoff-pausing",
    };
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", failpoints),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let (nodes, _) = form_cluster_of(vec![
        Node::start_with_env(args, &env),
        Node::start_with_env(args, &[("KIVIDB_TEST_TAKEOVER_DELAY_MS", "1500")]),
    ]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "10000",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let set = commands_in_background(src.port, &[&["SET", &key, "5"]]);
    std::fs::remove_file(routed_and_held(src, 1)).unwrap();
    assert!(set.join().unwrap().is_ok());
    for args in setup {
        let r = src.conn().cmd(args);
        assert!(r.err().is_none(), "{args:?}: {r:?}");
    }

    let mut commands = before.to_vec();
    commands.push(vec!["MULTI"]);
    commands.extend(queued.iter().cloned());
    commands.push(vec!["EXEC"]);
    let commands: Vec<&[&str]> = commands.iter().map(Vec::as_slice).collect();
    let import = || {
        dst.conn()
            .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
            .text()
    };
    let (exec, held, task_id) = match order {
        HandoffOrder::ExecFirst => {
            let exec = commands_in_background(src.port, &commands);
            let held = routed_and_held(src, 2);
            (exec, held, import())
        }
        HandoffOrder::ImportFirst => {
            let task_id = import();
            let pausing = src.dir.join("failpoint.handoff-pausing.1");
            wait_until(
                "the handoff to be about to pause writes",
                Duration::from_secs(60),
                || pausing.exists(),
            );
            let exec = commands_in_background(src.port, &commands);
            let held = routed_and_held(src, 2);
            std::fs::remove_file(pausing).unwrap();
            (exec, held, task_id)
        }
    };
    wait_until(
        "the handoff to hold writes for the TAKEOVER",
        Duration::from_secs(60),
        || dst.log().contains("(test) TAKEOVER waits"),
    );
    std::fs::remove_file(held).unwrap();
    let reply = exec.join().unwrap();
    wait_import_completed(dst, &task_id);
    assert_eq!(dst.conn().cmd(&["GET", &key]).text(), "5");
    afterwards(dst);
    reply
}

/// [`commands_in_background`], on a connection that waits up to
/// `patience` for each reply: for a command held for longer than a reply
/// is otherwise waited for.
fn patient_commands_in_background(
    port: u16,
    patience: Duration,
    commands: &[&[&str]],
) -> std::thread::JoinHandle<Resp> {
    let commands: Vec<Vec<String>> = commands
        .iter()
        .map(|args| args.iter().map(|a| a.to_string()).collect())
        .collect();
    std::thread::spawn(move || {
        let mut conn = Conn::connect(port);
        conn.stream.set_read_timeout(Some(patience)).unwrap();
        let mut last = None;
        for args in &commands {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            last = Some(conn.cmd(&refs));
        }
        last.unwrap()
    })
}

/// `args` on `node`, which holds a command that names one of its stalled
/// keys at the failpoint `routed` (as its `hit`th): let it go on.
fn run_past_the_stall(node: &Node, hit: u32, args: &[&str]) -> Resp {
    let reply = commands_in_background(node.port, &[args]);
    std::fs::remove_file(routed_and_held(node, hit)).unwrap();
    reply.join().unwrap()
}

/// Every node's log, for a test that failed.
fn all_logs(nodes: &[&Node]) -> String {
    nodes
        .iter()
        .map(|n| format!("==== node {}\n{}", n.port, n.log()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// An atomic slot migration that takes every slot the source has, whose
/// destination's claim reaches the source before its answer to the
/// `TAKEOVER` (held back 8 s, `KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS`). The
/// source, left with no slots, follows the destination as a replica, and
/// that ends the handoff's pause. A write routed on the source before the
/// handoff, and held up before the write gate until then, is sent on with
/// `-MOVED`. It used to run on the source, acknowledged, and was lost when
/// the source resynced from the destination (#337). It waits at the
/// failpoint `routed` (`KIVIDB_TEST_STALL_KEYS`).
///
/// The source, resynced, has the destination's keys, and keeps them when
/// the `TAKEOVER`'s answer comes. It used to delete the keys of the slots
/// it had handed over then, every key here, from the dataset it had just
/// been sent (#348).
#[test]
fn a_write_routed_before_a_handoff_whose_claim_came_first_is_sent_on() {
    let key = key_in(0..=8191, "drained");
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let (nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(&[], &env),
        Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_REPLY_DELAY_MS", "8000")]),
    ]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let logs = || all_logs(&[src, dst]);
    // The source waits for the TAKEOVER's answer longer than it is held back.
    let r = src.conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "30000",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let slot = slot_of(&key).to_string();
    assert!(run_past_the_stall(src, 1, &["SET", &key, "5"]).is_ok());
    // More keys, which no stall holds.
    let others: Vec<String> = (0..)
        .map(|i| format!("kept:{i}"))
        .filter(|k| (ranges[0].0..=ranges[0].1).contains(&slot_of(k)))
        .take(200)
        .collect();
    let sets: Vec<Vec<&str>> = others
        .iter()
        .map(|k| vec!["SET", k.as_str(), k.as_str()])
        .collect();
    assert!(src.conn().pipeline(&sets).iter().all(Resp::is_ok));

    let incr =
        patient_commands_in_background(src.port, Duration::from_secs(120), &[&["INCR", &key]]);
    let held = routed_and_held(src, 2);
    let (start, end) = (ranges[0].0.to_string(), ranges[0].1.to_string());
    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &start, &end])
        .text();
    wait_until(
        "the source to follow the destination, on its claim",
        Duration::from_secs(60),
        || src.log().contains("following it as a replica"),
    );
    assert!(
        !src.log().contains("handover of slots"),
        "the TAKEOVER was answered before the claim came: the test missed its window\n{}",
        logs()
    );
    // The source has the destination's dataset before the answer comes.
    wait_until(
        "the source to resync from the destination",
        Duration::from_secs(30),
        || src.log().contains("Full sync loaded"),
    );
    assert!(
        !src.log().contains("handover of slots"),
        "the TAKEOVER was answered before the source had resynced: the test missed its window\n{}",
        logs()
    );
    std::fs::remove_file(held).unwrap();
    let reply = incr.join().unwrap();
    let moved = format!("MOVED {slot} 127.0.0.1:{}", dst.port);
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&moved)),
        "the write is sent on: {reply:?}\n{}",
        logs()
    );
    assert!(
        dst.log()
            .contains("(test) the TAKEOVER's reply is held back"),
        "the failpoint was never reached\n{}",
        logs()
    );
    wait_import_completed(dst, &task_id);
    assert_eq!(dst.conn().cmd(&["GET", &key]).text(), "5");

    // The source has had the TAKEOVER's answer, and is done with it.
    wait_until(
        "the source to finish its side of the migration",
        Duration::from_secs(60),
        || src.log().contains("migrated to"),
    );
    let keys_of = |node: &Node| {
        let mut keys: Vec<String> = node
            .conn()
            .cmd(&["KEYS", "*"])
            .array()
            .iter()
            .map(Resp::text)
            .collect();
        keys.sort();
        keys
    };
    let theirs = keys_of(dst);
    assert_eq!(theirs.len(), others.len() + 1, "{theirs:?}");
    let ours = keys_of(src);
    assert!(
        ours == theirs,
        "the source, a replica of the destination, has {} of its {} keys\n{}",
        ours.len(),
        theirs.len(),
        logs()
    );
}

/// A manual failover: the old master follows the promoted replica once it
/// hears of its claim, and that ends the pause the failover held writes
/// with. A write routed on the old master before the failover, and held up
/// before the write gate until then, is sent on with `-MOVED`. It used to
/// run on the old master, acknowledged, and was lost when it resynced from
/// the new one (#337).
#[test]
fn a_write_routed_before_a_manual_failover_is_sent_on_not_run_on_the_old_master() {
    let key = key_in(0..=5000, "failover");
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let (nodes, _) = form_cluster_of(vec![
        Node::start_with_env(&[], &env),
        Node::start(&[]),
        Node::start(&[]),
    ]);
    let replica = add_replica(&nodes, &nodes[0]);
    let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
    wait_cluster_ok(&all, 4);
    let master = &nodes[0];
    let slot = slot_of(&key).to_string();
    assert!(run_past_the_stall(master, 1, &["SET", &key, "5"]).is_ok());

    let incr =
        patient_commands_in_background(master.port, Duration::from_secs(120), &[&["INCR", &key]]);
    let held = routed_and_held(master, 2);
    // As `manual_failover_swaps_roles_without_losing_acknowledged_writes`:
    // a failover given up in time, on a busy machine, is asked again.
    let mut promoted = false;
    for attempt in 1..=3 {
        let reply = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
        assert!(reply.is_ok(), "CLUSTER FAILOVER {attempt}: {reply:?}");
        promoted = (0..150).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            replica.is_master()
        });
        if promoted {
            break;
        }
    }
    assert!(promoted, "the replica was not promoted\n{}", all_logs(&all));
    wait_until(
        "the old master to follow the new one, on its claim",
        Duration::from_secs(30),
        || master.log().contains("following it as a replica"),
    );
    std::fs::remove_file(held).unwrap();
    let reply = incr.join().unwrap();
    let moved = format!("MOVED {slot} 127.0.0.1:{}", replica.port);
    assert!(
        reply.err().is_some_and(|e| e.starts_with(&moved)),
        "the write is sent on: {reply:?}\n{}",
        all_logs(&all)
    );
    assert_eq!(replica.conn().cmd(&["GET", &key]).text(), "5");
}

/// A write routed here before `remove` took its slot from this node, and
/// held up before the write gate until then, is refused: no node is
/// serving the slot, in this one's view. It used to run, here (#337). Once
/// `restore` gives the slot back, the key is as it was. With
/// `key_there_before` false the node holds no key when `remove` runs
/// (FLUSHSLOTS refuses otherwise, #552), and the write is the key's first.
fn a_write_routed_before_its_slot_was_removed(
    remove: &[&str],
    restore: &[&str],
    key_there_before: bool,
) {
    let key = key_in(0..=16383, "removed");
    let slot = slot_of(&key).to_string();
    let env = [
        ("KIVIDB_TEST_FAILPOINTS", "routed"),
        ("KIVIDB_TEST_STALL_KEYS", key.as_str()),
    ];
    let (nodes, _) = form_cluster_of(vec![Node::start_with_env(&[], &env)]);
    let node = &nodes[0];
    let with_slot = |args: &[&str]| -> Vec<String> {
        args.iter()
            .map(|a| {
                if *a == "{slot}" {
                    slot.clone()
                } else {
                    a.to_string()
                }
            })
            .collect()
    };
    let mut hit = 1;
    if key_there_before {
        assert!(run_past_the_stall(node, hit, &["SET", &key, "5"]).is_ok());
        hit += 1;
    }

    let write: &[&str] = if key_there_before {
        &["INCR", &key]
    } else {
        &["SET", &key, "6"]
    };
    let incr = commands_in_background(node.port, &[write]);
    let held = routed_and_held(node, hit);
    let remove = with_slot(remove);
    let refs: Vec<&str> = remove.iter().map(String::as_str).collect();
    let r = node.conn().cmd(&refs);
    assert!(r.is_ok(), "{refs:?}: {r:?}");
    std::fs::remove_file(held).unwrap();
    let reply = incr.join().unwrap();
    assert!(
        reply.err().is_some_and(|e| e.starts_with("CLUSTERDOWN")),
        "the write is refused: {reply:?}\n{}",
        node.log()
    );

    let restore = with_slot(restore);
    let refs: Vec<&str> = restore.iter().map(String::as_str).collect();
    let r = node.conn().cmd(&refs);
    assert!(r.is_ok(), "{refs:?}: {r:?}");
    wait_cluster_ok(&[node], 1);
    let got = run_past_the_stall(node, hit + 1, &["GET", &key]);
    if key_there_before {
        assert_eq!(got.text(), "5");
    } else {
        assert_eq!(got, Resp::Nil);
    }
}

#[test]
fn a_write_routed_before_delslots_took_its_slot_is_refused() {
    a_write_routed_before_its_slot_was_removed(
        &["CLUSTER", "DELSLOTS", "{slot}"],
        &["CLUSTER", "ADDSLOTS", "{slot}"],
        true,
    );
}

#[test]
fn a_write_routed_before_flushslots_is_refused() {
    a_write_routed_before_its_slot_was_removed(
        &["CLUSTER", "FLUSHSLOTS"],
        &["CLUSTER", "ADDSLOTSRANGE", "0", "16383"],
        false,
    );
}

/// CLUSTER FLUSHSLOTS gives up only this node's own slots, and refuses
/// while the node holds keys, as in Redis. It used to unassign every slot
/// in this node's view, the other masters' too, keys or not, and the node
/// went to `cluster_state:fail` (#552).
#[test]
fn flushslots_gives_up_only_this_nodes_slots_and_needs_an_empty_db() {
    let (nodes, ranges) = form_cluster(2);
    let (a, b) = (&nodes[0], &nodes[1]);
    let key = key_in(ranges[1].0..=ranges[1].1, "kept");
    assert!(b.conn().cmd(&["SET", &key, "v"]).is_ok());

    // `b` holds a key: refused, and nothing changes.
    let r = b.conn().cmd(&["CLUSTER", "FLUSHSLOTS"]);
    assert_eq!(
        r.err(),
        Some("ERR DB must be empty to perform CLUSTER FLUSHSLOTS."),
        "{r:?}"
    );
    assert_eq!(b.cluster_info("cluster_slots_assigned"), "16384");
    assert_eq!(b.conn().cmd(&["GET", &key]).text(), "v");

    // `a` holds none: its own slots go, `b`'s stay mapped.
    assert!(a.conn().cmd(&["CLUSTER", "FLUSHSLOTS"]).is_ok());
    assert_eq!(
        a.cluster_info("cluster_slots_assigned"),
        (ranges[1].1 - ranges[1].0 + 1).to_string()
    );
    let slots = a.conn().cmd(&["CLUSTER", "SLOTS"]);
    assert_eq!(slots.array().len(), 1, "{slots:?}");
    assert_eq!(slots.array()[0].array()[0].int(), ranges[1].0 as i64);
    assert_eq!(slots.array()[0].array()[1].int(), ranges[1].1 as i64);
    // `b` serves its slots as before.
    assert_eq!(b.cluster_info("cluster_state"), "ok");
    assert_eq!(b.conn().cmd(&["GET", &key]).text(), "v");
}

/// CLUSTER ADDSLOTS and ADDSLOTSRANGE check every slot before they claim
/// any, as in Redis: one busy slot claims none. The slots before it used
/// to stay claimed in memory, not saved to nodes.conf, with `cluster_state`
/// and the slot counts stale (#553).
#[test]
fn addslots_that_fail_claim_nothing() {
    let mut node = Node::start(&[]);
    let mut c = node.conn();
    assert!(c.cmd(&["CLUSTER", "ADDSLOTS", "200"]).is_ok());
    let busy = Some("ERR Slot 200 is already busy");
    let r = c.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "99", "150", "250"]);
    assert_eq!(r.err(), busy, "{r:?}");
    let r = c.cmd(&["CLUSTER", "ADDSLOTS", "1", "2", "200"]);
    assert_eq!(r.err(), busy, "{r:?}");
    let twice = Some("ERR Slot 5 specified multiple times");
    let r = c.cmd(&["CLUSTER", "ADDSLOTS", "5", "6", "5"]);
    assert_eq!(r.err(), twice, "{r:?}");
    let r = c.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "9", "5", "20"]);
    assert_eq!(r.err(), twice, "{r:?}");
    let r = c.cmd(&["CLUSTER", "ADDSLOTSRANGE", "10", "5"]);
    assert_eq!(
        r.err(),
        Some("ERR start slot number 10 is greater than end slot number 5"),
        "{r:?}"
    );
    assert_eq!(node.cluster_info("cluster_slots_assigned"), "1");
    // And after a restart, from nodes.conf, the same.
    node.restart();
    assert_eq!(node.cluster_info("cluster_slots_assigned"), "1");
    let mut c = node.conn();
    assert!(
        c.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "199", "201", "16383"])
            .is_ok()
    );
    wait_cluster_ok(&[&node], 1);
}

/// SET-CONFIG-EPOCH, BUMPEPOCH, COUNT-FAILURE-REPORTS and GETKEYSINSLOT
/// answer as in Redis (#563).
#[test]
fn cluster_admin_commands_answer_as_redis_does() {
    // SET-CONFIG-EPOCH only on a fresh node, and BUMPEPOCH's `STILL`.
    let lone = Node::start(&[]);
    let mut c = lone.conn();
    let r = c.cmd(&["CLUSTER", "SET-CONFIG-EPOCH", "-1"]);
    assert_eq!(r.err(), Some("ERR Invalid config epoch specified: -1"));
    assert!(c.cmd(&["CLUSTER", "SET-CONFIG-EPOCH", "3"]).is_ok());
    let r = c.cmd(&["CLUSTER", "SET-CONFIG-EPOCH", "4"]);
    assert_eq!(r.err(), Some("ERR Node config epoch is already non-zero"));
    assert_eq!(c.cmd(&["CLUSTER", "BUMPEPOCH"]).text(), "STILL 3");
    assert_eq!(lone.cluster_info("cluster_my_epoch"), "3");

    // BUMPEPOCH gives a fresh node a config epoch, once.
    let fresh = Node::start(&[]);
    let mut f = fresh.conn();
    let bumped = f.cmd(&["CLUSTER", "BUMPEPOCH"]).text();
    let epoch = bumped
        .strip_prefix("BUMPED ")
        .unwrap_or_else(|| panic!("{bumped}"))
        .to_string();
    assert_ne!(epoch, "0");
    assert_eq!(fresh.cluster_info("cluster_my_epoch"), epoch);
    assert_eq!(
        f.cmd(&["CLUSTER", "BUMPEPOCH"]).text(),
        format!("STILL {epoch}")
    );

    // In a cluster.
    let (nodes, ranges) = form_cluster(2);
    let (a, b) = (&nodes[0], &nodes[1]);
    let mut c = a.conn();
    let r = c.cmd(&["CLUSTER", "SET-CONFIG-EPOCH", "9"]);
    assert_eq!(
        r.err(),
        Some(
            "ERR The user can assign a config epoch only when the node does not know any other node."
        )
    );
    assert_eq!(
        c.cmd(&["CLUSTER", "COUNT-FAILURE-REPORTS", &b.id()]).int(),
        0
    );
    let unknown = "0123456789012345678901234567890123456789";
    let r = c.cmd(&["CLUSTER", "COUNT-FAILURE-REPORTS", unknown]);
    let expected = format!("ERR Unknown node {unknown}");
    assert_eq!(r.err(), Some(expected.as_str()));
    let r = c.cmd(&["CLUSTER", "COUNT-FAILURE-REPORTS", "nonsense"]);
    assert_eq!(r.err(), Some("ERR Unknown node nonsense"));

    // GETKEYSINSLOT with a count of 0 is an empty array.
    let key = key_in(ranges[0].0..=ranges[0].1, "gk");
    let slot = slot_of(&key).to_string();
    assert!(c.cmd(&["SET", &key, "v"]).is_ok());
    let none = c.cmd(&["CLUSTER", "GETKEYSINSLOT", &slot, "0"]);
    assert_eq!(none, Resp::Array(vec![]));
    assert_eq!(
        c.cmd(&["CLUSTER", "GETKEYSINSLOT", &slot, "1"]),
        Resp::Array(vec![Resp::Bulk(key.clone().into_bytes())])
    );
    let r = c.cmd(&["CLUSTER", "GETKEYSINSLOT", &slot, "-1"]);
    assert_eq!(r.err(), Some("ERR Invalid slot or number of keys"));
}

/// The destination gets to the `TAKEOVER` only after the source has
/// stopped waiting for its answer, as a destination does that is too busy
/// (#278). The source asks it, and it promises not to take the slots in
/// that attempt; the source gives the attempt up and takes writes again,
/// and the late `TAKEOVER` is refused. The next attempt moves the slots.
/// 900 ms: after the source's 300 ms, and before the destination's next
/// attempt (1 s after the source gave up). The late `TAKEOVER` used to take
/// the slots over then, with what had arrived of them deleted already.
#[test]
fn a_takeover_that_comes_after_the_write_pause_timeout_loses_no_acknowledged_write() {
    a_handoff_whose_takeover_goes_unanswered(("KIVIDB_TEST_TAKEOVER_DELAY_MS", "900"));
}

/// The destination takes the slots over, but neither its answer to the
/// `TAKEOVER` nor its claim reaches the source in time (its bus is muted
/// for 1.2 s) (#278). The source asks it over a connection of its own,
/// learns that the slots are taken, and hands them over.
#[test]
fn a_takeover_whose_answer_is_lost_loses_no_acknowledged_write() {
    a_handoff_whose_takeover_goes_unanswered(("KIVIDB_TEST_TAKEOVER_LOST_MS", "1200"));
}

/// A migration that cannot finish — here because it is cancelled while the
/// source is still sending — leaves the slots, and every key, where they were.
#[test]
fn a_cancelled_slot_migration_leaves_the_source_intact() {
    let (nodes, _) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let mut s = src.conn();
    let big = "x".repeat(20_000);
    let mut inside: Vec<String> = Vec::new();
    for i in 0..6000 {
        let key = format!("big:{i}");
        if slot_of(&key) <= 4000 {
            assert!(s.cmd(&["SET", &key, &big]).is_ok());
            inside.push(key);
        }
    }

    let mut d = dst.conn();
    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "4000"])
        .text();
    // The same slots cannot be imported twice at once.
    let again = d.cmd(&["CLUSTER", "MIGRATION", "IMPORT", "100", "200"]);
    let cancelled = d
        .cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ID", &task_id])
        .int();
    // The task's state on a node, or "" where the node has not heard of it:
    // a cancel can arrive before the source was ever asked to start.
    let state = |c: &mut Conn| {
        let status = c.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
        match status.array().first() {
            Some(task) => task_field(task, "state").text(),
            None => String::new(),
        }
    };
    if cancelled == 0 {
        // The machine was quick enough to finish first; nothing to check.
        assert_eq!(state(&mut d), "completed");
        return;
    }
    assert!(
        again
            .err()
            .is_some_and(|e| e.contains("already in progress")),
        "{again:?}"
    );
    wait_until("the import to stop", Duration::from_secs(20), || {
        state(&mut d) == "canceled"
    });
    wait_until("the source to stop", Duration::from_secs(20), || {
        state(&mut s) != "in_progress"
    });
    let on_src = state(&mut s);
    assert!(on_src.is_empty() || on_src == "canceled", "{on_src}");

    // The source still owns and serves everything, and takes writes again.
    for key in inside.iter().step_by(13) {
        assert_eq!(s.cmd(&["STRLEN", key]).int(), 20_000, "{key}");
    }
    assert!(s.cmd(&["SET", &inside[0], "writable"]).is_ok());
    // The destination holds none of it and still redirects.
    wait_until(
        "the partial import to be dropped",
        Duration::from_secs(20),
        || {
            inside.iter().step_by(13).all(|key| {
                let slot = slot_of(key).to_string();
                d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int() == 0
            })
        },
    );
    let reply = d.cmd(&["GET", &inside[0]]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
    assert_eq!(src.cluster_info("cluster_state"), "ok");
}

#[test]
fn slot_migration_refuses_what_it_cannot_do() {
    let (nodes, _) = form_cluster(3);
    let mut c = nodes[0].conn();
    let err = |r: Resp| match r {
        Resp::Error(e) => e,
        other => panic!("expected an error, got {other:?}"),
    };

    // Slots this node already owns.
    let own = err(c.cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "10"]));
    assert!(own.contains("already own"), "{own}");
    // Slots owned by two different nodes.
    let both = err(c.cmd(&["CLUSTER", "MIGRATION", "IMPORT", "10000", "12000"]));
    assert!(both.contains("more than one node"), "{both}");
    // Malformed ranges.
    for bad in [
        vec![],
        vec!["5"],
        vec!["10", "5"],
        vec!["0", "16384"],
        vec!["0", "x"],
        vec!["6000", "6100", "6050", "6200"],
    ] {
        let mut cmd = vec!["CLUSTER", "MIGRATION", "IMPORT"];
        cmd.extend(bad);
        assert!(c.cmd(&cmd).err().is_some(), "{cmd:?}");
    }

    // Nothing running: nothing to cancel, nothing to report.
    assert_eq!(c.cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ALL"]).int(), 0);
    let all = c.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ALL"]);
    assert_eq!(all.array().len(), 0);
    let id = "0".repeat(40);
    let one = c.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &id]);
    assert_eq!(one.array().len(), 0);
    assert!(c.cmd(&["CLUSTER", "MIGRATION", "CANCEL"]).err().is_some());

    // The node-to-node half is refused for a task that does not exist.
    let apply = c.cmd(&["CLUSTER", "SYNCSLOTS", "APPLY", &id, "SET", "k", "v"]);
    assert!(apply.err().is_some(), "{apply:?}");
    let takeover = c.cmd(&["CLUSTER", "SYNCSLOTS", "TAKEOVER", &id]);
    assert!(takeover.err().is_some(), "{takeover:?}");
    // And nothing above disturbed the cluster.
    assert_eq!(nodes[0].cluster_info("cluster_slots_assigned"), "16384");
    assert_eq!(nodes[0].cluster_info("cluster_state"), "ok");
}

/// `ASKING` holds for the command after it, though that one waits for its value
/// on disk and is dispatched again.
#[test]
#[cfg(debug_assertions)]
fn asking_lasts_until_a_value_is_back_from_disk() {
    let (nodes, _) = form_cluster(3);
    let (mut s, mut d) = (nodes[0].conn(), nodes[1].conn());
    let (src, dst) = (nodes[0].id(), nodes[1].id());
    let key = key_in(0..=100, "k");
    let slot = slot_of(&key).to_string();
    let importing = d.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src]);
    assert!(importing.is_ok(), "{importing:?}");
    let migrating = s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst]);
    assert!(migrating.is_ok(), "{migrating:?}");
    assert!(d.cmd(&["ASKING"]).is_ok());
    assert!(d.cmd(&["SET", &key, "v"]).is_ok());
    let on_disk = |d: &mut Conn| {
        assert_eq!(d.cmd(&["DEBUG", "TIER", "DEMOTE", &key]).int(), 1);
        assert!(d.cmd(&["ASKING"]).is_ok());
    };
    on_disk(&mut d);
    assert_eq!(d.cmd(&["GET", &key]).text(), "v");
    on_disk(&mut d);
    assert_eq!(d.cmd(&["APPEND", &key, "!"]).int(), 2);
    on_disk(&mut d);
    assert!(d.cmd(&["MULTI"]).is_ok());
    d.cmd(&["GET", &key]);
    assert_eq!(d.cmd(&["EXEC"]).array()[0].text(), "v!");
    // For that one command only, answered or not.
    let moved_now = |d: &mut Conn| {
        let moved = d.cmd(&["GET", &key]);
        assert!(
            moved.err().is_some_and(|e| e.starts_with("MOVED")),
            "{moved:?}"
        );
    };
    moved_now(&mut d);
    for command in [
        vec!["GET", &key],
        #[cfg(feature = "lua")]
        vec!["EVAL", "return redis.call('GET',KEYS[1])", "1", &key],
        #[cfg(not(feature = "lua"))]
        vec!["GETRANGE", &key, "0", "-1"],
    ] {
        assert!(d.cmd(&["DEBUG", "TIER", "FAIL", "1"]).is_ok());
        on_disk(&mut d);
        let failed = d.cmd(&command);
        assert!(
            failed.err().is_some_and(|e| e.starts_with("IOERR")),
            "{failed:?}"
        );
        moved_now(&mut d);
        assert!(d.cmd(&["ASKING"]).is_ok());
        assert_eq!(d.cmd(&command).text(), "v!");
    }
}

/// Writes that reach the destination of an import while the values of their
/// keys are on its disk: each waits there for its value, and is applied once,
/// there and on the destination's replica.
#[test]
#[cfg(debug_assertions)]
fn an_import_applies_writes_to_values_on_disk() {
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_HANDOFF_DELAY_MS", "10000")]);
    let (nodes, _) = form_cluster_of(vec![src, Node::start(&[]), Node::start(&[])]);
    let replica = add_replica_with(&nodes, &nodes[1], &[], &[]);
    let (mut s, mut d, mut r) = (nodes[0].conn(), nodes[1].conn(), replica.conn());
    let tag = key_in(0..=100, "t");
    let on = |line: &str| -> Vec<String> {
        let words = line.split(' ');
        words
            .map(|w| w.replace('@', &format!("{{{tag}}}")))
            .collect()
    };
    let run = |conn: &mut Conn, line: &str| {
        let words = on(line);
        conn.cmd(&words.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let made = [
        "SET @s hello",
        "RPUSH @l 1 2 3",
        "RPUSH @m 4",
        "SADD @from x y",
        "SADD @to z",
        "HSET @plain f v",
        "SET @gone 1",
    ];
    for line in made {
        let reply = run(&mut s, line);
        assert!(!matches!(reply, Resp::Error(_)), "{line}: {reply:?}");
    }
    let index = "FT.CREATE idx ON HASH PREFIX 1 @doc SCHEMA f TAG";
    let reply = run(&mut d, index);
    assert!(reply.is_ok(), "{reply:?}");
    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until("the keys to be there", Duration::from_secs(30), || {
        nodes[1].conn().cmd(&["DBSIZE"]).int() == made.len() as i64
    });
    let went = run(&mut d, "DEBUG TIER DEMOTE @s @l @m @from @to @plain @gone");
    assert_eq!(went.int(), made.len() as i64);
    assert!(d.cmd(&["DEBUG", "TIER", "SLOW", "50"]).is_ok());

    let writes = [
        "APPEND @s !",
        "LMOVE @l @m LEFT RIGHT",
        "LPOP @l",
        "SMOVE @from @to x",
        "RENAME @plain @doc1",
        "DEL @gone",
        "RPUSH @l 9",
    ];
    for line in writes {
        let reply = run(&mut s, line);
        assert!(!matches!(reply, Resp::Error(_)), "{line}: {reply:?}");
    }
    wait_import_completed(&nodes[1], &task_id);

    let sorted = |reply: Resp| {
        let mut items: Vec<String> = reply.array().iter().map(Resp::text).collect();
        items.sort();
        items.join(" ")
    };
    assert_eq!(run(&mut d, "GET @s").text(), "hello!");
    assert_eq!(sorted(run(&mut d, "LRANGE @l 0 -1")), "3 9");
    assert_eq!(sorted(run(&mut d, "LRANGE @m 0 -1")), "1 4");
    assert_eq!(sorted(run(&mut d, "SMEMBERS @from")), "y");
    assert_eq!(sorted(run(&mut d, "SMEMBERS @to")), "x z");
    assert_eq!(run(&mut d, "HGET @doc1 f").text(), "v");
    assert_eq!(run(&mut d, "EXISTS @plain @gone").int(), 0);
    assert!(d.cmd(&["DEBUG", "TIER", "PROMOTED"]).int() >= 5);
    let digest = "DEBUG DIGEST-VALUE @s @l @m @from @to @doc1 @plain @gone";
    let there = format!("{:?}", run(&mut d, digest));
    wait_until(
        "the replica to have the same",
        Duration::from_secs(20),
        || format!("{:?}", run(&mut r, digest)) == there,
    );
    // Sent on once: not also when it was sent back to wait for its value.
    assert_eq!(calls_of(&replica, "rename"), 1);
}

/// Redis's reply to an atomic slot migration of a slot in a legacy one.
const NOT_STABLE: &str = "all slot states must be STABLE to start a slot migration task.";

/// An atomic slot import (`CLUSTER MIGRATION IMPORT`) and a legacy one
/// (`CLUSTER SETSLOT IMPORTING` / `MIGRATING` and `MIGRATE`) refuse each
/// other's slots (#755). The import counted the keys a `MIGRATE` or an
/// `ASKING` client wrote meanwhile as its own, and deleted them if it did
/// not complete: they may be the only copy.
///
/// Here, an import of a slot in a legacy migration: the destination
/// refuses it while the slot is `IMPORTING` there; the source refuses to
/// start it while the slot is `MIGRATING` there, and the import tries again
/// until it is `STABLE`, then completes.
#[test]
fn an_atomic_import_is_refused_on_a_slot_in_a_legacy_migration() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let slot = ranges[0].0 + 10;
    let slot_s = slot.to_string();
    let wider = (slot + 5).to_string();
    let key = key_in(slot..=slot, "legacy");
    let mut s = src.conn();
    let mut d = dst.conn();
    assert!(s.cmd(&["SET", &key, "v"]).is_ok());

    // The destination: the slot is IMPORTING there.
    assert!(
        d.cmd(&["CLUSTER", "SETSLOT", &slot_s, "IMPORTING", &src_id])
            .is_ok()
    );
    for (a, b) in [(&slot_s, &slot_s), (&ranges[0].0.to_string(), &wider)] {
        // Redis's reply, byte for byte.
        let refused = d.cmd(&["CLUSTER", "MIGRATION", "IMPORT", a, b]);
        assert_eq!(
            refused.err(),
            Some(&*format!("ERR {NOT_STABLE}")),
            "{refused:?}"
        );
    }
    assert_eq!(
        d.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ALL"])
            .array()
            .len(),
        0
    );
    assert!(d.cmd(&["CLUSTER", "SETSLOT", &slot_s, "STABLE"]).is_ok());

    // The source: the slot is MIGRATING there. The import is taken, and
    // its attempts are refused by the source until the slot is STABLE.
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot_s, "MIGRATING", &dst_id])
            .is_ok()
    );
    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &slot_s, &slot_s])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the source to refuse the import",
        Duration::from_secs(30),
        || {
            let status = d.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
            status
                .array()
                .first()
                .is_some_and(|task| task_field(task, "last_error").text().contains(NOT_STABLE))
        },
    );
    // The source has no task, still owns the slot, and serves the key.
    assert_eq!(
        s.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ALL"])
            .array()
            .len(),
        0
    );
    assert_eq!(s.cmd(&["GET", &key]).text(), "v");
    assert!(s.cmd(&["CLUSTER", "SETSLOT", &slot_s, "STABLE"]).is_ok());

    wait_import_completed(dst, &task_id);
    assert_eq!(d.cmd(&["GET", &key]).text(), "v");
}

/// No form of `CLUSTER SETSLOT` changes a slot that an atomic slot
/// migration is moving, on either side, as in Redis (#755): `IMPORTING`
/// on the destination would have let `MIGRATE` and `ASKING` clients write
/// keys the import counted as its own, and deleted if it did not complete;
/// `MIGRATING` on the source would have sent keys on to the destination by
/// `MIGRATE`. Other slots are not held up, and the import completes.
#[test]
fn setslot_is_refused_on_a_slot_an_atomic_migration_is_moving() {
    let (nodes, ranges) = form_cluster_with_env(2, &[("KIVIDB_TEST_HANDOFF_DELAY_MS", "6000")]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let slot = ranges[0].0 + 10;
    let slot_s = slot.to_string();
    let other = (ranges[0].0 + 500).to_string();
    let key = key_in(slot..=slot, "atomic");
    let mut s = src.conn();
    let mut d = dst.conn();
    assert!(s.cmd(&["SET", &key, "v"]).is_ok());

    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &slot_s, &slot_s])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the source to wait before its handoff",
        Duration::from_secs(30),
        || src.log().contains("(test) the handoff of slots"),
    );

    let refused = |c: &mut Conn, args: &[&str]| {
        let mut cmd = vec!["CLUSTER", "SETSLOT", slot_s.as_str()];
        cmd.extend_from_slice(args);
        let reply = c.cmd(&cmd);
        assert!(
            reply
                .err()
                .is_some_and(|e| e.contains("active atomic slot migration")),
            "{cmd:?}: {reply:?}"
        );
    };
    // The destination, importing the slot.
    refused(&mut d, &["IMPORTING", &src_id]);
    refused(&mut d, &["STABLE"]);
    refused(&mut d, &["NODE", &dst_id]);
    refused(&mut d, &["NODE", &src_id]);
    // The source, exporting it.
    refused(&mut s, &["MIGRATING", &dst_id]);
    refused(&mut s, &["STABLE"]);
    refused(&mut s, &["NODE", &dst_id]);
    // A slot the migration does not move: as before.
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &other, "MIGRATING", &dst_id])
            .is_ok()
    );
    assert!(s.cmd(&["CLUSTER", "SETSLOT", &other, "STABLE"]).is_ok());

    wait_import_completed(dst, &task_id);
    assert_eq!(d.cmd(&["GET", &key]).text(), "v");
}

/// Once an atomic import is canceled and has stopped on both sides, a
/// legacy migration of its slots, as `redis-cli --cluster reshard` makes
/// one, goes ahead and moves every key (#755): the way Redis's error points
/// to.
#[test]
fn a_canceled_atomic_import_lets_a_legacy_migration_of_its_slots_begin() {
    let (nodes, ranges) = form_cluster_with_env(2, &[("KIVIDB_TEST_HANDOFF_DELAY_MS", "3000")]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let slot = ranges[0].0 + 10;
    let slot_s = slot.to_string();
    let key = key_in(slot..=slot, "both");
    let mut s = src.conn();
    let mut d = dst.conn();
    assert!(s.cmd(&["SET", &key, "v"]).is_ok());

    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &slot_s, &slot_s])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the source to wait before its handoff",
        Duration::from_secs(30),
        || src.log().contains("(test) the handoff of slots"),
    );
    let refused = d.cmd(&["CLUSTER", "SETSLOT", &slot_s, "IMPORTING", &src_id]);
    assert!(refused.err().is_some(), "{refused:?}");
    assert_eq!(
        d.cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ID", &task_id])
            .int(),
        1
    );
    let running = |c: &mut Conn| {
        let status = c.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id]);
        status
            .array()
            .first()
            .is_some_and(|task| task_field(task, "state").text() == "in_progress")
    };
    wait_until("the import to stop", Duration::from_secs(30), || {
        !running(&mut d)
    });
    wait_until("the source to stop", Duration::from_secs(30), || {
        !running(&mut s)
    });

    // The legacy migration, step by step.
    assert!(
        d.cmd(&["CLUSTER", "SETSLOT", &slot_s, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot_s, "MIGRATING", &dst_id])
            .is_ok()
    );
    // And no atomic import of the slot meanwhile.
    let again = d.cmd(&["CLUSTER", "MIGRATION", "IMPORT", &slot_s, &slot_s]);
    assert!(
        again.err().is_some_and(|e| e.contains(NOT_STABLE)),
        "{again:?}"
    );
    let port = dst.port.to_string();
    let reply = s.cmd(&["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS", &key]);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    assert!(
        d.cmd(&["CLUSTER", "SETSLOT", &slot_s, "NODE", &dst_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot_s, "NODE", &dst_id])
            .is_ok()
    );
    assert_eq!(d.cmd(&["GET", &key]).text(), "v");
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot_s]).int(), 0);
}

/// A slot taken over by another master without its keys being moved — here
/// with a bare `SETSLOT … NODE` on the other node — leaves nothing behind on
/// the node that lost it.
#[test]
fn keys_of_a_slot_lost_to_another_master_are_dropped() {
    let (nodes, ranges) = form_cluster(2);
    let (loser, winner) = (&nodes[0], &nodes[1]);
    let replica = add_replica(&nodes, loser);
    wait_cluster_ok(&[loser, winner, &replica], 3);

    let lost_key = key_in(ranges[0].0..=ranges[0].1, "lost");
    let slot = slot_of(&lost_key);
    let tagged: Vec<String> = (0..20).map(|i| format!("{{{lost_key}}}:{i}")).collect();
    let kept_key = (0..100_000)
        .map(|i| format!("kept:{i}"))
        .find(|k| slot_of(k) <= ranges[0].1 && slot_of(k) != slot)
        .unwrap();
    let mut l = loser.conn();
    for key in &tagged {
        assert!(l.cmd(&["SET", key, "v"]).is_ok());
    }
    assert!(l.cmd(&["SET", &kept_key, "v"]).is_ok());
    assert_eq!(l.cmd(&["WAIT", "1", "5000"]).int(), 1);

    // The other master claims the slot at a newer epoch.
    let mut w = winner.conn();
    let bumped = w.cmd(&["CLUSTER", "BUMPEPOCH"]);
    assert!(bumped.err().is_none(), "{bumped:?}");
    let r = w.cmd(&[
        "CLUSTER",
        "SETSLOT",
        &slot.to_string(),
        "NODE",
        &winner.id(),
    ]);
    assert!(r.is_ok(), "{r:?}");

    wait_until("the loser to redirect", Duration::from_secs(20), || {
        l.cmd(&["GET", &tagged[0]])
            .err()
            .is_some_and(|e| e.starts_with("MOVED"))
    });
    wait_until(
        "the lost keys to be dropped",
        Duration::from_secs(20),
        || {
            l.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot.to_string()])
                .int()
                == 0
        },
    );
    assert_eq!(l.cmd(&["DBSIZE"]).int(), 1);
    assert_eq!(l.cmd(&["GET", &kept_key]).text(), "v");
    // Its replica drops them too, and keeps following it.
    wait_until("the replica to drop them", Duration::from_secs(20), || {
        replica.conn().cmd(&["DBSIZE"]).int() == 1
    });
    assert_eq!(
        replica.repl_info("master_link_status").as_deref(),
        Some("up")
    );
    assert!(loser.is_master());
}

// ── Keys of slots a master does not serve (#517) ──────────────────────────────

/// `n` keys of the form `prefix:N` that hash into `range`.
fn keys_in(range: std::ops::RangeInclusive<u16>, prefix: &str, n: usize) -> Vec<String> {
    (0..)
        .map(|i| format!("{prefix}:{i}"))
        .filter(|k| range.contains(&slot_of(k)))
        .take(n)
        .collect()
}

/// `SET key value` for every key, all acknowledged.
fn set_all(conn: &mut Conn, keys: &[String], value: &str) {
    let sets: Vec<Vec<&str>> = keys
        .iter()
        .map(|k| vec!["SET", k.as_str(), value])
        .collect();
    let replies = conn.pipeline(&sets);
    assert!(replies.iter().all(Resp::is_ok), "{replies:?}");
}

/// The keys of `keys` whose value on `node` is not `value`.
fn not_as_written(node: &Node, keys: &[String], value: &str) -> Vec<String> {
    let mut c = node.conn();
    let gets: Vec<Vec<&str>> = keys.iter().map(|k| vec!["GET", k.as_str()]).collect();
    // A node that is down for a moment answers CLUSTERDOWN: not a value,
    // and not a key lost. Asked again until it serves.
    let deadline = Instant::now() + Duration::from_secs(60);
    let replies = loop {
        let replies = c.pipeline(&gets);
        let down = replies
            .iter()
            .any(|r| r.err().is_some_and(|e| e.starts_with("CLUSTERDOWN")));
        if !down || Instant::now() > deadline {
            break replies;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    keys.iter()
        .zip(replies)
        .filter(|(_, got)| !matches!(got, Resp::Bulk(v) if v == value.as_bytes()))
        .map(|(k, _)| k.clone())
        .collect()
}

/// `CLUSTER ORPHANSLOTS` on `node`: `(first slot, last slot, keys, owner)`.
fn orphan_slots(node: &Node) -> Vec<(u16, u16, i64, Option<String>)> {
    node.conn()
        .cmd(&["CLUSTER", "ORPHANSLOTS"])
        .array()
        .iter()
        .map(|run| {
            let run = run.array();
            let owner = match &run[3] {
                Resp::Nil => None,
                id => Some(id.text()),
            };
            (
                run[0].int() as u16,
                run[1].int() as u16,
                run[2].int(),
                owner,
            )
        })
        .collect()
}

/// `cluster_orphan_slots` and `cluster_orphan_keys` of `INFO cluster`.
fn orphans_in_info(node: &Node) -> (i64, i64) {
    let info = node.conn().cmd(&["INFO", "cluster"]).text();
    let field = |name: &str| -> i64 {
        info_field(&info, name)
            .unwrap_or_else(|| panic!("no {name} in {info}"))
            .parse()
            .unwrap()
    };
    (field("cluster_orphan_slots"), field("cluster_orphan_keys"))
}

/// Every key `node` holds, sorted: `KEYS`, which a replica answers too.
fn all_keys(node: &Node) -> Vec<String> {
    let mut keys: Vec<String> = node
        .conn()
        .cmd(&["KEYS", "*"])
        .array()
        .iter()
        .map(Resp::text)
        .collect();
    keys.sort();
    keys
}

/// The flags of node `id` in `on`'s `CLUSTER NODES`.
fn flags_of(on: &Node, id: &str) -> String {
    on.conn()
        .cmd(&["CLUSTER", "NODES"])
        .text()
        .lines()
        .find(|l| l.starts_with(id))
        .and_then(|l| l.split(' ').nth(2))
        .unwrap_or_default()
        .to_string()
}

/// Stop (`-STOP`) `node`'s process, or let it go on (`-CONT`).
fn signal(node: &Node, signal: &str) {
    let pid = node
        .child
        .as_ref()
        .expect("a running node")
        .id()
        .to_string();
    let status = Command::new("kill").args([signal, &pid]).status().unwrap();
    assert!(status.success(), "kill {signal} {pid}");
}

/// How the last `CLUSTER DROPORPHANS` on `node` went, once it has ended:
/// `(state, deleted, kept, reason)`.
fn drop_outcome(node: &Node) -> (String, i64, i64, String) {
    let mut outcome = None;
    wait_until(
        "CLUSTER DROPORPHANS to end",
        Duration::from_secs(60),
        || {
            let status = node.conn().cmd(&["CLUSTER", "DROPORPHANS", "STATUS"]);
            let fields = status.array();
            let field = |name: &str| {
                fields
                    .chunks(2)
                    .find(|pair| pair[0].text() == name)
                    .map(|pair| pair[1].clone())
                    .unwrap_or_else(|| panic!("no {name} in {fields:?}"))
            };
            let state = field("state").text();
            if state == "running" {
                return false;
            }
            outcome = Some((
                state,
                field("deleted").int(),
                field("kept").int(),
                field("reason").text(),
            ));
            true
        },
    );
    outcome.unwrap()
}

/// The failpoint after the first batch of a `CLUSTER DROPORPHANS`.
const ORPHANS_HELD: &str = "orphan-keys-deleting";

/// The cluster of the #517 test, its first master killed.
struct Orphaned {
    nodes: Vec<Node>,
    /// Its replica, promoted.
    replica: Node,
    /// The keys of the slots that moved, `new` on their new owner.
    moved: Vec<String>,
    /// The source's other keys, `v`.
    kept: Vec<String>,
    /// The new owner's own, `v`.
    elsewhere: Vec<String>,
}

/// A master (nodes[0]) killed right after a `CLUSTER MIGRATION IMPORT`
/// handed slots 0-1000 over to the second master, before its deletion of
/// their keys reached its replica (held at the failpoint
/// `slot-keys-checked`), with the new owner's writes to them acknowledged;
/// its replica, started with `replica_extra` and `replica_env`, promoted.
fn promoted_after_a_handover(replica_extra: &[&str], replica_env: &[(&str, &str)]) -> Orphaned {
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_FAILPOINTS", CHECKED)]);
    let (mut nodes, ranges) = form_cluster_of(vec![src, Node::start(&[]), Node::start(&[])]);
    let replica = add_replica_with(&nodes, &nodes[0], replica_extra, replica_env);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica], 4);

    let moved = keys_in(0..=1000, "moved", 400);
    let kept = keys_in(1001..=ranges[0].1, "kept", 400);
    let elsewhere = keys_in(ranges[1].0..=ranges[1].1, "dst", 200);
    let mut s = nodes[0].conn();
    set_all(&mut s, &moved, "old");
    set_all(&mut s, &kept, "v");
    set_all(&mut nodes[1].conn(), &elsewhere, "v");
    assert_eq!(s.cmd(&["WAIT", "1", "5000"]).int(), 1);

    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    let held = nodes[0].dir.join(format!("failpoint.{CHECKED}.1"));
    wait_until(
        "the source's deletion of the moved keys to be held",
        Duration::from_secs(30),
        || held.exists(),
    );
    // The replica has heard of the new owner, and has every key still.
    let dst_id = nodes[1].id();
    wait_until(
        "the replica to hear of the new owner",
        Duration::from_secs(20),
        || {
            replica
                .conn()
                .cmd(&["CLUSTER", "NODES"])
                .text()
                .lines()
                .any(|l| l.starts_with(&dst_id) && l.contains(" 0-1000"))
        },
    );
    assert_eq!(
        replica.conn().cmd(&["DBSIZE"]).int(),
        (moved.len() + kept.len()) as i64
    );
    // The new owner acknowledges writes to the moved keys.
    set_all(&mut nodes[1].conn(), &moved, "new");

    nodes[0].kill();
    wait_until(
        "the replica to be promoted",
        Duration::from_secs(60),
        || replica.is_master(),
    );
    Orphaned {
        nodes,
        replica,
        moved,
        kept,
        elsewhere,
    }
}

/// A master killed right after an atomic slot migration handed slots over,
/// before its deletion of their keys reached its replica. The replica,
/// promoted, keeps every key of the slots that moved away (#517). Nothing
/// deletes them on its own: deleting them automatically could not be made
/// safe (#739). The node reports them, in its log (after the promotion, at
/// startup), in `INFO cluster` and in `CLUSTER ORPHANSLOTS`, and `CLUSTER
/// DROPORPHANS` deletes them when told: not on a replica, not for a slot of
/// its own or one being imported, not while the slots' owner is failing.
/// It deletes those keys alone, keeps every write the new owner
/// acknowledged, and its deletes reach the node's replica and its AOF.
#[test]
fn a_promoted_replica_reports_the_keys_of_slots_it_does_not_serve_and_drops_them_when_told() {
    let Orphaned {
        nodes,
        mut replica,
        moved,
        kept,
        elsewhere,
    } = promoted_after_a_handover(&["--aof"], &[("KIVIDB_TEST_FAILPOINTS", ORPHANS_HELD)]);
    let dst_id = nodes[1].id();
    let moved_slots: std::collections::BTreeSet<u16> = moved.iter().map(|k| slot_of(k)).collect();
    let (n_slots, n_keys) = (moved_slots.len() as i64, moved.len() as i64);
    let all = (moved.len() + kept.len()) as i64;

    // Reported: logged after the promotion, in INFO, and listed, with their
    // owner.
    let found = format!("this node holds {n_keys} key(s) of {n_slots} slot(s) it does not serve");
    wait_until(
        "the promoted replica to log the keys it does not serve",
        Duration::from_secs(30),
        || {
            replica
                .log()
                .contains(&format!("after its promotion, {found}"))
        },
    );
    assert_eq!(orphans_in_info(&replica), (n_slots, n_keys));
    let listed = orphan_slots(&replica);
    assert_eq!(
        listed.iter().map(|run| run.2).sum::<i64>(),
        n_keys,
        "{listed:?}"
    );
    assert!(
        listed
            .iter()
            .all(|run| run.3.as_deref() == Some(dst_id.as_str())),
        "{listed:?}"
    );
    let listed_slots: std::collections::BTreeSet<u16> =
        listed.iter().flat_map(|run| run.0..=run.1).collect();
    assert_eq!(listed_slots, moved_slots);
    // Never deleted on their own.
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(replica.conn().cmd(&["DBSIZE"]).int(), all);

    // Saved, and reported at startup too.
    replica.restart();
    wait_until(
        "the restarted node to log them",
        Duration::from_secs(30),
        || replica.log().contains(&format!("at startup, {found}")),
    );
    assert_eq!(replica.conn().cmd(&["DBSIZE"]).int(), all);
    wait_cluster_ok(&[&nodes[1], &nodes[2], &replica], 4);

    // Refused on a replica of it...
    let r2 = add_replica(&nodes[1..], &replica);
    let r = r2.conn().cmd(&["CLUSTER", "DROPORPHANS"]);
    assert!(
        r.err().is_some_and(|e| e.contains("refused on a replica")),
        "{r:?}"
    );
    // ... for a slot of its own...
    let mut c = replica.conn();
    let own = slot_of(&kept[0]).to_string();
    let r = c.cmd(&["CLUSTER", "DROPORPHANS", "SLOT", &own]);
    assert!(
        r.err().is_some_and(|e| e.contains("is this node's own")),
        "{r:?}"
    );
    // ... for one being imported into it...
    let first = moved_slots.first().unwrap().to_string();
    let r = c.cmd(&["CLUSTER", "SETSLOT", &first, "IMPORTING", &dst_id]);
    assert!(r.is_ok(), "{r:?}");
    let r = c.cmd(&["CLUSTER", "DROPORPHANS", "SLOT", &first]);
    assert!(
        r.err().is_some_and(|e| e.contains("being imported")),
        "{r:?}"
    );
    let r = c.cmd(&["CLUSTER", "SETSLOT", &first, "STABLE"]);
    assert!(r.is_ok(), "{r:?}");
    // ... and while their owner is failing.
    signal(&nodes[1], "-STOP");
    wait_until(
        "the new owner to be seen failing",
        Duration::from_secs(30),
        || flags_of(&replica, &dst_id).contains("fail"),
    );
    let r = c.cmd(&["CLUSTER", "DROPORPHANS"]);
    signal(&nodes[1], "-CONT");
    assert!(
        r.err()
            .is_some_and(|e| e.contains("the owner of slot") && e.contains("fail")),
        "{r:?}"
    );
    wait_until(
        "the new owner to be seen up again",
        Duration::from_secs(90),
        || !flags_of(&replica, &dst_id).contains("fail"),
    );
    // A `fail?` can come back for a moment once it has gone: wait for the
    // cluster to be up everywhere, and for the owner to stay so.
    wait_cluster_ok(&[&nodes[1], &nodes[2], &replica, &r2], 5);
    wait_until("the new owner to stay up", Duration::from_secs(30), || {
        !flags_of(&replica, &dst_id).contains("fail")
            && replica.cluster_info("cluster_state") == "ok"
    });
    assert_eq!(replica.conn().cmd(&["DBSIZE"]).int(), all);

    // Told, it deletes those keys, and those alone: the new owner has every
    // one of them. While it does, they are not dropped again, nor listed.
    let r = c.cmd(&["CLUSTER", "DROPORPHANS"]);
    assert_eq!(r, Resp::Int(n_keys), "{r:?}");
    let held = replica.dir.join(format!("failpoint.{ORPHANS_HELD}.1"));
    wait_until(
        "the deletion to be held after its first batch",
        Duration::from_secs(30),
        || held.exists(),
    );
    for again in [
        &["CLUSTER", "DROPORPHANS", "SLOT", first.as_str()][..],
        &["CLUSTER", "DROPORPHANS"],
    ] {
        let r = c.cmd(again);
        assert!(
            r.err().is_some_and(|e| e.contains("running already")),
            "{r:?}"
        );
    }
    assert!(orphan_slots(&replica).is_empty());
    std::fs::remove_file(&held).unwrap();
    let (state, deleted, kept_back, reason) = drop_outcome(&replica);
    assert_eq!(
        (state.as_str(), deleted, kept_back),
        ("done", n_keys, 0),
        "{reason}"
    );
    assert_eq!(replica.conn().cmd(&["DBSIZE"]).int(), kept.len() as i64);
    assert!(orphan_slots(&replica).is_empty());
    assert_eq!(orphans_in_info(&replica), (0, 0));
    let lost = not_as_written(&replica, &kept, "v");
    assert!(lost.is_empty(), "{} kept keys lost: {lost:?}", lost.len());
    let lost = not_as_written(&nodes[1], &moved, "new");
    assert!(
        lost.is_empty(),
        "{} writes to the new owner lost",
        lost.len()
    );
    let lost = not_as_written(&nodes[1], &elsewhere, "v");
    assert!(
        lost.is_empty(),
        "{} of the new owner's keys lost",
        lost.len()
    );
    assert_eq!(c.cmd(&["CLUSTER", "DROPORPHANS"]), Resp::Int(0));

    // Its replica deleted them too.
    wait_until(
        "its replica to have the same keys",
        Duration::from_secs(20),
        || all_keys(&r2) == all_keys(&replica),
    );
    assert_eq!(r2.repl_info("master_link_status").as_deref(), Some("up"));

    // So did its AOF: with its replica gone, so that none takes over,
    // restarted from it, the node has the same keys.
    drop(r2);
    let before = all_keys(&replica);
    assert_eq!(before.len(), kept.len());
    std::thread::sleep(Duration::from_millis(1500));
    replica.restart();
    assert_eq!(all_keys(&replica), before);
    assert!(orphan_slots(&replica).is_empty());
}

/// A master's keys of slots it handed over in an atomic slot migration are
/// deleted by the migration. While that runs, they are no orphans, and
/// `CLUSTER DROPORPHANS` leaves them. A cluster where nothing went wrong
/// reports no orphans at all.
#[test]
fn droporphans_leaves_the_keys_of_a_handover_still_being_deleted() {
    let src = Node::start_with_env(&[], &[("KIVIDB_TEST_FAILPOINTS", DELETING)]);
    let (nodes, _) = form_cluster_of(vec![src, Node::start(&[]), Node::start(&[])]);
    let moved = keys_in(0..=100, "moved", 300);
    let mut c = nodes[0].conn();
    set_all(&mut c, &moved, "v");

    let task_id = nodes[1]
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "100"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(&nodes[1], &task_id);
    let held = nodes[0].dir.join(format!("failpoint.{DELETING}.1"));
    wait_until(
        "the source's deletion of the moved keys to be held",
        Duration::from_secs(30),
        || held.exists(),
    );
    // The handover lasts until its keys are deleted.
    let slot = slot_of(&moved[0]).to_string();
    let r = c.cmd(&["CLUSTER", "DROPORPHANS", "SLOT", &slot]);
    assert!(
        r.err().is_some_and(|e| e.contains("is handing slots over")),
        "{r:?}"
    );
    assert!(c.cmd(&["DBSIZE"]).int() > 0);
    // They are no orphans: nothing to drop.
    assert!(orphan_slots(&nodes[0]).is_empty());
    assert_eq!(c.cmd(&["CLUSTER", "DROPORPHANS"]), Resp::Int(0));

    std::fs::remove_file(&held).unwrap();
    wait_until(
        "the handover's deletion to end",
        Duration::from_secs(30),
        || c.cmd(&["DBSIZE"]).int() == 0,
    );
    assert!(not_as_written(&nodes[1], &moved, "v").is_empty());
    for node in &nodes {
        assert!(orphan_slots(node).is_empty());
        assert_eq!(orphans_in_info(node), (0, 0));
        let log = node.log();
        assert!(!log.contains("slot(s) it does not serve"), "{log}");
    }
}

/// A destination that took slots over in an atomic slot migration and
/// crashed before its claim reached its replica, which had the imported
/// keys by replication (`KIVIDB_TEST_TAKEOVER_LOST_MS` mutes its bus once
/// it has taken them; the source learns of the takeover by asking it, and
/// deletes its copy). The replica, promoted, holds the only copy of those
/// slots' keys, and in its slot table they are still the source's, which
/// is up. `CLUSTER DROPORPHANS` asks the owner its table names, which says
/// the slots are not its, and nothing is deleted. The replica takes no slot-imports markers
/// (`KIVIDB_TEST_NO_SLOT_IMPORTS_CAPABILITY`, as a replica of 1.2): one
/// that does is told the claim in the replication stream, and is promoted
/// with the slots.
#[test]
fn droporphans_refuses_when_the_owner_in_its_table_does_not_own_the_slot() {
    let src = Node::start(&[]);
    let dst = Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_LOST_MS", "30000")]);
    let (mut nodes, ranges) = form_cluster_of(vec![src, dst, Node::start(&[])]);
    let r = nodes[0].conn().cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "300",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let replica = add_replica_with_env(
        &nodes,
        &nodes[1],
        &[("KIVIDB_TEST_NO_SLOT_IMPORTS_CAPABILITY", "1")],
    );
    wait_cluster_ok(&[&nodes[0], &nodes[1], &nodes[2], &replica], 4);
    let moved = keys_in(0..=1000, "moved", 300);
    let own = keys_in(ranges[1].0..=ranges[1].1, "dst", 100);
    set_all(&mut nodes[0].conn(), &moved, "v");
    let mut d = nodes[1].conn();
    set_all(&mut d, &own, "v");
    assert_eq!(d.cmd(&["WAIT", "1", "5000"]).int(), 1);
    let all = (moved.len() + own.len()) as i64;

    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the source to hand the slots over and delete its copy",
        Duration::from_secs(60),
        || nodes[0].conn().cmd(&["DBSIZE"]).int() == 0,
    );
    wait_until(
        "the destination's replica to have the imported keys",
        Duration::from_secs(20),
        || replica.conn().cmd(&["DBSIZE"]).int() == all,
    );
    let src_id = nodes[0].id();
    nodes[1].kill();
    wait_until(
        "the replica to be promoted",
        Duration::from_secs(60),
        || replica.is_master(),
    );
    wait_until(
        "the promoted replica to list the slots as orphans",
        Duration::from_secs(30),
        || orphan_slots(&replica).iter().map(|run| run.2).sum::<i64>() == moved.len() as i64,
    );
    // In its table the moved slots are still the source's, which is up.
    let listed = orphan_slots(&replica);
    assert!(
        listed
            .iter()
            .all(|run| run.3.as_deref() == Some(src_id.as_str())),
        "{listed:?}"
    );

    // Nothing deleted at once: the source has just migrated them...
    let mut c = replica.conn();
    let r = c.cmd(&["CLUSTER", "DROPORPHANS"]);
    assert_eq!(r, Resp::Int(moved.len() as i64), "{r:?}");
    let (state, deleted, _, _) = drop_outcome(&replica);
    assert_eq!((state.as_str(), deleted), ("stopped", 0));
    // ... nor once that has settled, as it says they are not its.
    std::thread::sleep(Duration::from_secs(4));
    let r = c.cmd(&["CLUSTER", "DROPORPHANS"]);
    assert_eq!(r, Resp::Int(moved.len() as i64), "{r:?}");
    let (state, deleted, _, reason) = drop_outcome(&replica);
    assert_eq!((state.as_str(), deleted), ("stopped", 0), "{reason}");
    assert!(reason.contains("says it does not own it"), "{reason}");
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(c.cmd(&["DBSIZE"]).int(), all);
    assert_eq!(all_keys(&replica).len() as i64, all);
}

/// The owner a node's slot table names is asked before its keys of a slot
/// are deleted, and only the keys it has are. A slot given up everywhere
/// with `DELSLOTS` (its key left on its old owner) and taken by another
/// master: the key is kept while the owner has none, and still once the
/// owner has keys of its own, written since (#744 review). Nothing is
/// deleted while the owner migrates the slot away, nor while a node the
/// table names by a stray `SETSLOT NODE` is importing it.
#[test]
fn droporphans_keeps_the_keys_the_owner_lacks_and_stops_while_it_moves_the_slot() {
    let (nodes, _) = form_cluster(3);
    let key = key_in(0..=100, "stale");
    let slot = slot_of(&key);
    let s = slot.to_string();
    let mut c = nodes[0].conn();
    assert!(c.cmd(&["SET", &key, "old"]).is_ok());
    for node in &nodes {
        let r = node.conn().cmd(&["CLUSTER", "DELSLOTS", &s]);
        assert!(r.is_ok(), "{r:?}");
    }
    let r = nodes[1].conn().cmd(&["CLUSTER", "ADDSLOTS", &s]);
    assert!(r.is_ok(), "{r:?}");
    let (id1, id2) = (nodes[1].id(), nodes[2].id());
    wait_until(
        "the old owner to see the new one own the slot",
        Duration::from_secs(30),
        || orphan_slots(&nodes[0]) == vec![(slot, slot, 1, Some(id1.clone()))],
    );
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);

    // The owner holds no keys of the slot: this one is the only copy, and
    // is kept.
    let r = c.cmd(&["CLUSTER", "DROPORPHANS"]);
    assert_eq!(r, Resp::Int(1), "{r:?}");
    assert_eq!(drop_outcome(&nodes[0]).0, "done");
    assert_eq!(drop_outcome(&nodes[0]).1, 0);
    assert_eq!(drop_outcome(&nodes[0]).2, 1);
    // Writes on the new owner, the old key still the only copy of its own:
    // kept, and reported kept.
    let other = key_in(slot..=slot, "fresh");
    assert!(nodes[1].conn().cmd(&["SET", &other, "new"]).is_ok());
    let r = c.cmd(&["CLUSTER", "DROPORPHANS", "SLOT", &s]);
    assert_eq!(r, Resp::Int(1), "{r:?}");
    let (state, deleted, kept, reason) = drop_outcome(&nodes[0]);
    assert_eq!((state.as_str(), deleted, kept), ("done", 0, 1), "{reason}");
    assert_eq!(
        c.cmd(&["GET", &key]).err().map(|e| e.starts_with("MOVED")),
        Some(true)
    );
    assert_eq!(c.cmd(&["DBSIZE"]).int(), 1);
    assert_eq!(
        orphan_slots(&nodes[0]),
        vec![(slot, slot, 1, Some(id1.clone()))]
    );

    // The owner migrates it away.
    let mut o = nodes[1].conn();
    let r = o.cmd(&["CLUSTER", "SETSLOT", &s, "MIGRATING", &id2]);
    assert!(r.is_ok(), "{r:?}");
    assert!(c.cmd(&["CLUSTER", "DROPORPHANS", "SLOT", &s]) == Resp::Int(1));
    let (state, deleted, _, reason) = drop_outcome(&nodes[0]);
    assert_eq!((state.as_str(), deleted), ("stopped", 0), "{reason}");
    assert!(reason.contains("importing or migrating"), "{reason}");
    let r = o.cmd(&["CLUSTER", "SETSLOT", &s, "STABLE"]);
    assert!(r.is_ok(), "{r:?}");
    // A node this one's table names, by a `SETSLOT NODE` sent here alone,
    // is importing it.
    let r = nodes[2]
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &s, "IMPORTING", &id1]);
    assert!(r.is_ok(), "{r:?}");
    let r = c.cmd(&["CLUSTER", "SETSLOT", &s, "NODE", &id2]);
    assert!(r.is_ok(), "{r:?}");
    // For a few seconds its table keeps what it was told by hand.
    assert_eq!(
        orphan_slots(&nodes[0]),
        vec![(slot, slot, 1, Some(id2.clone()))]
    );
    assert!(c.cmd(&["CLUSTER", "DROPORPHANS", "SLOT", &s]) == Resp::Int(1));
    let (state, deleted, _, reason) = drop_outcome(&nodes[0]);
    assert_eq!((state.as_str(), deleted), ("stopped", 0), "{reason}");
    assert!(reason.contains("importing or migrating"), "{reason}");
    // Nothing was deleted anywhere.
    assert_eq!(c.cmd(&["DBSIZE"]).int(), 1);
    assert_eq!(nodes[1].conn().cmd(&["DBSIZE"]).int(), 1);
}

/// A resharding by `MIGRATE` that stopped part way: half of a slot's keys
/// copied to the new owner, the other half not, when the slot was given to
/// it (`DELSLOTS` everywhere, `ADDSLOTS` there: the old owner keeps every
/// key). `CLUSTER DROPORPHANS` on the old owner deletes the keys the new one
/// has, and keeps, and reports, those it does not: their only copy.
#[test]
fn droporphans_keeps_the_keys_a_resharding_did_not_move() {
    let (nodes, _) = form_cluster(3);
    let slot = slot_of(&key_in(0..=100, "k"));
    let s = slot.to_string();
    let tag = (0..)
        .map(|i| format!("t{i}"))
        .find(|t| slot_of(t) == slot)
        .unwrap();
    let keys: Vec<String> = (0..10).map(|i| format!("{{{tag}}}:{i}")).collect();
    let mut c = nodes[0].conn();
    set_all(&mut c, &keys, "v");
    let (id0, id1) = (nodes[0].id(), nodes[1].id());
    let mut d = nodes[1].conn();
    assert!(
        d.cmd(&["CLUSTER", "SETSLOT", &s, "IMPORTING", &id0])
            .is_ok()
    );
    assert!(
        c.cmd(&["CLUSTER", "SETSLOT", &s, "MIGRATING", &id1])
            .is_ok()
    );
    let port = nodes[1].port.to_string();
    let mut migrate = vec![
        "MIGRATE",
        "127.0.0.1",
        &port,
        "",
        "0",
        "5000",
        "COPY",
        "KEYS",
    ];
    migrate.extend(keys[..5].iter().map(String::as_str));
    let r = c.cmd(&migrate);
    assert!(r.is_ok(), "{r:?}");
    // Stopped there: the slot given to the new owner, every key left here.
    assert!(c.cmd(&["CLUSTER", "SETSLOT", &s, "STABLE"]).is_ok());
    assert!(d.cmd(&["CLUSTER", "SETSLOT", &s, "STABLE"]).is_ok());
    for node in &nodes {
        let r = node.conn().cmd(&["CLUSTER", "DELSLOTS", &s]);
        assert!(r.is_ok(), "{r:?}");
    }
    assert!(d.cmd(&["CLUSTER", "ADDSLOTS", &s]).is_ok());
    wait_until(
        "the old owner to see the new one own the slot",
        Duration::from_secs(30),
        || orphan_slots(&nodes[0]) == vec![(slot, slot, 10, Some(id1.clone()))],
    );
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);

    assert_eq!(c.cmd(&["CLUSTER", "DROPORPHANS"]), Resp::Int(10));
    let (state, deleted, kept, reason) = drop_outcome(&nodes[0]);
    assert_eq!((state.as_str(), deleted, kept), ("done", 5, 5), "{reason}");
    assert_eq!(all_keys(&nodes[0]), {
        let mut left: Vec<String> = keys[5..].to_vec();
        left.sort();
        left
    });
    assert_eq!(all_keys(&nodes[1]), {
        let mut moved: Vec<String> = keys[..5].to_vec();
        moved.sort();
        moved
    });
    assert_eq!(
        orphan_slots(&nodes[0]),
        vec![(slot, slot, 5, Some(id1.clone()))]
    );
    assert!(
        nodes[0].log().contains("CLUSTER DROPORPHANS kept 5 key(s)"),
        "{}",
        nodes[0].log()
    );
}

/// A master importing a slot of which it holds orphans, the only copy of
/// most (#745), its import held before the handoff.
struct ImportOverOrphans {
    nodes: Vec<Node>,
    slot: u16,
    /// Keys of the slot only the importing node (nodes[0]) has, `only`.
    orphans: Vec<String>,
    /// A key of the slot both have: `old` there, `src` on the owner.
    both: String,
    /// Keys of the slot only the owner (nodes[1]) has, `src`, which the
    /// import has brought.
    brought: Vec<String>,
    task_id: String,
}

/// Two masters. A slot of the first is given to the second by hand
/// (`DELSLOTS`, `ADDSLOTS`), its keys left on the first: orphans, all but
/// one of which the new owner has no copy of. The owner writes keys of its
/// own to the slot, and the first then imports it back atomically, the
/// owner's handoff held `handoff_delay_ms` (`KIVIDB_TEST_HANDOFF_DELAY_MS`):
/// returned once the owner's keys have arrived. `extra` for the first.
fn import_over_orphans(extra: &[&str], handoff_delay_ms: u64) -> ImportOverOrphans {
    let delay = handoff_delay_ms.to_string();
    let env = [("KIVIDB_TEST_HANDOFF_DELAY_MS", delay.as_str())];
    let (nodes, _) = form_cluster_of(vec![
        Node::start_with_env(extra, &env),
        Node::start_with_env(&[], &env),
    ]);
    let slot = slot_of(&key_in(0..=100, "k"));
    let orphans = keys_of_slot(slot, "orphan", 50);
    let both = keys_of_slot(slot, "both", 1).remove(0);
    let brought = keys_of_slot(slot, "brought", 50);
    let mut c = nodes[0].conn();
    set_all(&mut c, &orphans, "only");
    set_all(&mut c, std::slice::from_ref(&both), "old");
    give_slots(&nodes, &[(slot, &nodes[1])]);
    let id1 = nodes[1].id();
    wait_until(
        "the old owner to see the new one own the slot",
        Duration::from_secs(30),
        || orphan_slots(&nodes[0]) == vec![(slot, slot, 51, Some(id1.clone()))],
    );
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 2);
    let mut o = nodes[1].conn();
    set_all(&mut o, &brought, "src");
    set_all(&mut o, std::slice::from_ref(&both), "src");

    let s = slot.to_string();
    let task_id = c.cmd(&["CLUSTER", "MIGRATION", "IMPORT", &s, &s]).text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_until(
        "the owner's keys to arrive",
        Duration::from_secs(30),
        || held_of(&nodes[0], &brought).len() == brought.len(),
    );
    assert!(
        nodes[0]
            .log()
            .contains("this node holds 51 key(s) of 1 of the slots it is to import"),
        "{}",
        nodes[0].log()
    );
    ImportOverOrphans {
        nodes,
        slot,
        orphans,
        both,
        brought,
        task_id,
    }
}

/// The state of migration task `task_id` on `node`, "" if it has none.
fn import_state(node: &Node, task_id: &str) -> String {
    let status = node
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", task_id]);
    status
        .array()
        .first()
        .map(|task| task_field(task, "state").text())
        .unwrap_or_default()
}

/// An atomic import canceled after the owner's keys arrived deletes those
/// keys, and keeps the keys the node held of the slot before it: orphans,
/// the only copy of all but one (#745). It used to delete every key of the
/// slot. Imported again, to the end, the slot has all of them: the
/// orphans as they were, the owner's keys as it sent them.
#[test]
fn a_canceled_import_keeps_the_keys_held_before_it() {
    let ImportOverOrphans {
        nodes,
        slot,
        orphans,
        both,
        brought,
        task_id,
    } = import_over_orphans(&[], 15_000);
    let mut c = nodes[0].conn();
    assert_eq!(
        c.cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ID", &task_id])
            .int(),
        1
    );
    wait_until("the import to stop", Duration::from_secs(20), || {
        import_state(&nodes[0], &task_id) == "canceled"
    });
    wait_until(
        "the keys it brought to be deleted",
        Duration::from_secs(20),
        || held_of(&nodes[0], &brought).is_empty(),
    );
    assert_eq!(held_of(&nodes[0], &orphans), orphans);
    assert_eq!(
        held_of(&nodes[0], std::slice::from_ref(&both)),
        vec![both.clone()]
    );
    assert!(
        nodes[0]
            .log()
            .contains("deleted 50 key(s) it brought, and kept 51 this node held before it"),
        "{}",
        nodes[0].log()
    );
    // The owner still has its own.
    assert!(not_as_written(&nodes[1], &brought, "src").is_empty());

    // Imported to the end this time (the handoff is held only once).
    let s = slot.to_string();
    let again = c.cmd(&["CLUSTER", "MIGRATION", "IMPORT", &s, &s]).text();
    wait_import_completed(&nodes[0], &again);
    let lost = not_as_written(&nodes[0], &orphans, "only");
    assert!(lost.is_empty(), "{} orphans lost: {lost:?}", lost.len());
    assert!(not_as_written(&nodes[0], &brought, "src").is_empty());
    assert!(not_as_written(&nodes[0], std::slice::from_ref(&both), "src").is_empty());
}

/// An atomic import whose source goes down after its keys arrived deletes
/// those keys once it gives the attempt up, and keeps the keys the node
/// held of the slot before it (#745).
#[test]
fn an_import_whose_source_dies_keeps_the_keys_held_before_it() {
    let ImportOverOrphans {
        mut nodes,
        orphans,
        both,
        brought,
        task_id,
        ..
    } = import_over_orphans(&[], 60_000);
    nodes[1].kill();
    // Given up once the source has been silent for 30 s.
    wait_until(
        "the keys it brought to be deleted",
        Duration::from_secs(90),
        || held_of(&nodes[0], &brought).is_empty(),
    );
    assert_eq!(held_of(&nodes[0], &orphans), orphans);
    assert_eq!(
        held_of(&nodes[0], std::slice::from_ref(&both)),
        vec![both.clone()]
    );
    let mut c = nodes[0].conn();
    assert_eq!(
        c.cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ID", &task_id])
            .int(),
        1
    );
    wait_until("the import to stop", Duration::from_secs(20), || {
        import_state(&nodes[0], &task_id) == "canceled"
    });
    assert_eq!(held_of(&nodes[0], &orphans), orphans);
    assert_eq!(c.cmd(&["DBSIZE"]).int(), 51);
}

/// The importing node goes down after the owner's keys arrived. At startup
/// it deletes what an import that did not complete brought (#108), but not
/// in a slot it held keys of before the import: those may be the only copy
/// (#745), and their names are not on disk. Every key of that slot is left
/// and reported, and `CLUSTER DROPORPHANS` then deletes those the owner
/// has, the import's, and keeps the orphans.
#[test]
fn an_import_cut_short_by_a_restart_keeps_the_keys_held_before_it() {
    let ImportOverOrphans {
        mut nodes,
        slot,
        orphans,
        both,
        brought,
        task_id,
    } = import_over_orphans(&["--aof", "--appendfsync", "always"], 8_000);
    // Long enough for the AOF to have what arrived on disk.
    std::thread::sleep(Duration::from_millis(1500));
    nodes[0].restart();
    wait_until(
        "the restarted node to say it keeps the slot's keys",
        Duration::from_secs(30),
        || {
            nodes[0]
                .log()
                .contains("of which it held keys before the import: all their keys are left")
        },
    );
    assert_eq!(held_of(&nodes[0], &orphans), orphans);
    assert_eq!(held_of(&nodes[0], &brought), brought);
    assert_eq!(
        held_of(&nodes[0], std::slice::from_ref(&both)),
        vec![both.clone()]
    );
    assert!(
        !nodes[0]
            .log()
            .contains("were being imported when this node stopped; deleting"),
        "{}",
        nodes[0].log()
    );
    // The owner gives its migration up once its handoff finds no import.
    wait_until(
        "the owner's migration to end",
        Duration::from_secs(60),
        || import_state(&nodes[1], &task_id) != "in_progress",
    );
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 2);
    let id1 = nodes[1].id();
    wait_until(
        "the slot's keys to be reported",
        Duration::from_secs(30),
        || orphan_slots(&nodes[0]) == vec![(slot, slot, 101, Some(id1.clone()))],
    );
    let mut c = nodes[0].conn();
    // Refused, or stopped, for a moment after the owner's migration ended.
    let mut outcome = None;
    wait_until(
        "CLUSTER DROPORPHANS to run",
        Duration::from_secs(60),
        || {
            let r = c.cmd(&["CLUSTER", "DROPORPHANS"]);
            if r.err().is_some() {
                return false;
            }
            assert_eq!(r, Resp::Int(101));
            let ended = drop_outcome(&nodes[0]);
            if ended.0 == "stopped" && ended.1 == 0 && ended.3.contains("importing or migrating") {
                return false;
            }
            outcome = Some(ended);
            true
        },
    );
    let (state, deleted, kept, reason) = outcome.unwrap();
    assert_eq!(
        (state.as_str(), deleted, kept),
        ("done", 51, 50),
        "{reason}"
    );
    assert_eq!(all_keys(&nodes[0]), {
        let mut left = orphans.clone();
        left.sort();
        left
    });
    assert!(not_as_written(&nodes[1], &brought, "src").is_empty());
}

// ── An import whose destination dies part way (#741) ─────────────────────────

/// What a replica knows of its master's imports, on disk
/// (`<cluster-config-file>.followed-imports`), if anything.
fn followed_file(node: &Node) -> Option<String> {
    std::fs::read_to_string(node.dir.join("nodes.conf.followed-imports")).ok()
}

/// `cluster_import_cleanup_slots` of `INFO cluster`.
fn import_cleanup_slots(node: &Node) -> i64 {
    let info = node.conn().cmd(&["INFO", "cluster"]).text();
    info_field(&info, "cluster_import_cleanup_slots")
        .unwrap_or_else(|| panic!("no cluster_import_cleanup_slots in {info}"))
        .parse()
        .unwrap()
}

/// Wait for the failpoint `name` of `node` to be reached, and return its
/// file: removed, the node goes on.
fn reached(node: &Node, name: &str, timeout: Duration) -> PathBuf {
    let held = node.dir.join(format!("failpoint.{name}.1"));
    wait_until(&format!("{name} to be reached"), timeout, || held.exists());
    held
}

/// Three masters (A, the source; B, the destination; C) and `replicas`
/// replicas of B, each started with `replica_extra` and `replica_env`. Slot
/// `s` was B's and was given to A by hand, B keeping its keys of it: 30
/// orphans (`only`) and `both` (`old`, which A also has, as `src`). B has
/// 100 keys of its own (`own`). A has 40 keys of `s` (`brought`) and 40 of
/// slot `t` (`brought2`), of which B held none. Then B imports `t` and `s`
/// from A, whose handoff waits `handoff_ms`; `b_env` for B. Returned once
/// `ready` says so.
struct CutShort {
    nodes: Vec<Node>,
    replicas: Vec<Node>,
    t: u16,
    s: u16,
    orphans: Vec<String>,
    both: String,
    own: Vec<String>,
    brought: Vec<String>,
    brought2: Vec<String>,
    task_id: String,
    import: Vec<String>,
}

impl CutShort {
    /// Every key the import brought.
    fn all_brought(&self) -> Vec<String> {
        self.brought.iter().chain(&self.brought2).cloned().collect()
    }

    fn import_args(&self) -> Vec<&str> {
        self.import.iter().map(String::as_str).collect()
    }

    /// Kill B, and wait for one of its replicas to be promoted: its index.
    fn kill_destination(&mut self) -> usize {
        self.nodes[1].kill();
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(promoted) = self.replicas.iter().position(|r| r.is_master()) {
                // A master by its own account, but its view of the cluster may
                // still be down for a moment: a key command then gets
                // CLUSTERDOWN. Wait until it serves.
                // And so may the others': the source, above all, is down
                // until it has heard of the promotion. The state is only a
                // first check: a node that does not know of the failure
                // yet says ok, and drops once it does, which is why what
                // is asked of them after this waits for a node that
                // serves ([`cmd_when_serving`]).
                let live: Vec<&Node> = [&self.nodes[0], &self.nodes[2]]
                    .into_iter()
                    .chain(&self.replicas)
                    .collect();
                wait_until(
                    "the live nodes' cluster to be ok",
                    Duration::from_secs(60),
                    || live.iter().all(|n| n.cluster_info("cluster_state") == "ok"),
                );
                return promoted;
            }
            if Instant::now() > deadline {
                let logs: Vec<String> = self.replicas.iter().map(Node::log).collect();
                panic!(
                    "no replica of the destination was promoted:\n{}",
                    logs.join("\n---\n")
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The source's migration to have ended.
    fn wait_source_done(&self) {
        wait_until(
            "the source's migration to end",
            Duration::from_secs(120),
            || import_state(&self.nodes[0], &self.task_id) != "in_progress",
        );
    }
}

fn import_cut_short(
    replicas: usize,
    replica_extra: &[&str],
    replica_env: &[(&str, &str)],
    b_env: &[(&str, &str)],
    handoff_ms: u64,
    ready: impl Fn(&CutShort) -> bool,
) -> CutShort {
    let delay = handoff_ms.to_string();
    let a = Node::start_with_env(&[], &[("KIVIDB_TEST_HANDOFF_DELAY_MS", delay.as_str())]);
    let b = Node::start_with_env(&[], b_env);
    let (nodes, ranges) = form_cluster_of(vec![a, b, Node::start(&[])]);
    let replicas: Vec<Node> = (0..replicas)
        .map(|_| add_replica_with(&nodes, &nodes[1], replica_extra, replica_env))
        .collect();
    let all: Vec<&Node> = nodes.iter().chain(&replicas).collect();
    wait_cluster_ok(&all, all.len());

    let s = slot_of(&key_in(ranges[1].0..=ranges[1].0 + 100, "s"));
    let t = slot_of(&key_in(0..=100, "t"));
    assert!(t < s);
    let orphans = keys_of_slot(s, "orphan", 30);
    let both = keys_of_slot(s, "both", 1).remove(0);
    let own = keys_in(ranges[1].0 + 200..=ranges[1].1, "own", 100);
    let mut b = nodes[1].conn();
    set_all(&mut b, &orphans, "only");
    set_all(&mut b, std::slice::from_ref(&both), "old");
    set_all(&mut b, &own, "own");
    assert_eq!(
        b.cmd(&["WAIT", &replicas.len().to_string(), "5000"]).int(),
        replicas.len() as i64
    );
    give_slots(&nodes, &[(s, &nodes[0])]);
    // The replicas' tables too: else a promotion would claim `s` back.
    let to_a = format!("MOVED {s} 127.0.0.1:{}", nodes[0].port);
    for replica in &replicas {
        let r = replica.conn().cmd(&["CLUSTER", "DELSLOTS", &s.to_string()]);
        assert!(r.is_ok(), "{r:?}");
        wait_until(
            "the replica to see the source own s",
            Duration::from_secs(30),
            || {
                replica
                    .conn()
                    .cmd(&["GET", &orphans[0]])
                    .err()
                    .is_some_and(|e| e.contains(&to_a))
            },
        );
    }
    // By its answer, not `CLUSTER ORPHANSLOTS`, which a 1.2 node lacks.
    wait_until(
        "the destination to see the source own s",
        Duration::from_secs(30),
        || {
            nodes[1]
                .conn()
                .cmd(&["GET", &orphans[0]])
                .err()
                .is_some_and(|e| e.contains(&to_a))
        },
    );
    wait_cluster_ok(&all, all.len());
    let brought = keys_of_slot(s, "brought", 40);
    let brought2 = keys_of_slot(t, "brought2", 40);
    let mut src = nodes[0].conn();
    set_all(&mut src, &brought, "src");
    set_all(&mut src, &brought2, "src");
    set_all(&mut src, std::slice::from_ref(&both), "src");

    let import: Vec<String> = ["CLUSTER", "MIGRATION", "IMPORT"]
        .iter()
        .map(|w| w.to_string())
        .chain([t, t, s, s].iter().map(u16::to_string))
        .collect();
    let args: Vec<&str> = import.iter().map(String::as_str).collect();
    let task_id = b.cmd(&args).text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    let cut = CutShort {
        nodes,
        replicas,
        t,
        s,
        orphans,
        both,
        own,
        brought,
        brought2,
        task_id,
        import,
    };
    wait_until(
        "the import to get as far as the test wants",
        Duration::from_secs(60),
        || ready(&cut),
    );
    cut
}

/// Every replica has every key the import brought.
fn brought_everywhere(cut: &CutShort) -> bool {
    let all = cut.all_brought();
    cut.replicas
        .iter()
        .all(|r| held_of(r, &all).len() == all.len())
}

/// The keys B held of `s` are on `node` (looked for by name: `s` is not
/// its slot, and a read of them is sent on, `-MOVED`), and its own keys
/// are as they were.
fn assert_held_kept(cut: &CutShort, node: &Node) {
    let mut held = cut.orphans.clone();
    held.push(cut.both.clone());
    let here = held_of(node, &held);
    assert_eq!(here.len(), held.len(), "keys held before lost: {here:?}");
    let lost = not_as_written(node, &cut.own, "own");
    assert!(lost.is_empty(), "{} own keys lost: {lost:?}", lost.len());
}

/// [`assert_held_kept`], `s` being `node`'s now: with their values.
fn assert_held_kept_as_written(cut: &CutShort, node: &Node) {
    assert_held_kept(cut, node);
    let lost = not_as_written(node, &cut.orphans, "only");
    assert!(lost.is_empty(), "{} orphans changed: {lost:?}", lost.len());
    assert!(
        not_as_written(node, std::slice::from_ref(&cut.both), "src").is_empty(),
        "both"
    );
}

/// The source deletes one key of each slot, and `node` imports the slots
/// again: once it completes, every key has the source's value, the deleted
/// ones are not back, and the keys held before are kept.
fn import_again_from(cut: &CutShort, node: &Node) {
    let stale = [cut.brought[0].clone(), cut.brought2[0].clone()];
    let mut src = cut.nodes[0].conn();
    for key in &stale {
        assert_eq!(cmd_when_serving(&mut src, &["DEL", key]).int(), 1);
    }
    let mut c = node.conn();
    let mut again = None;
    // Refused for as long as what the first import brought is still to be
    // deleted.
    wait_until(
        "the import to be taken again",
        Duration::from_secs(60),
        || {
            let r = cmd_when_serving(&mut c, &cut.import_args());
            match r.err() {
                Some(e) => {
                    assert!(e.contains("still to be deleted"), "{e}");
                    false
                }
                None => {
                    again = Some(r.text());
                    true
                }
            }
        },
    );
    wait_import_completed(node, &again.unwrap());
    assert!(held_of(node, &stale).is_empty(), "deleted keys are back");
    assert!(not_as_written(node, &cut.brought[1..], "src").is_empty());
    assert!(not_as_written(node, &cut.brought2[1..], "src").is_empty());
    assert_held_kept_as_written(cut, node);
}

/// #741. The destination of an import dies once the keys it brought have
/// reached its replicas; one of them is promoted. It used to keep those
/// keys, of slots it does not own, for good; and an import of the slots
/// again kept them beside what it brought, so keys the source had deleted
/// in between were served again. Now its master told it of the import and
/// of the keys it held before (`KIVIDB.IMPORTS`), and it deletes what the
/// import brought: not while the source still has the slots moving, and
/// never the keys held before. Its deletes reach the other replica, which
/// deletes nothing on its own. The import, sent again, is refused until
/// then, and then brings the slots with no key the source deleted.
#[test]
fn a_promoted_replica_of_an_import_destination_deletes_what_the_import_brought() {
    let mut cut = import_cut_short(2, &[], &[], &[], 20_000, brought_everywhere);
    assert!(
        cut.replicas
            .iter()
            .all(|r| followed_file(r).is_some_and(|f| f.contains(&cut.task_id))),
        "the replicas know of the import"
    );
    let p = cut.kill_destination();
    let promoted = &cut.replicas[p];
    let other = &cut.replicas[1 - p];
    // While the source has the slots moving (its handoff is held), nothing
    // is deleted.
    wait_until(
        "the promoted node to say why it waits",
        Duration::from_secs(30),
        || {
            promoted
                .log()
                .contains("is not deleted yet: the owner of slot")
        },
    );
    assert_eq!(held_of(promoted, &cut.all_brought()).len(), 80);
    assert!(import_cleanup_slots(promoted) > 0);
    assert_held_kept(&cut, promoted);

    cut.wait_source_done();
    wait_until(
        "what the import brought to be deleted",
        Duration::from_secs(60),
        || held_of(promoted, &cut.all_brought()).is_empty(),
    );
    assert_held_kept(&cut, promoted);
    assert!(
        promoted
            .log()
            .contains("deleted the 80 key(s) it brought, and kept 31 this node held before it"),
        "{}",
        promoted.log()
    );
    assert_eq!(import_cleanup_slots(promoted), 0);
    wait_until(
        "the promoted node to forget the import",
        Duration::from_secs(10),
        || followed_file(promoted).is_none(),
    );
    // The other replica, now the promoted node's, has the same keys.
    wait_until(
        "the other replica to follow the promoted node",
        Duration::from_secs(60),
        || all_keys(other) == all_keys(promoted),
    );
    assert_eq!(import_cleanup_slots(other), 0);
    assert!(!other.log().contains("deleted the 80 key(s) it brought"));

    import_again_from(&cut, promoted);
    wait_until(
        "the other replica to have the slots as imported",
        Duration::from_secs(30),
        || all_keys(other) == all_keys(promoted),
    );
}

/// A replica that does not ask for its master's imports, as one of an
/// earlier release, and a replica of a master that does not tell of them,
/// as one of an earlier release, know of no import: promoted, they keep
/// what it brought, as before, and CLUSTER ORPHANSLOTS lists it.
#[test]
fn without_the_slot_imports_capability_a_promoted_replica_keeps_the_keys_as_before() {
    let hide = [("KIVIDB_TEST_NO_SLOT_IMPORTS_CAPABILITY", "1")];
    for (replica_env, b_env) in [(&hide[..], &[][..]), (&[][..], &hide[..])] {
        let mut cut = import_cut_short(1, &[], replica_env, b_env, 20_000, brought_everywhere);
        assert!(followed_file(&cut.replicas[0]).is_none());
        let p = cut.kill_destination();
        let promoted = &cut.replicas[p];
        cut.wait_source_done();
        // Long enough for a cleanup to have run.
        std::thread::sleep(Duration::from_secs(10));
        assert_eq!(held_of(promoted, &cut.all_brought()).len(), 80);
        assert_held_kept(&cut, promoted);
        assert_eq!(import_cleanup_slots(promoted), 0);
        let a_id = cut.nodes[0].id();
        assert_eq!(
            orphan_slots(promoted),
            vec![
                (cut.t, cut.t, 40, Some(a_id.clone())),
                (cut.s, cut.s, 71, Some(a_id))
            ]
        );
        // The stream to it was not disturbed: it did not resync.
        assert!(!promoted.log().contains("resyncing in full"));
    }
}

/// The destination is killed once it has looked at the keys it held of the
/// slots, before it has told its replica (failpoint `import-noting`): the
/// replica knows only that an import began, with nothing asked of the
/// source yet. Promoted, it deletes nothing, and the import sent again
/// completes.
#[test]
fn a_destination_killed_before_its_replica_heard_it_looked_leaves_every_key() {
    let env = [("KIVIDB_TEST_FAILPOINTS", "import-noting")];
    let mut cut = import_cut_short(1, &[], &[], &env, 0, |cut| {
        cut.nodes[1].dir.join("failpoint.import-noting.1").exists()
    });
    // The replica has heard the import begin.
    wait_until(
        "the replica to know of the import",
        Duration::from_secs(10),
        || followed_file(&cut.replicas[0]).is_some_and(|f| f.contains(&cut.task_id)),
    );
    let p = cut.kill_destination();
    let promoted = &cut.replicas[p];
    assert!(held_of(promoted, &cut.all_brought()).is_empty());
    wait_until("it to forget the import", Duration::from_secs(60), || {
        followed_file(promoted).is_none()
    });
    assert!(
        promoted.log().contains("it had brought nothing"),
        "{}",
        promoted.log()
    );
    assert_held_kept(&cut, promoted);
    import_again_from(&cut, promoted);
}

/// Killed once its replica knows what it held, before anything has arrived
/// (failpoint `import-noted`): promoted, the replica deletes nothing, as
/// nothing was brought, and the import sent again completes.
#[test]
fn a_destination_killed_before_any_key_arrived_leaves_every_key() {
    let env = [("KIVIDB_TEST_FAILPOINTS", "import-noted")];
    let mut cut = import_cut_short(1, &[], &[], &env, 0, |cut| {
        cut.nodes[1].dir.join("failpoint.import-noted.1").exists()
    });
    wait_until(
        "the replica to know of the import",
        Duration::from_secs(10),
        || followed_file(&cut.replicas[0]).is_some_and(|f| f.contains(&cut.task_id)),
    );
    let p = cut.kill_destination();
    let promoted = &cut.replicas[p];
    wait_until("the cleanup to end", Duration::from_secs(60), || {
        followed_file(promoted).is_none()
    });
    assert!(held_of(promoted, &cut.all_brought()).is_empty());
    assert_held_kept(&cut, promoted);
    import_again_from(&cut, promoted);
}

/// The destination took the slots over, and told its replica the import
/// ended, but neither its claim nor its answer went out before it was
/// killed (`KIVIDB_TEST_TAKEOVER_LOST_MS`). The replica, promoted, does not
/// own the slots, but deletes nothing of them: the import completed, and
/// those keys may be the slots' only copy.
#[test]
fn an_import_its_replica_heard_end_is_never_cleaned_up() {
    let env = [("KIVIDB_TEST_TAKEOVER_LOST_MS", "30000")];
    let mut cut = import_cut_short(1, &[], &[], &env, 0, |cut| {
        cut.nodes[1]
            .log()
            .contains("the TAKEOVER's reply and claim are held back")
    });
    wait_until(
        "the replica to hear the import ended",
        Duration::from_secs(20),
        || followed_file(&cut.replicas[0]).is_none() && brought_everywhere(&cut),
    );
    let p = cut.kill_destination();
    let promoted = &cut.replicas[p];
    cut.wait_source_done();
    std::thread::sleep(Duration::from_secs(10));
    assert_eq!(held_of(promoted, &cut.all_brought()).len(), 80);
    assert_held_kept(&cut, promoted);
    assert_eq!(import_cleanup_slots(promoted), 0);
}

/// A replica that did not see the import begin: added part way (a full
/// sync), or restarted part way. It knows the import by its slots: promoted,
/// it deletes every key of the slot of which nothing was held before, and
/// keeps every key of the one that had some.
fn a_replica_that_did_not_see_the_import_begin(restart: bool) {
    let aof = ["--aof", "--appendfsync", "always"];
    let mut cut = import_cut_short(
        usize::from(restart),
        &aof,
        &[],
        &[],
        40_000,
        brought_everywhere,
    );
    if restart {
        cut.replicas[0].restart();
    } else {
        let late = add_replica_with(&cut.nodes, &cut.nodes[1], &aof, &[]);
        cut.replicas.push(late);
    }
    let replica = &cut.replicas[0];
    wait_until("the replica to sync", Duration::from_secs(30), || {
        replica.repl_info("master_link_status").as_deref() == Some("up")
            && held_of(replica, &cut.all_brought()).len() == 80
            && followed_file(replica).is_some_and(|f| f.contains(&cut.task_id))
    });
    // And to have streamed since, or it does not stand for election: a
    // write it has applied, and a turn of its reader after.
    let mut b = cut.nodes[1].conn();
    set_all(&mut b, &cut.own[..1], "own");
    assert_eq!(b.cmd(&["WAIT", "1", "5000"]).int(), 1);
    std::thread::sleep(Duration::from_secs(1));
    let p = cut.kill_destination();
    let promoted = &cut.replicas[p];
    cut.wait_source_done();
    wait_until(
        "what was brought of the slot that had no keys to be deleted",
        Duration::from_secs(60),
        || held_of(promoted, &cut.brought2).is_empty(),
    );
    wait_until("it to forget the import", Duration::from_secs(30), || {
        followed_file(promoted).is_none()
    });
    assert_eq!(held_of(promoted, &cut.brought), cut.brought);
    assert_held_kept(&cut, promoted);
}

#[test]
fn a_replica_attached_part_way_keeps_every_key_of_a_slot_that_had_any() {
    a_replica_that_did_not_see_the_import_begin(false);
}

#[test]
fn a_replica_restarted_part_way_keeps_every_key_of_a_slot_that_had_any() {
    a_replica_that_did_not_see_the_import_begin(true);
}

/// The promoted node is killed in the middle of its cleanup (failpoint
/// `import-cleanup-deleting`, after its first batch). Its replica, the
/// destination's other one, heard of the import from both, and promoted
/// in turn carries the cleanup on: the keys held before stay, and what the
/// import brought goes.
#[test]
fn a_second_failover_during_the_cleanup_carries_it_on() {
    let env = [("KIVIDB_TEST_FAILPOINTS", "import-cleanup-deleting")];
    let mut cut = import_cut_short(2, &[], &env, &[], 20_000, brought_everywhere);
    let p = cut.kill_destination();
    cut.wait_source_done();
    let held = reached(
        &cut.replicas[p],
        "import-cleanup-deleting",
        Duration::from_secs(60),
    );
    let left = held_of(&cut.replicas[p], &cut.all_brought()).len();
    assert!(left < 80, "{left} left after the first batch");
    let q = 1 - p;
    // It follows the promoted node, and has its first batch.
    wait_until(
        "the other replica to follow",
        Duration::from_secs(60),
        || {
            cut.replicas[q].repl_info("master_link_status").as_deref() == Some("up")
                && held_of(&cut.replicas[q], &cut.all_brought()).len() == left
        },
    );
    assert!(followed_file(&cut.replicas[q]).is_some_and(|f| f.contains(&cut.task_id)));
    cut.replicas[p].kill();
    let _ = std::fs::remove_file(&held);
    wait_until(
        "the other replica to be promoted",
        Duration::from_secs(60),
        || cut.replicas[q].is_master(),
    );
    let node = &cut.replicas[q];
    // Held at its own first batch too, if it has any left: let go, until
    // the import is forgotten. Not only until the keys are gone: the
    // failpoint comes after the batch's deletes, so a first batch that is
    // also the last (what is left is one slot's keys, in one shard) is held
    // there once they are gone, and the import is forgotten only once it
    // is let go (#904).
    let again = node.dir.join("failpoint.import-cleanup-deleting.1");
    wait_until(
        "what the import brought to be deleted, and the import to be forgotten",
        Duration::from_secs(90),
        || {
            let _ = std::fs::remove_file(&again);
            held_of(node, &cut.all_brought()).is_empty() && followed_file(node).is_none()
        },
    );
    assert_held_kept(&cut, node);
}

/// The promoted node restarts in the middle of its cleanup. It knows from
/// its file which slots had keys before, not which keys: it keeps every key
/// of those, and deletes what is left of the other.
#[test]
fn a_restart_during_the_cleanup_keeps_every_key_of_a_slot_that_had_any() {
    let env = [("KIVIDB_TEST_FAILPOINTS", "import-cleanup-deleting")];
    let aof = ["--aof", "--appendfsync", "always"];
    let mut cut = import_cut_short(1, &aof, &env, &[], 20_000, brought_everywhere);
    let p = cut.kill_destination();
    cut.wait_source_done();
    let held = reached(
        &cut.replicas[p],
        "import-cleanup-deleting",
        Duration::from_secs(60),
    );
    cut.replicas[p].kill();
    assert!(followed_file(&cut.replicas[p]).is_some_and(|f| f.contains(&cut.task_id)));
    cut.replicas[p].spawn();
    let node = &cut.replicas[p];
    wait_until("it to say what it kept", Duration::from_secs(30), || {
        node.log()
            .contains("every key of a slot that had keys before is kept")
    });
    // Held at the failpoint again once it has restarted, if anything is
    // left: let go each time.
    wait_until(
        "what is left of the slot that had no keys to be deleted, and the import to be \
         forgotten",
        Duration::from_secs(90),
        || {
            let _ = std::fs::remove_file(&held);
            held_of(node, &cut.brought2).is_empty() && followed_file(node).is_none()
        },
    );
    assert_held_kept(&cut, node);
}

/// The promoted node's cleanup waits (the source still has the slots
/// moving). Meanwhile slot `t` is given to it by hand (`SETSLOT NODE`),
/// clients write to it there, and it is given to C by hand, its keys left
/// (#741 review). Those writes were acknowledged here, and are the only
/// copy: `t` is left out of the cleanup for good, and none of its keys,
/// those the import brought included, is deleted. `s` is cleaned up.
#[test]
fn a_slot_that_came_to_the_promoted_node_is_left_out_of_the_cleanup() {
    let mut cut = import_cut_short(1, &[], &[], &[], 60_000, brought_everywhere);
    let p = cut.kill_destination();
    let node = &cut.replicas[p];
    wait_until(
        "the promoted node to say why it waits",
        Duration::from_secs(30),
        || node.log().contains("is not deleted yet"),
    );
    let t = cut.t.to_string();
    let node_id = node.id();
    let r = node
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &t, "NODE", &node_id]);
    assert!(r.is_ok(), "{r:?}");
    let written = keys_of_slot(cut.t, "acked", 20);
    let mut c = node.conn();
    set_all(&mut c, &written, "acked");
    // `SETSLOT NODE` to another node is refused while it holds keys of the
    // slot; `DELSLOTS` and `ADDSLOTS` are not.
    for at in [node, &cut.nodes[2]] {
        let r = at.conn().cmd(&["CLUSTER", "DELSLOTS", &t]);
        assert!(r.is_ok(), "{r:?}");
    }
    let r = cut.nodes[2].conn().cmd(&["CLUSTER", "ADDSLOTS", &t]);
    assert!(r.is_ok(), "{r:?}");
    // A claim at a new epoch, over the promoted node's own of `t`.
    cut.nodes[2].conn().cmd(&["CLUSTER", "BUMPEPOCH"]);
    wait_until("the node to see C own t", Duration::from_secs(90), || {
        node.conn()
            .cmd(&["GET", &written[0]])
            .err()
            .is_some_and(|e| e.contains(&format!("127.0.0.1:{}", cut.nodes[2].port)))
    });
    cut.wait_source_done();
    wait_until(
        "what the import brought of s to be deleted",
        Duration::from_secs(60),
        || held_of(node, &cut.brought).is_empty(),
    );
    wait_until("it to forget the import", Duration::from_secs(30), || {
        followed_file(node).is_none()
    });
    assert_eq!(held_of(node, &written), written, "acknowledged writes lost");
    assert_eq!(held_of(node, &cut.brought2), cut.brought2);
    assert_held_kept(&cut, node);
    assert!(
        node.log()
            .contains("came to this node: left out of it for good"),
        "{}",
        node.log()
    );
}

/// `CLUSTER RESET` on a replica that knows of an import of its master
/// forgets it: the node is no one's replica, nor in that cluster. Joined to
/// the cluster again, where the source owns the slots, it deletes nothing
/// of them, and an import of them is not refused for them.
#[test]
fn cluster_reset_forgets_the_imports_of_the_old_master() {
    let cut = import_cut_short(1, &[], &[], &[], 60_000, brought_everywhere);
    let replica = &cut.replicas[0];
    assert!(followed_file(replica).is_some_and(|f| f.contains(&cut.task_id)));
    let r = replica.conn().cmd(&["CLUSTER", "RESET", "SOFT"]);
    assert!(r.is_ok(), "{r:?}");
    assert!(followed_file(replica).is_none());
    assert!(replica.is_master());
    // The import ends, the source keeps the slots, and nothing is moving.
    let mut b = cut.nodes[1].conn();
    let canceled = b.cmd(&["CLUSTER", "MIGRATION", "CANCEL", "ID", &cut.task_id]);
    assert_eq!(canceled.int(), 1);
    cut.wait_source_done();
    let r = replica.conn().cmd(&[
        "CLUSTER",
        "MEET",
        "127.0.0.1",
        &cut.nodes[0].port.to_string(),
    ]);
    assert!(r.is_ok(), "{r:?}");
    let a_id = cut.nodes[0].id();
    wait_until(
        "it to see the source own the slots",
        Duration::from_secs(30),
        || {
            orphan_slots(replica)
                .iter()
                .any(|(start, _, _, owner)| *start == cut.t && owner.as_deref() == Some(&*a_id))
        },
    );
    // Well past the time a cleanup takes once the source is settled.
    std::thread::sleep(Duration::from_secs(10));
    assert_eq!(held_of(replica, &cut.all_brought()).len(), 80);
    assert_eq!(import_cleanup_slots(replica), 0);
    let r = replica.conn().cmd(&cut.import_args());
    assert!(
        r.err().is_none_or(|e| !e.contains("still to be deleted")),
        "{r:?}"
    );
}

/// With a KiviDB 1.2 replica of the destination (`KIVIDB_1_2_BIN`), which
/// does not ask for the markers: none is sent to it, its stream is not
/// disturbed, and promoted it keeps what the import brought, as 1.2 does.
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn a_1_2_replica_of_a_destination_is_sent_no_marker() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let env = [("KIVIDB_TEST_NODE_BIN", bin.as_str())];
    let mut cut = import_cut_short(1, &[], &env, &[], 20_000, brought_everywhere);
    let replica = &cut.replicas[0];
    let version = replica.conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    // In step with its master: every write came through, nothing else.
    assert_eq!(
        replica.conn().cmd(&["DBSIZE"]).int(),
        cut.nodes[1].conn().cmd(&["DBSIZE"]).int()
    );
    assert!(
        !replica.log().contains("KIVIDB.IMPORTS"),
        "{}",
        replica.log()
    );
    let p = cut.kill_destination();
    let promoted = &cut.replicas[p];
    cut.wait_source_done();
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(held_of(promoted, &cut.all_brought()).len(), 80);
    assert_held_kept(&cut, promoted);
}

/// With a KiviDB 1.2 destination (`KIVIDB_1_2_BIN`), which sends no marker,
/// and a replica of this release: the replica knows of no import, and
/// promoted keeps what it brought, as before.
#[test]
#[ignore = "needs a 1.2 binary in KIVIDB_1_2_BIN"]
fn a_replica_of_a_1_2_destination_knows_of_no_import() {
    let bin = std::env::var("KIVIDB_1_2_BIN").expect("KIVIDB_1_2_BIN");
    let env = [("KIVIDB_TEST_NODE_BIN", bin.as_str())];
    let mut cut = import_cut_short(1, &[], &[], &env, 20_000, brought_everywhere);
    let version = cut.nodes[1].conn().cmd(&["INFO", "server"]).text();
    assert!(version.contains("kividb_version:1.2."), "{version}");
    assert!(followed_file(&cut.replicas[0]).is_none());
    let p = cut.kill_destination();
    let promoted = &cut.replicas[p];
    cut.wait_source_done();
    std::thread::sleep(Duration::from_secs(10));
    assert_eq!(held_of(promoted, &cut.all_brought()).len(), 80);
    assert_held_kept(&cut, promoted);
    assert_eq!(import_cleanup_slots(promoted), 0);
}

/// `n` keys of `slot`, `{tag}:prefix:i`.
fn keys_of_slot(slot: u16, prefix: &str, n: usize) -> Vec<String> {
    let tag = (0..)
        .map(|i| format!("t{i}"))
        .find(|t| slot_of(t) == slot)
        .unwrap();
    (0..n).map(|i| format!("{{{tag}}}:{prefix}:{i}")).collect()
}

/// Give each slot of `moves` to its node by hand: `DELSLOTS` on every node
/// of `nodes`, then `ADDSLOTS` there. The keys the old owner had of them
/// stay where they are.
fn give_slots(nodes: &[Node], moves: &[(u16, &Node)]) {
    for node in nodes {
        for (slot, _) in moves {
            let r = node.conn().cmd(&["CLUSTER", "DELSLOTS", &slot.to_string()]);
            assert!(r.is_ok(), "{r:?}");
        }
    }
    // The old owner's claim, from before its own DELSLOTS, can still reach
    // a node that deleted the slot first: deleted again there, until no node
    // has an owner for it.
    for (slot, _) in moves {
        wait_until("the slot to be no one's", Duration::from_secs(20), || {
            let mut none = true;
            for node in nodes {
                if owner_in_view_of(node, *slot).is_some() {
                    none = false;
                    let _ = node.conn().cmd(&["CLUSTER", "DELSLOTS", &slot.to_string()]);
                }
            }
            none
        });
    }
    for (slot, to) in moves {
        let r = to.conn().cmd(&["CLUSTER", "ADDSLOTS", &slot.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
}

/// Of `keys`, those `node` holds (`KEYS`, which answers for any slot).
fn held_of(node: &Node, keys: &[String]) -> Vec<String> {
    let here = all_keys(node);
    keys.iter()
        .filter(|k| here.binary_search(k).is_ok())
        .cloned()
        .collect()
}

/// A slot that comes to this node while a `CLUSTER DROPORPHANS` runs keeps
/// every key this node still has of it, those the owner does not have
/// above all: they may be the only copy. What gives a node a slot used to
/// take the run for a deletion of every key of the slot, and delete them
/// all first (#744 review). Each way: `SETSLOT IMPORTING`, `ADDSLOTS`, and
/// an atomic import, with the run held after its first batch.
#[test]
fn droporphans_leaves_the_keys_of_a_slot_that_comes_here_while_it_runs() {
    let (nodes, _) = form_cluster_with_env(3, &[("KIVIDB_TEST_FAILPOINTS", ORPHANS_HELD)]);
    let slots = [10u16, 20, 30];
    let keys: Vec<Vec<String>> = slots
        .iter()
        .map(|&slot| keys_of_slot(slot, "k", 300))
        .collect();
    let mut c = nodes[0].conn();
    for k in &keys {
        set_all(&mut c, k, "old");
    }
    give_slots(
        &nodes,
        &slots.iter().map(|&s| (s, &nodes[1])).collect::<Vec<_>>(),
    );
    let id1 = nodes[1].id();
    wait_until(
        "the old owner to see the new one own the slots",
        Duration::from_secs(30),
        || {
            orphan_slots(&nodes[0])
                == slots
                    .iter()
                    .map(|&s| (s, s, 300, Some(id1.clone())))
                    .collect::<Vec<_>>()
        },
    );
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    // The owner has the first 100 keys of each slot: only those may be
    // deleted here. The other 200 are the only copy.
    for k in &keys {
        set_all(&mut nodes[1].conn(), &k[..100], "new");
    }
    let held = |hit: usize| nodes[0].dir.join(format!("failpoint.{ORPHANS_HELD}.{hit}"));
    // Starts a run of `slot`, held after its first batch.
    let start = |c: &mut Conn, slot: u16, hit: usize| {
        let r = c.cmd(&["CLUSTER", "DROPORPHANS", "SLOT", &slot.to_string()]);
        assert_eq!(r, Resp::Int(300), "{r:?}");
        wait_until(
            "the run to be held after its first batch",
            Duration::from_secs(30),
            || held(hit).exists(),
        );
    };
    // Lets it go on, and checks it left the slot and what it keeps; with
    // `imported`, the keys the owner had came back over the import.
    let finish = |hit: usize, slot_keys: &[String], imported: bool| -> i64 {
        std::fs::remove_file(held(hit)).unwrap();
        let (state, deleted, _, reason) = drop_outcome(&nodes[0]);
        assert_eq!(state, "stopped", "{reason}");
        assert!(reason.contains("came to this node"), "{reason}");
        assert!(deleted <= 100, "{deleted}");
        let here = held_of(&nodes[0], slot_keys);
        let lost: Vec<&String> = slot_keys[100..]
            .iter()
            .filter(|k| !here.contains(k))
            .collect();
        assert!(
            lost.is_empty(),
            "{} keys only this node had lost: {lost:?}",
            lost.len()
        );
        let expected = if imported { 300 } else { 300 - deleted };
        assert_eq!(here.len() as i64, expected, "deleted {deleted}");
        deleted
    };

    // SETSLOT IMPORTING.
    start(&mut c, slots[0], 1);
    let r = c.cmd(&["CLUSTER", "SETSLOT", "10", "IMPORTING", &id1]);
    assert!(r.is_ok(), "{r:?}");
    finish(1, &keys[0], false);
    assert!(c.cmd(&["CLUSTER", "SETSLOT", "10", "STABLE"]).is_ok());

    // ADDSLOTS, once the owner has given it up.
    start(&mut c, slots[1], 2);
    for node in &nodes {
        let r = node.conn().cmd(&["CLUSTER", "DELSLOTS", "20"]);
        assert!(r.is_ok(), "{r:?}");
    }
    let r = c.cmd(&["CLUSTER", "ADDSLOTS", "20"]);
    assert!(r.is_ok(), "{r:?}");
    let deleted = finish(2, &keys[1], false);
    // Its own now: the keys it kept are as they were.
    let changed = not_as_written(&nodes[0], &keys[1][100..], "old");
    assert!(changed.is_empty(), "{changed:?}");
    assert_eq!(
        not_as_written(&nodes[0], &keys[1][..100], "old").len() as i64,
        deleted
    );

    // An atomic import from the owner.
    start(&mut c, slots[2], 3);
    let task = c
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "30", "30"])
        .text();
    assert_eq!(task.len(), 40, "{task}");
    wait_import_completed(&nodes[0], &task);
    finish(3, &keys[2], true);
    // The owner's 100 came over it; the 200 only this node had are as they
    // were.
    let changed = not_as_written(&nodes[0], &keys[2][100..], "old");
    assert!(changed.is_empty(), "{changed:?}");
    let changed = not_as_written(&nodes[0], &keys[2][..100], "new");
    assert!(changed.is_empty(), "{changed:?}");
}

/// The owner of `slot` in `node`'s `CLUSTER NODES`.
fn owner_seen(node: &Node, slot: u16) -> Option<String> {
    let nodes = node.conn().cmd(&["CLUSTER", "NODES"]).text();
    nodes
        .lines()
        .find(|row| {
            row.split(' ').skip(8).any(|range| {
                let mut ends = range.split('-').map(|n| n.parse::<u16>().ok());
                match (ends.next().flatten(), ends.next()) {
                    (Some(start), None) => start == slot,
                    (Some(start), Some(Some(end))) => (start..=end).contains(&slot),
                    _ => false,
                }
            })
        })
        .map(|row| row.split(' ').next().unwrap_or_default().to_string())
}

/// `CLUSTER DROPORPHANS` asks each owner about its own keys, when a batch
/// holds keys of slots of two owners (two slots of one shard), and key names
/// of any bytes come through whole: spaces, CR LF, NUL, UTF-8. Only the keys
/// each owner has are deleted (#744 review).
#[test]
fn droporphans_asks_each_owner_about_its_own_keys_whatever_their_names() {
    let (nodes, _) = form_cluster(3);
    // One shard of up to 2048: their keys share batches.
    let (a, b) = (100u16, 100 + 2048);
    let named = |slot: u16| -> Vec<String> {
        let tag = keys_of_slot(slot, "x", 1)[0]
            .split('}')
            .next()
            .unwrap()
            .to_string()
            + "}";
        let mut keys = keys_of_slot(slot, "k", 150);
        keys.extend((0..10).map(|i| format!("{tag} a b\r\n\0é\t{i}")));
        keys
    };
    let (keys_a, keys_b) = (named(a), named(b));
    let mut c = nodes[0].conn();
    set_all(&mut c, &keys_a, "v");
    set_all(&mut c, &keys_b, "v");
    give_slots(&nodes, &[(a, &nodes[1]), (b, &nodes[2])]);
    let (id1, id2) = (nodes[1].id(), nodes[2].id());
    wait_until(
        "the old owner to see the new owners",
        Duration::from_secs(30),
        || {
            orphan_slots(&nodes[0])
                == vec![
                    (a, a, 160, Some(id1.clone())),
                    (b, b, 160, Some(id2.clone())),
                ]
        },
    );
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    // Each owner has the first 100 plain keys and the even-numbered named
    // ones.
    let has = |keys: &[String]| -> Vec<String> {
        keys.iter()
            .enumerate()
            .filter(|(i, _)| *i < 100 || (*i >= 150 && i % 2 == 0))
            .map(|(_, k)| k.clone())
            .collect()
    };
    set_all(&mut nodes[1].conn(), &has(&keys_a), "w");
    set_all(&mut nodes[2].conn(), &has(&keys_b), "w");

    assert_eq!(c.cmd(&["CLUSTER", "DROPORPHANS"]), Resp::Int(320));
    let (state, deleted, kept, reason) = drop_outcome(&nodes[0]);
    assert_eq!(
        (state.as_str(), deleted, kept),
        ("done", 210, 110),
        "{reason}"
    );
    let mut left: Vec<String> = keys_a
        .iter()
        .chain(&keys_b)
        .filter(|k| !has(&keys_a).contains(k) && !has(&keys_b).contains(k))
        .cloned()
        .collect();
    left.sort();
    assert_eq!(all_keys(&nodes[0]), left);
    assert_eq!(nodes[1].conn().cmd(&["DBSIZE"]).int(), 105);
    assert_eq!(nodes[2].conn().cmd(&["DBSIZE"]).int(), 105);
    assert_eq!(
        orphan_slots(&nodes[0]),
        vec![(a, a, 55, Some(id1)), (b, b, 55, Some(id2))]
    );
}

/// A master that becomes a replica while its `CLUSTER DROPORPHANS` runs (a
/// failover by its replica) stops it: its keys are its new master's from
/// then on. What it had not deleted stays, on both (#744 review).
#[test]
fn droporphans_stops_when_the_node_becomes_a_replica() {
    let (nodes, _) = form_cluster_with_env(2, &[("KIVIDB_TEST_FAILPOINTS", ORPHANS_HELD)]);
    let replica = add_replica(&nodes, &nodes[0]);
    wait_cluster_ok(&[&nodes[0], &nodes[1], &replica], 3);
    let slot = 10u16;
    let keys = keys_of_slot(slot, "k", 300);
    let mut c = nodes[0].conn();
    set_all(&mut c, &keys, "v");
    assert_eq!(c.cmd(&["WAIT", "1", "5000"]).int(), 1);
    // Its replica forgets the slot too: else it keeps it as its master's,
    // and would claim it on taking over.
    let r = replica
        .conn()
        .cmd(&["CLUSTER", "DELSLOTS", &slot.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    give_slots(&nodes, &[(slot, &nodes[1])]);
    let id1 = nodes[1].id();
    wait_until(
        "the old owner to see the new one own the slot",
        Duration::from_secs(30),
        || orphan_slots(&nodes[0]) == vec![(slot, slot, 300, Some(id1.clone()))],
    );
    // Its replica too: taking over, it must not claim the slot.
    wait_until(
        "the replica to see the new owner",
        Duration::from_secs(30),
        || owner_seen(&replica, slot).as_deref() == Some(id1.as_str()),
    );
    wait_cluster_ok(&[&nodes[0], &nodes[1], &replica], 3);
    // The owner has them all.
    set_all(&mut nodes[1].conn(), &keys, "w");

    assert_eq!(c.cmd(&["CLUSTER", "DROPORPHANS"]), Resp::Int(300));
    let held = nodes[0].dir.join(format!("failpoint.{ORPHANS_HELD}.1"));
    wait_until(
        "the run to be held after its first batch",
        Duration::from_secs(30),
        || held.exists(),
    );
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    wait_until("the replica to take over", Duration::from_secs(60), || {
        replica.is_master() && !nodes[0].is_master()
    });
    std::fs::remove_file(&held).unwrap();
    let (state, deleted, _, reason) = drop_outcome(&nodes[0]);
    assert_eq!(state, "stopped", "{reason}");
    assert!(reason.contains("became a replica"), "{reason}");
    assert!(deleted > 0 && deleted <= 128, "{deleted}");
    assert_eq!(held_of(&replica, &keys).len() as i64, 300 - deleted);
    wait_until(
        "the old master to have its new master's keys",
        Duration::from_secs(30),
        || all_keys(&nodes[0]) == all_keys(&replica),
    );
}

// ── A slot back while its old keys are deleted (#353) ─────────────────────────

/// The failpoints at which a node's deletion of the keys of slots it has
/// lost waits, in its first batch: after it (`slot-keys-deleting`), or with
/// the batch's keys picked and not yet deleted (`slot-keys-checked`).
const DELETING: &str = "slot-keys-deleting";
const CHECKED: &str = "slot-keys-checked";

/// A slot lost, and the deletion of its keys held part way.
struct HeldDeletion {
    nodes: Vec<Node>,
    slot: u16,
    /// The hash tag of the slot's keys.
    tag: String,
    old: Vec<String>,
    /// The failpoint's file: removing it lets the deletion go on.
    held: PathBuf,
}

/// Two masters. The first has lost a slot to the second, by the second's
/// claim at a newer epoch, with 2000 keys of it, and its deletion of them is
/// held at the failpoint `at`.
fn a_slot_lost_with_its_deletion_held(at: &str) -> HeldDeletion {
    let (nodes, ranges) = form_cluster_with_env(2, &[("KIVIDB_TEST_FAILPOINTS", at)]);
    let (loser, winner) = (&nodes[0], &nodes[1]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "back");
    let slot = slot_of(&tag);
    let old: Vec<String> = (0..2000).map(|i| format!("{{{tag}}}:old:{i}")).collect();
    let sets: Vec<Vec<&str>> = old.iter().map(|k| vec!["SET", k.as_str(), "old"]).collect();
    assert!(loser.conn().pipeline(&sets).iter().all(Resp::is_ok));

    let mut w = winner.conn();
    let bumped = w.cmd(&["CLUSTER", "BUMPEPOCH"]);
    assert!(bumped.err().is_none(), "{bumped:?}");
    let r = w.cmd(&[
        "CLUSTER",
        "SETSLOT",
        &slot.to_string(),
        "NODE",
        &winner.id(),
    ]);
    assert!(r.is_ok(), "{r:?}");
    let held = loser.dir.join(format!("failpoint.{at}.1"));
    wait_until(
        "the deletion of the lost slot's keys to be held part way",
        Duration::from_secs(30),
        || held.exists(),
    );
    let left = loser
        .conn()
        .cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot.to_string()])
        .int();
    assert!(
        left > 0 && left <= old.len() as i64,
        "{left} of {} keys left",
        old.len()
    );
    HeldDeletion {
        nodes,
        slot,
        tag,
        old,
        held,
    }
}

impl HeldDeletion {
    /// Write to the slot on the first node, which has it back: 300 new
    /// keys, and every seventh of the old ones again, each after `ASKING`
    /// if `asking`. The keys whose write was acknowledged.
    fn write(&self, conn: &mut Conn, asking: bool) -> Vec<String> {
        let keys: Vec<String> = (0..300)
            .map(|i| format!("{{{}}}:new:{i}", self.tag))
            .chain(self.old.iter().step_by(7).cloned())
            .collect();
        let mut commands: Vec<Vec<&str>> = Vec::new();
        for key in &keys {
            if asking {
                commands.push(vec!["ASKING"]);
            }
            commands.push(vec!["SET", key.as_str(), "new"]);
        }
        let replies = conn.pipeline(&commands);
        let sets = replies
            .iter()
            .skip(usize::from(asking))
            .step_by(1 + usize::from(asking));
        let written: Vec<String> = keys
            .iter()
            .zip(sets)
            .filter(|(_, reply)| reply.is_ok())
            .map(|(key, _)| key.clone())
            .collect();
        assert_eq!(written.len(), keys.len(), "{replies:?}");
        written
    }

    /// Let the deletion go on, and wait for it to end: for the lines it
    /// writes then, and only then, about the slots "owned by another node":
    /// "done with the keys of", which it writes however it ends, after
    /// "kept the keys of" or "stopped deleting" if it did (and, before
    /// #353, "deleted N key(s)", which it wrote only if it deleted any).
    fn go_on(&self) {
        let loser = &self.nodes[0];
        let _ = std::fs::remove_file(&self.held);
        wait_until(
            "the deletion of the lost slot's keys to end",
            Duration::from_secs(30),
            || loser.log().contains("slot(s) owned by another node"),
        );
    }

    /// Every key in `written` is on the first node, as written. They used
    /// to be deleted with the slot's old keys (#353).
    fn assert_kept(&self, written: &[String]) {
        let loser = &self.nodes[0];
        let mut l = loser.conn();
        let lost: Vec<&String> = written
            .iter()
            .filter(|key| !matches!(l.cmd(&["GET", key]), Resp::Bulk(value) if value == b"new"))
            .collect();
        assert!(
            lost.is_empty(),
            "{} of {} acknowledged writes to the slot were deleted, e.g. {:?}\n{}",
            lost.len(),
            written.len(),
            lost.first(),
            loser.log()
        );
    }

    /// The slot has the keys of `written`, and none of the old ones besides:
    /// they were deleted before the slot came back.
    fn assert_only(&self, written: &[String]) {
        let count = self.nodes[0]
            .conn()
            .cmd(&["CLUSTER", "COUNTKEYSINSLOT", &self.slot.to_string()])
            .int();
        assert_eq!(count, written.len() as i64);
    }
}

/// A slot imported back with `SETSLOT IMPORTING` and `ASKING` writes, as
/// `redis-cli --cluster reshard` moves one, while the keys this node had of
/// it before it lost the slot were still being deleted, and the deletion is
/// held part way meanwhile. The deletion went on, and deleted the
/// acknowledged writes with them (#353). It now leaves the slot once it is
/// back, and `SETSLOT IMPORTING` deletes the old keys first, as Redis has
/// deleted them before it answers anything else.
#[test]
fn keys_imported_back_with_asking_while_the_old_keys_were_deleted_are_kept() {
    let held = a_slot_lost_with_its_deletion_held(DELETING);
    let (loser, winner) = (&held.nodes[0], &held.nodes[1]);
    let (loser_id, winner_id) = (loser.id(), winner.id());
    let slot = held.slot.to_string();
    let mut l = loser.conn();
    let r = l.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &winner_id]);
    assert!(r.is_ok(), "{r:?}");
    let r = winner
        .conn()
        .cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &loser_id]);
    assert!(r.is_ok(), "{r:?}");
    let written = held.write(&mut l, true);
    for node in [loser, winner] {
        let r = node
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &loser_id]);
        assert!(r.is_ok(), "{r:?}");
    }
    assert!(held.held.exists(), "the deletion was not held meanwhile");
    held.go_on();
    held.assert_kept(&written);
    held.assert_only(&written);
}

/// A slot imported back with `CLUSTER MIGRATION IMPORT`, and written to,
/// while the keys this node had of it were still being deleted, the
/// deletion held part way: the deletion deleted the writes (#353).
#[test]
fn keys_imported_back_atomically_while_the_old_keys_were_deleted_are_kept() {
    let held = a_slot_lost_with_its_deletion_held(DELETING);
    let loser = &held.nodes[0];
    let slot = held.slot.to_string();
    let mut l = loser.conn();
    let task_id = l
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &slot, &slot])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(loser, &task_id);
    let written = held.write(&mut l, false);
    assert!(held.held.exists(), "the deletion was not held meanwhile");
    held.go_on();
    held.assert_kept(&written);
    held.assert_only(&written);
}

/// A slot given back with `SETSLOT NODE` while the keys this node had of it
/// were still being deleted, and written to: the deletion deleted the
/// writes (#353).
#[test]
fn keys_written_to_a_slot_given_back_while_the_old_keys_were_deleted_are_kept() {
    let held = a_slot_lost_with_its_deletion_held(DELETING);
    let (loser, winner) = (&held.nodes[0], &held.nodes[1]);
    let loser_id = loser.id();
    let slot = held.slot.to_string();
    for node in [loser, winner] {
        let r = node
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &loser_id]);
        assert!(r.is_ok(), "{r:?}");
    }
    let written = held.write(&mut loser.conn(), false);
    held.go_on();
    held.assert_kept(&written);
    held.assert_only(&written);
}

/// The slot given back while a batch of the deletion has picked its keys
/// and not yet deleted them, and then written to by writes that lock no
/// key: a transaction's commands (every other old key) and a write of keys
/// of several shards (the rest). The batch used to delete what they had
/// written of its keys (#353). Giving the slot back now waits for the batch
/// to have deleted them, and the writes come after.
#[test]
fn writes_that_lock_no_key_while_a_batch_is_held_are_kept() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let held = a_slot_lost_with_its_deletion_held(CHECKED);
    let (loser, winner) = (&held.nodes[0], &held.nodes[1]);
    let loser_id = loser.id();
    let slot = held.slot.to_string();
    let given = AtomicBool::new(false);
    let written = std::thread::scope(|scope| {
        scope.spawn(|| {
            for node in [loser, winner] {
                let r = node
                    .conn()
                    .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &loser_id]);
                assert!(r.is_ok(), "{r:?}");
            }
            given.store(true, Ordering::SeqCst);
        });
        let writes = scope.spawn(|| {
            while !given.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            let mut l = loser.conn();
            let (even, odd): (Vec<&String>, Vec<&String>) = held
                .old
                .iter()
                .partition(|k| k.ends_with(['0', '2', '4', '6', '8']));
            let mut transaction: Vec<Vec<&str>> = vec![vec!["MULTI"]];
            transaction.extend(even.iter().map(|k| vec!["SET", k.as_str(), "new"]));
            transaction.push(vec!["EXEC"]);
            let replies = l.pipeline(&transaction);
            let exec = replies.last().unwrap();
            assert!(
                exec.array().len() == even.len() && exec.array().iter().all(Resp::is_ok),
                "{exec:?}"
            );
            let mut mset = vec!["MSET"];
            for key in &odd {
                mset.extend([key.as_str(), "new"]);
            }
            let r = l.cmd(&mset);
            assert!(r.is_ok(), "{r:?}");
            held.old.clone()
        });
        // Long enough for writes that do not wait for the batch to be done.
        let until = Instant::now() + Duration::from_secs(3);
        while !writes.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        held.go_on();
        writes.join().unwrap()
    });
    held.assert_kept(&written);
    held.assert_only(&written);
}

/// A batch of the deletion held with its keys picked, the lock of what
/// came back held with it, while `CLUSTER SLOT-STATS` walks the keyspace
/// and `ADDSLOTS` gives this node another slot. `SLOT-STATS` looked each
/// key's slot up with the key's shard locked: beside a batch waiting for
/// that shard and an `ADDSLOTS` waiting for the batch with the slot table
/// held, the three waited for each other, and the node stopped (#353). All
/// three end, and the node serves.
#[test]
fn slot_stats_and_addslots_beside_a_held_batch_end() {
    let held = a_slot_lost_with_its_deletion_held(CHECKED);
    let loser = &held.nodes[0];
    let mut l = loser.conn();
    // A slot of the loser's that no one else serves after this.
    let other = (0..=16383u16)
        .find(|&s| {
            s != held.slot && l.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &s.to_string()]).int() == 0
        })
        .unwrap()
        .to_string();
    let r = l.cmd(&["CLUSTER", "DELSLOTS", &other]);
    assert!(r.is_ok(), "{r:?}");
    let (stats, added) = std::thread::scope(|scope| {
        let added = scope.spawn(|| loser.conn().cmd(&["CLUSTER", "ADDSLOTS", &other]));
        let stats = scope.spawn(|| {
            loser
                .conn()
                .cmd(&["CLUSTER", "SLOT-STATS", "SLOTSRANGE", "0", "16383"])
        });
        std::thread::sleep(Duration::from_millis(500));
        held.go_on();
        (stats.join().unwrap(), added.join().unwrap())
    });
    assert!(added.is_ok(), "{added:?}");
    assert!(!stats.array().is_empty(), "{stats:?}");
    let key = (0..)
        .map(|i| format!("after:{i}"))
        .find(|k| slot_of(k).to_string() == other)
        .unwrap();
    wait_until(
        "the node to serve the slot it was given",
        Duration::from_secs(20),
        || l.cmd(&["SET", &key, "v"]).is_ok(),
    );
}

// ── Pub/Sub ───────────────────────────────────────────────────────────────────

/// A message published on one node reaches a subscriber connected to another.
/// `SSUBSCRIBE` is routed by its channel's slot, as in Redis: `MOVED` from a
/// node that does not have it, `CROSSSLOT` for channels of two slots. It
/// succeeded anywhere (#161).
#[test]
fn ssubscribe_is_routed_by_slot() {
    let (nodes, ranges) = form_cluster(2);
    let mine = key_in(ranges[0].0..=ranges[0].1, "chan");
    let theirs = key_in(ranges[1].0..=ranges[1].1, "chan");
    let mut c = nodes[0].conn();
    let reply = c.cmd(&["SSUBSCRIBE", &theirs]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("MOVED")),
        "{reply:?}"
    );
    let reply = c.cmd(&["SSUBSCRIBE", &mine, &theirs]);
    assert!(
        reply.err().is_some_and(|e| e.starts_with("CROSSSLOT")),
        "{reply:?}"
    );
    let reply = c.cmd(&["SSUBSCRIBE", &mine]);
    assert_eq!(reply.array()[0].text(), "ssubscribe", "{reply:?}");
}

#[test]
fn publish_reaches_subscribers_on_other_nodes() {
    let (nodes, _) = form_cluster(3);

    let mut sub = nodes[2].conn();
    let ack = sub.cmd(&["SUBSCRIBE", "news"]);
    assert_eq!(ack.array()[0].text(), "subscribe");

    // Published on a different node; the reply counts local receivers only.
    assert_eq!(nodes[0].conn().cmd(&["PUBLISH", "news", "hello"]).int(), 0);

    let msg = sub.read().expect("the forwarded message");
    let msg = msg.array();
    assert_eq!(msg[0].text(), "message");
    assert_eq!(msg[1].text(), "news");
    assert_eq!(msg[2].text(), "hello");
}

// ── Membership ────────────────────────────────────────────────────────────────

/// CLUSTER FORGET has to stick. The forgotten node is still running and still
/// has us in its table; its heartbeats, and other nodes' gossip about it,
/// used to bring it straight back.
#[test]
fn forgetting_a_node_is_not_undone_by_gossip() {
    let (nodes, _) = form_cluster(3);
    let gone = nodes[2].id();

    for node in &nodes[..2] {
        assert!(node.conn().cmd(&["CLUSTER", "FORGET", &gone]).is_ok());
    }
    // Several heartbeat rounds later it is still gone from both.
    std::thread::sleep(Duration::from_secs(4));
    for node in &nodes[..2] {
        let table = node.conn().cmd(&["CLUSTER", "NODES"]).text();
        assert!(!table.contains(&gone), "node came back:\n{table}");
        assert_eq!(node.cluster_info("cluster_known_nodes"), "2");
    }

    // You cannot forget yourself, or a node nobody knows.
    let me = nodes[0].id();
    assert!(
        nodes[0]
            .conn()
            .cmd(&["CLUSTER", "FORGET", &me])
            .err()
            .is_some()
    );
    assert!(
        nodes[0]
            .conn()
            .cmd(&["CLUSTER", "FORGET", &gone])
            .err()
            .is_some_and(|e| e.contains("Unknown node"))
    );
}

/// A MEET that nobody answers must not leave a handshake row behind.
#[test]
fn a_failed_meet_does_not_leave_a_handshake_entry() {
    let node = Node::start(&[]);
    let nobody = cluster_port();
    assert!(
        node.conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &nobody.to_string()])
            .is_ok()
    );
    wait_until(
        "the placeholder to be removed",
        Duration::from_secs(15),
        || {
            !node
                .conn()
                .cmd(&["CLUSTER", "NODES"])
                .text()
                .contains("handshake")
        },
    );
    assert_eq!(node.cluster_info("cluster_known_nodes"), "1");
}

/// A hard reset gives the node a new identity and an empty slate.
#[test]
fn cluster_reset_hard_assigns_a_new_identity() {
    let (nodes, _) = form_cluster(2);
    let before = nodes[1].id();
    assert!(nodes[1].conn().cmd(&["CLUSTER", "RESET", "HARD"]).is_ok());
    let after = nodes[1].id();
    assert_ne!(before, after);
    assert_eq!(nodes[1].cluster_info("cluster_known_nodes"), "1");
    assert_eq!(nodes[1].cluster_info("cluster_slots_assigned"), "0");
    assert_eq!(nodes[1].cluster_info("cluster_current_epoch"), "0");
}

// ── Configuration ─────────────────────────────────────────────────────────────

/// A cluster config file that cannot be read is fatal. It used to be replaced
/// with a fresh one — a new node id, no slots — after one log line.
#[test]
fn an_unreadable_cluster_config_file_is_fatal() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("nodes.conf"), "this is not a nodes.conf\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir.path())
        .args([
            "--port",
            &cluster_port().to_string(),
            "--bind",
            "127.0.0.1",
            "--io-model",
            "tokio",
            "--cluster-enabled",
            "yes",
            "--configfile",
            "kividb.conf",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("could not run kividb");
    assert!(!out.status.success(), "the node must refuse to start");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Refusing to start"), "{stderr}");
    // And the file it could not read is still there, untouched.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("nodes.conf")).unwrap(),
        "this is not a nodes.conf\n"
    );
}

/// `cluster-bus-port-protected-mode yes` is a refusal to run with an
/// unauthenticated bus — which, with no tls-cluster, means not at all.
#[test]
fn bus_protected_mode_refuses_to_start_an_unauthenticated_bus() {
    let dir = tempfile::tempdir().unwrap();
    let run = |protected: &str| {
        Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(dir.path())
            .args([
                "--port",
                &cluster_port().to_string(),
                "--bind",
                "127.0.0.1",
                "--io-model",
                "tokio",
                "--cluster-enabled",
                "yes",
                "--cluster-bus-port-protected-mode",
                protected,
                "--configfile",
                "kividb.conf",
                // Make the permissive run exit by itself: a TLS port on a
                // build without TLS is refused, after the bus check passes.
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("could not run kividb")
    };

    let out = run("yes").wait_with_output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("cluster-bus-port-protected-mode"),
        "{stderr}"
    );

    // The default starts, and says the bus is open.
    let mut child = run("no");
    std::thread::sleep(Duration::from_millis(1500));
    let _ = child.kill();
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not authenticated"), "{stderr}");
}

// ── TLS between nodes ─────────────────────────────────────────────────────────

/// A CA and one certificate it signs, for every node to present.
#[cfg(feature = "tls")]
fn node_pki() -> (tempfile::TempDir, [String; 3]) {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params
        .distinguished_name
        .push(DnType::CommonName, "kividb test ca");
    let ca_key = KeyPair::generate().unwrap();
    let ca = params.self_signed(&ca_key).unwrap();
    let key = KeyPair::generate().unwrap();
    let cert = CertificateParams::new(vec!["kividb-node".to_string()])
        .unwrap()
        .signed_by(&key, &ca, &ca_key)
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    std::fs::write(path("ca.crt"), ca.pem()).unwrap();
    std::fs::write(path("node.crt"), cert.pem()).unwrap();
    std::fs::write(path("node.key"), key.serialize_pem()).unwrap();
    let files = [path("ca.crt"), path("node.crt"), path("node.key")];
    (dir, files)
}

/// `tls-cluster yes`: the bus is TLS, every node announces its TLS port, and
/// what nodes open to each other's client ports — a replica's link, a slot
/// migration, index definitions — is TLS too. A node without it cannot
/// join.
#[cfg(feature = "tls")]
#[test]
fn a_cluster_runs_over_tls_between_its_nodes() {
    let (_pki, [ca, cert, key]) = node_pki();
    let tls_node = || {
        let tls_port = cluster_port().to_string();
        Node::start(&[
            "--tls-port",
            &tls_port,
            "--tls-cert-file",
            &cert,
            "--tls-key-file",
            &key,
            "--tls-ca-cert-file",
            &ca,
            "--tls-cluster",
            "yes",
        ])
    };
    let nodes: Vec<Node> = (0..3).map(|_| tls_node()).collect();
    let ranges = [(0u16, 5460u16), (5461, 10922), (10923, 16383)];
    for (node, (a, b)) in nodes.iter().zip(&ranges) {
        let r = node
            .conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", &a.to_string(), &b.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
    for node in &nodes[1..] {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &node.port.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    // Announced at its TLS port, with the bus where it was.
    let line = nodes[1].my_row();
    assert!(
        line[1].ends_with(&format!("@{}", nodes[1].port + 10_000))
            && !line[1].starts_with(&format!("127.0.0.1:{}@", nodes[1].port)),
        "{line:?}"
    );

    // A replica, replicating over TLS.
    let replica = tls_node();
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &replica.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    let master_id = nodes[0].id();
    wait_until(
        "the replica to learn of its master",
        Duration::from_secs(15),
        || {
            replica
                .conn()
                .cmd(&["CLUSTER", "NODES"])
                .text()
                .contains(&master_id)
        },
    );
    assert!(
        replica
            .conn()
            .cmd(&["CLUSTER", "REPLICATE", &master_id])
            .is_ok()
    );
    let key = key_in(0..=5460, "tls");
    assert!(nodes[0].conn().cmd(&["SET", &key, "over-tls"]).is_ok());
    wait_until(
        "the replica to sync over TLS",
        Duration::from_secs(20),
        || replica.repl_info("master_link_status").as_deref() == Some("up"),
    );

    // Index definitions, over TLS to the other masters.
    let r = nodes[0]
        .conn()
        .cmd(&["FT.CREATE", "t", "ON", "HASH", "SCHEMA", "f", "TEXT"]);
    assert!(r.is_ok(), "{r:?}");
    for node in &nodes {
        let list = node.conn().cmd(&["FT._LIST"]);
        assert!(list.array().iter().any(|i| i.text() == "t"), "{list:?}");
    }
    // And searches.
    let doc = key_in(5461..=10922, "doc");
    assert_eq!(nodes[1].conn().cmd(&["HSET", &doc, "f", "x"]).int(), 1);
    for node in &nodes {
        let r = node.conn().cmd(&["FT.SEARCH", "t", "x", "NOCONTENT"]);
        assert_eq!(r.array()[1].text(), doc, "{r:?}");
    }

    // A slot migration, over TLS between source and destination.
    let mut d = nodes[1].conn();
    let id = d.cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "99"]).text();
    wait_until("the migration over TLS", Duration::from_secs(30), || {
        let status = d.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &id]);
        status
            .array()
            .first()
            .is_some_and(|t| task_field(t, "state").text() == "completed")
    });

    // MIGRATE over TLS, one key per call, keeps one connection to the
    // destination (#726), and every key arrives.
    let tag = key_in(200..=5460, "mig");
    let slot = slot_of(&tag).to_string();
    let r = d.cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &nodes[0].id()]);
    assert!(r.is_ok(), "{r:?}");
    let row = nodes[1].my_row();
    let tls_port = row[1]
        .split('@')
        .next()
        .unwrap()
        .rsplit(':')
        .next()
        .unwrap();
    let received = |c: &mut Conn| {
        let info = c.cmd(&["INFO", "stats"]).text();
        info.lines()
            .find_map(|l| l.strip_prefix("total_connections_received:"))
            .unwrap()
            .trim()
            .parse::<i64>()
            .unwrap()
    };
    let before = received(&mut d);
    let mut s = nodes[0].conn();
    for i in 0..20 {
        let key = format!("{{{tag}}}:{i}");
        assert!(s.cmd(&["SET", &key, "v"]).is_ok());
        let r = s.cmd(&["MIGRATE", "127.0.0.1", tls_port, &key, "0", "5000"]);
        assert!(r.is_ok(), "MIGRATE over TLS: {r:?}");
    }
    let opened = received(&mut d) - before;
    assert!(opened <= 3, "{opened} connections for 20 MIGRATEs over TLS");
    assert_eq!(d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 20);

    // A node on a plain bus is not let in.
    let plain = Node::start(&[]);
    assert!(
        plain
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &nodes[0].port.to_string()])
            .is_ok()
    );
    std::thread::sleep(Duration::from_millis(3 * NODE_TIMEOUT_MS));
    assert_eq!(nodes[0].cluster_info("cluster_known_nodes"), "4");
    assert_eq!(plain.cluster_info("cluster_known_nodes"), "1");
}

// ── Search across the cluster ─────────────────────────────────────────────────

/// FT.SEARCH and FT.AGGREGATE sent to any master are answered from every
/// master: a sorted page is the cluster's first, the nearest vectors are the
/// cluster's nearest, a GROUPBY counts every document, a cursor reads them
/// all. With a master down the search fails rather than answer from part of
/// the data.
#[test]
fn searches_are_answered_from_every_master() {
    let (mut nodes, ranges) = form_cluster(3);
    let owner = |key: &str| {
        let slot = slot_of(key);
        ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap()
    };
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "items",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "item:",
        "SCHEMA",
        "name",
        "TEXT",
        "price",
        "NUMERIC",
        "SORTABLE",
        "color",
        "TAG",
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
    assert!(r.is_ok(), "{r:?}");
    let colors = ["red", "green", "blue"];
    let vector = |x: f32| -> Vec<u8> { [x, 0.0f32].iter().flat_map(|f| f.to_le_bytes()).collect() };
    let mut on = [0usize; 3];
    for i in 0..60u32 {
        let key = format!("item:{i}");
        let node = owner(&key);
        on[node] += 1;
        let name = if i % 4 == 0 { "gadget" } else { "widget" };
        let price = i.to_string();
        let blob = vector(i as f32);
        let r = nodes[node].conn().cmd_bytes(&[
            b"HSET",
            key.as_bytes(),
            b"name",
            name.as_bytes(),
            b"price",
            price.as_bytes(),
            b"color",
            colors[(i % 3) as usize].as_bytes(),
            b"vec",
            &blob,
        ]);
        assert!(matches!(r, Resp::Int(4)), "{r:?}");
    }
    assert!(on.iter().all(|n| *n > 5), "{on:?}");

    let keys_of = |reply: &Resp| -> Vec<String> {
        reply.array()[1..]
            .iter()
            .filter_map(|r| match r {
                Resp::Bulk(b) if b.starts_with(b"item:") => {
                    Some(String::from_utf8_lossy(b).into_owned())
                }
                _ => None,
            })
            .collect()
    };
    let items = |ids: &[u32]| -> Vec<String> { ids.iter().map(|i| format!("item:{i}")).collect() };
    for node in &nodes {
        let mut c = node.conn();
        let page = c.cmd(&[
            "FT.SEARCH",
            "items",
            "*",
            "SORTBY",
            "price",
            "ASC",
            "LIMIT",
            "0",
            "5",
            "NOCONTENT",
        ]);
        assert_eq!(page.array()[0].int(), 60, "{page:?}");
        assert_eq!(keys_of(&page), items(&[0, 1, 2, 3, 4]));
        let page = c.cmd(&[
            "FT.SEARCH",
            "items",
            "*",
            "SORTBY",
            "price",
            "ASC",
            "LIMIT",
            "5",
            "5",
            "NOCONTENT",
        ]);
        assert_eq!(keys_of(&page), items(&[5, 6, 7, 8, 9]));
        let page = c.cmd(&[
            "FT.SEARCH",
            "items",
            "*",
            "SORTBY",
            "price",
            "DESC",
            "LIMIT",
            "0",
            "3",
            "RETURN",
            "1",
            "price",
        ]);
        assert_eq!(keys_of(&page), items(&[59, 58, 57]));
        assert_eq!(page.array()[2].array()[1].text(), "59");
        let red = c.cmd(&[
            "FT.SEARCH",
            "items",
            "@color:{red}",
            "NOCONTENT",
            "LIMIT",
            "0",
            "100",
        ]);
        assert_eq!(red.array()[0].int(), 20);
        assert_eq!(keys_of(&red).len(), 20);
        let gadgets = c.cmd(&[
            "FT.SEARCH",
            "items",
            "@name:gadget",
            "NOCONTENT",
            "LIMIT",
            "0",
            "100",
        ]);
        assert_eq!(gadgets.array()[0].int(), 15);
    }

    // The cluster's nearest four to 10.2: 10, 11, 9, 12.
    let blob = vector(10.2);
    let knn = nodes[1].conn().cmd_bytes(&[
        b"FT.SEARCH",
        b"items",
        b"*=>[KNN 4 @vec $v]",
        b"PARAMS",
        b"2",
        b"v",
        &blob,
        b"NOCONTENT",
        b"DIALECT",
        b"2",
    ]);
    assert_eq!(keys_of(&knn), items(&[10, 11, 9, 12]), "{knn:?}");

    // Counted and summed over every master.
    let groups = nodes[2].conn().cmd(&[
        "FT.AGGREGATE",
        "items",
        "*",
        "GROUPBY",
        "1",
        "@color",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "n",
        "REDUCE",
        "SUM",
        "1",
        "@price",
        "AS",
        "total",
        "SORTBY",
        "2",
        "@color",
        "ASC",
    ]);
    let rows: Vec<Vec<String>> = groups.array()[1..]
        .iter()
        .map(|row| row.array().iter().map(Resp::text).collect())
        .collect();
    let sum = |c: u32| (0..60u32).filter(|i| i % 3 == c).sum::<u32>().to_string();
    let expect = |color: &str, c: u32| {
        let row = rows
            .iter()
            .find(|r| r.contains(&color.to_string()))
            .unwrap();
        let get = |name: &str| row[row.iter().position(|v| v == name).unwrap() + 1].clone();
        assert_eq!(get("n"), "20", "{rows:?}");
        assert_eq!(get("total"), sum(c), "{rows:?}");
    };
    expect("red", 0);
    expect("green", 1);
    expect("blue", 2);

    // A cursor over all of them, kept on the node asked.
    let mut c = nodes[0].conn();
    let first = c.cmd(&[
        "FT.AGGREGATE",
        "items",
        "*",
        "LOAD",
        "1",
        "@price",
        "WITHCURSOR",
        "COUNT",
        "25",
    ]);
    let mut seen = first.array()[0].array().len() - 1;
    let mut cursor = first.array()[1].int();
    while cursor != 0 {
        let more = c.cmd(&["FT.CURSOR", "READ", "items", &cursor.to_string()]);
        seen += more.array()[0].array().len() - 1;
        cursor = more.array()[1].int();
    }
    assert_eq!(seen, 60);

    let tags = nodes[0].conn().cmd(&["FT.TAGVALS", "items", "color"]);
    let tags: Vec<String> = tags.array().iter().map(Resp::text).collect();
    assert_eq!(tags, ["blue", "green", "red"]);

    // FT.INFO counts the documents of every master.
    let info = nodes[1].conn().cmd(&["FT.INFO", "items"]);
    let at = info
        .array()
        .iter()
        .position(|i| matches!(i, Resp::Bulk(b) if b == b"num_docs"))
        .unwrap();
    assert_eq!(info.array()[at + 1].int(), 60);

    // A master down: no answer from part of the data.
    nodes[2].kill();
    let down = nodes[0]
        .conn()
        .cmd(&["FT.SEARCH", "items", "*", "LIMIT", "0", "1"]);
    assert!(
        down.err()
            .is_some_and(|e| e.contains("could not be answered")),
        "{down:?}"
    );
}

/// `LIMIT` and `MAX` beside `SORTBY` page the rows of every master, whichever
/// is asked, and a `FILTER` after the sort takes the rows it drops off the
/// cluster's total.
#[test]
fn aggregate_pages_beside_a_sort_are_the_clusters() {
    let (nodes, ranges) = form_cluster(3);
    let create = "FT.CREATE nums ON HASH PREFIX 1 num: SCHEMA n NUMERIC SORTABLE";
    let r = nodes[0].conn().cmd(&create.split(' ').collect::<Vec<_>>());
    assert!(r.is_ok(), "{r:?}");
    let mut on = [0usize; 3];
    for i in 1..=30 {
        let (key, n) = (format!("num:{i}"), i.to_string());
        let slot = slot_of(&key);
        let node = ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap();
        on[node] += 1;
        let r = nodes[node].conn().cmd(&["HSET", &key, "n", &n]);
        assert!(matches!(r, Resp::Int(1)), "{r:?}");
    }
    assert!(on.iter().all(|n| *n > 0), "{on:?}");
    // Each node counts the searches it was sent, and its parts of the others'
    // by another name.
    let r = nodes[1]
        .conn()
        .cmd(&["FT.AGGREGATE", "nums", "*", "LIMIT", "0", "1"]);
    assert_eq!(r.array().len(), 2, "{r:?}");
    for (at, node) in nodes.iter().enumerate() {
        let coordinated = u64::from(at == 1);
        assert_eq!(calls_of(node, "ft.aggregate"), coordinated, "node {at}");
        assert_eq!(
            calls_of(node, "_ft.aggregate"),
            1 - coordinated,
            "node {at}"
        );
    }
    for (steps, total, rows) in [
        ("LIMIT 0 3 SORTBY 2 @n DESC", 30, &[30, 29, 28][..]),
        ("LIMIT 28 5 SORTBY 2 @n ASC", 30, &[29, 30]),
        ("LIMIT 0 3 SORTBY 2 @n DESC LIMIT 1 2", 30, &[29, 28]),
        ("SORTBY 2 @n ASC MAX 2 LIMIT 0 4", 30, &[1, 2, 3, 4]),
        ("SORTBY 2 @n ASC MAX 3", 30, &[1, 2, 3]),
        ("SORTBY 2 @n ASC MAX 0 LIMIT 0 1", 30, &[1]),
        ("SORTBY 2 @n ASC MAX 5 FILTER @n>3", 27, &[4, 5]),
        ("LIMIT 0 4 SORTBY 2 @n DESC FILTER @n>28", 28, &[30, 29]),
        ("FILTER @n>10 LIMIT 0 2 SORTBY 2 @n ASC", 20, &[11, 12]),
        ("GROUPBY 1 @n LIMIT 0 2 SORTBY 2 @n DESC", 30, &[30, 29]),
    ] {
        let mut args = vec!["FT.AGGREGATE", "nums", "*"];
        args.extend(steps.split(' '));
        for node in &nodes {
            let reply = node.conn().cmd(&args);
            let got: Vec<i64> = reply.array()[1..]
                .iter()
                .map(|row| row.array()[1].text().parse().unwrap())
                .collect();
            assert_eq!(got, rows, "{steps} on port {}", node.port);
            assert_eq!(reply.array()[0].int(), total, "{steps} on {}", node.port);
        }
    }
}

/// From dialect 3 on, the steps of an aggregation over the JSON documents of
/// every master compute with the values, and its rows show the arrays.
#[test]
fn json_values_are_computed_with_and_shown_as_arrays_across_masters() {
    let (nodes, ranges) = form_cluster(3);
    let create = "FT.CREATE js ON JSON PREFIX 1 js: SCHEMA $.p AS p NUMERIC $.t AS t TAG";
    let r = nodes[0].conn().cmd(&create.split(' ').collect::<Vec<_>>());
    assert!(r.is_ok(), "{r:?}");
    for i in 1..=30 {
        let key = format!("js:{i}");
        let slot = slot_of(&key);
        let node = ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap();
        let doc = format!(r#"{{"p":{i},"t":"{}"}}"#, if i > 20 { "b" } else { "a" });
        let r = nodes[node].conn().cmd(&["JSON.SET", &key, "$", &doc]);
        assert!(r.is_ok(), "{r:?}");
    }
    for (steps, rows) in [
        (
            "LOAD 1 @p APPLY @p*2 AS d SORTBY 2 @p DESC LIMIT 0 2",
            &[["p", "[30]", "d", "60"], ["p", "[29]", "d", "58"]][..],
        ),
        (
            "LOAD 1 @p FILTER @p>28 SORTBY 2 @p ASC APPLY @p AS q",
            &[["p", "[29]", "q", "[29]"], ["p", "[30]", "q", "[30]"]],
        ),
        (
            "LOAD 2 @p @t GROUPBY 1 @t REDUCE SUM 1 @p AS s SORTBY 2 @t ASC",
            &[
                [r"t", r#"["a"]"#, "s", "210"],
                ["t", r#"["b"]"#, "s", "255"],
            ],
        ),
    ] {
        let mut args = vec!["FT.AGGREGATE", "js", "*"];
        args.extend(steps.split(' '));
        args.extend(["DIALECT", "3"]);
        for node in &nodes {
            let reply = node.conn().cmd(&args);
            let got: Vec<Vec<String>> = reply.array()[1..]
                .iter()
                .map(|row| row.array().iter().map(Resp::text).collect())
                .collect();
            assert_eq!(got, rows, "{steps} on port {}", node.port);
        }
    }
}

/// An index of 60 documents over the masters of `nodes`, `d:0` to `d:59`,
/// those of `apart` with a tag value of their own; how many of them are in
/// `apart`.
fn documents_across(nodes: &[Node], apart: std::ops::RangeInclusive<u16>) -> i64 {
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "docs",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "d:",
        "SCHEMA",
        "n",
        "NUMERIC",
        "SORTABLE",
        "in",
        "TAG",
        "v",
        "VECTOR",
        "FLAT",
        "6",
        "TYPE",
        "FLOAT32",
        "DIM",
        "1",
        "DISTANCE_METRIC",
        "L2",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let mut in_apart = 0;
    for i in 0..60 {
        let key = format!("d:{i}");
        let slot = slot_of(&key);
        let word = if apart.contains(&slot) {
            in_apart += 1;
            "apart"
        } else {
            "rest"
        };
        let owner = owner_in_view_of(&nodes[0], slot).unwrap();
        let node = nodes.iter().find(|n| n.id() == owner).unwrap();
        let r = node.conn().cmd_bytes(&[
            b"HSET",
            key.as_bytes(),
            b"n",
            i.to_string().as_bytes(),
            b"in",
            word.as_bytes(),
            b"v",
            &(i as f32).to_le_bytes(),
        ]);
        assert_eq!(r.int(), 3, "{r:?}");
    }
    assert!((1..60).contains(&in_apart), "{in_apart}");
    in_apart
}

/// Every way a search is answered across a cluster, each with what it finds
/// in the documents of [`documents_across`]: the query, and a check of its
/// reply, which says what it finds amiss.
type Asked = (
    &'static str,
    Vec<Vec<u8>>,
    Box<dyn Fn(&mut Conn, &Resp) -> Result<(), String> + Send>,
);

fn searches_across(in_apart: i64) -> Vec<Asked> {
    fn is(what: Vec<String>, want: Vec<String>) -> Result<(), String> {
        if what == want {
            Ok(())
        } else {
            Err(format!("{what:?}, not {want:?}"))
        }
    }
    fn texts(items: &[Resp]) -> Vec<String> {
        items.iter().map(Resp::text).collect()
    }
    fn keys(range: std::ops::Range<usize>) -> Vec<String> {
        range.map(|i| format!("d:{i}")).collect()
    }
    /// The one value of each row of an aggregation's reply.
    fn values(rows: &[Resp]) -> Vec<String> {
        rows.iter().map(|row| row.array()[1].text()).collect()
    }
    fn page(total: i64, range: std::ops::Range<usize>, r: &Resp) -> Result<(), String> {
        let items = r.array();
        is(vec![items[0].int().to_string()], vec![total.to_string()])?;
        is(texts(&items[1..]), keys(range))
    }
    let words =
        |line: &str| -> Vec<Vec<u8>> { line.split(' ').map(|w| w.as_bytes().to_vec()).collect() };
    let mut knn = words("FT.SEARCH docs");
    knn.push(b"*=>[KNN 25 @v $q]".to_vec());
    knn.extend(words("PARAMS 2 q"));
    knn.push(0f32.to_le_bytes().to_vec());
    knn.extend(words("NOCONTENT LIMIT 0 60 DIALECT 2"));
    vec![
        (
            "a whole page",
            words("FT.SEARCH docs * SORTBY n ASC NOCONTENT LIMIT 0 100"),
            Box::new(|_, r| page(60, 0..60, r)),
        ),
        (
            "a page further on",
            words("FT.SEARCH docs * SORTBY n ASC NOCONTENT LIMIT 20 15"),
            Box::new(|_, r| page(60, 20..35, r)),
        ),
        (
            "a count",
            words("FT.SEARCH docs @in:{apart} LIMIT 0 0"),
            Box::new(move |_, r| is(texts(r.array()), vec![in_apart.to_string()])),
        ),
        (
            "an escaped star",
            words(r"FT.SEARCH docs @in:{apar\*} LIMIT 0 0"),
            Box::new(|_, r| is(texts(r.array()), vec!["0".into()])),
        ),
        (
            "an escaped quote in a filter",
            words(r#"FT.AGGREGATE docs * LOAD 1 @in FILTER @in=="no\"||\"1""#),
            Box::new(|_, r| is(vec![r.array().len().to_string()], vec!["1".into()])),
        ),
        (
            "quotes of either kind in a filter",
            words(
                r#"FT.AGGREGATE docs * LOAD 1 @in FILTER @in=='apart'||@in=="rest" GROUPBY 0 REDUCE COUNT 0 AS n"#,
            ),
            Box::new(|_, r| is(values(&r.array()[1..]), vec!["60".into()])),
        ),
        ("KNN", knn, Box::new(|_, r| page(25, 0..25, r))),
        (
            "an aggregation",
            words("FT.AGGREGATE docs * GROUPBY 0 REDUCE SUM 1 @n AS s"),
            Box::new(|_, r| is(values(&r.array()[1..]), vec!["1770".into()])),
        ),
        (
            "a cursor",
            words("FT.AGGREGATE docs * LOAD 1 @n SORTBY 2 @n ASC MAX 100 WITHCURSOR COUNT 7"),
            Box::new(|c, r| {
                let mut found = Vec::new();
                let mut reply = r.clone();
                loop {
                    found.extend(values(&reply.array()[0].array()[1..]));
                    let cursor = reply.array()[1].int().to_string();
                    if cursor == "0" {
                        break;
                    }
                    reply = c.cmd(&["FT.CURSOR", "READ", "docs", &cursor]);
                    if let Some(e) = reply.err() {
                        return Err(e.to_string());
                    }
                }
                is(found, (0..60).map(|i| i.to_string()).collect())
            }),
        ),
        (
            "FT.TAGVALS",
            words("FT.TAGVALS docs in"),
            Box::new(|_, r| is(texts(r.array()), vec!["apart".into(), "rest".into()])),
        ),
        (
            "FT.INFO",
            words("FT.INFO docs"),
            Box::new(|_, r| {
                let items = r.array();
                let at = items
                    .iter()
                    .position(|i| matches!(i, Resp::Bulk(b) if b == b"num_docs"))
                    .unwrap();
                is(vec![items[at + 1].int().to_string()], vec!["60".into()])
            }),
        ),
    ]
}

/// Each of [`searches_across`] sent to `node` at once, on a connection of
/// its own; joined, what each found amiss, if anything.
fn ask_everything(node: &Node, in_apart: i64) -> Vec<std::thread::JoinHandle<Result<(), String>>> {
    searches_across(in_apart)
        .into_iter()
        .map(|(what, cmd, check)| {
            let port = node.port;
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                c.stream
                    .set_read_timeout(Some(Duration::from_secs(60)))
                    .unwrap();
                let parts: Vec<&[u8]> = cmd.iter().map(Vec::as_slice).collect();
                let reply = c.cmd_bytes(&parts);
                match reply.err() {
                    Some(e) => Err(e.to_string()),
                    None => check(&mut c, &reply),
                }
                .map_err(|e| format!("{what}, asked of {port}: {e}"))
            })
        })
        .collect()
}

fn amiss(asked: Vec<std::thread::JoinHandle<Result<(), String>>>) -> Vec<String> {
    asked
        .into_iter()
        .filter_map(|t| t.join().unwrap().err())
        .collect()
}

/// Import slots 0-2999 into `d` from their owner, and wait until `d` says it
/// has them.
fn import_low_slots(d: &Node) {
    let mut c = d.conn();
    let id = c
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "2999"])
        .text();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let status = c.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &id]);
        if task_field(&status.array()[0], "state").text() == "completed" {
            return;
        }
        assert!(Instant::now() < deadline, "{status:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// How often `command` has been called on `node`.
fn calls_of(node: &Node, command: &str) -> u64 {
    let stats = node.conn().cmd(&["INFO", "commandstats"]).text();
    stats
        .lines()
        .find_map(|l| l.strip_prefix(&format!("cmdstat_{command}:calls=")))
        .and_then(|l| l.split(',').next()?.parse().ok())
        .unwrap_or(0)
}

/// While slots change hands both nodes can take themselves for the owner:
/// the new one from when it takes them, the old one until it hears. A search
/// then, coordinated by either of them or by another, counts each document
/// once, in its totals, pages, aggregations and cursors. The new owner's
/// answer and its claim are held back here
/// (`KIVIDB_TEST_TAKEOVER_LOST_MS`), and the searches sent as soon as it has
/// the slots.
#[test]
fn a_search_while_two_nodes_answer_for_a_slot_counts_each_document_once() {
    searches_while_two_nodes_answer("tokio");
}

/// The same on the io_uring I/O model.
#[cfg(target_os = "linux")]
#[test]
fn a_search_while_two_nodes_answer_for_a_slot_counts_each_document_once_on_io_uring() {
    searches_while_two_nodes_answer("uring");
}

fn searches_while_two_nodes_answer(io: &str) {
    // Coordinated by the old owner, the new one, and the third. On a machine so
    // busy that the old owner had heard by the time it was looked at, again.
    let mut coordinator = 0;
    let mut heard_too_soon = 0;
    while coordinator < 3 {
        let (nodes, _) = form_cluster_of(vec![
            Node::start(&["--io-model", io]),
            Node::start_with_env(
                &["--io-model", io],
                &[("KIVIDB_TEST_TAKEOVER_LOST_MS", "1500")],
            ),
            Node::start(&["--io-model", io]),
        ]);
        let in_apart = documents_across(&nodes, 0..=2999);
        import_low_slots(&nodes[1]);
        let asked = ask_everything(&nodes[coordinator], in_apart);
        // They wait for as long as both nodes say the slots are theirs.
        std::thread::sleep(Duration::from_millis(200));
        let answered = asked.iter().filter(|t| t.is_finished()).count();
        let both = nodes[..2]
            .iter()
            .all(|owner| owner_in_view_of(owner, 0) == Some(owner.id()));
        if both {
            assert_eq!(answered, 0, "node {coordinator}: answered meanwhile");
        } else {
            heard_too_soon += 1;
            assert!(heard_too_soon < 10, "never seen with two owners");
        }
        assert_eq!(
            amiss(asked),
            Vec::<String>::new(),
            "node {coordinator}, meanwhile"
        );
        assert_eq!(
            amiss(ask_everything(&nodes[coordinator], in_apart)),
            Vec::<String>::new(),
            "node {coordinator}, afterwards"
        );
        coordinator += usize::from(both);
    }
}

/// The same asked of a replica of the old owner, and of one of the new: each
/// answers for its master's slots as its own view of them has it.
#[test]
fn a_replica_coordinates_a_search_while_slots_change_hands() {
    for of in 0..2 {
        let (nodes, _) = form_cluster_of(vec![
            Node::start(&[]),
            Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_LOST_MS", "700")]),
            Node::start(&[]),
        ]);
        let replica = add_replica(&nodes, &nodes[of]);
        {
            let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
            wait_cluster_ok(&all, 4);
        }
        let in_apart = documents_across(&nodes, 0..=2999);
        assert_eq!(nodes[of].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
        import_low_slots(&nodes[1]);
        for when in ["meanwhile", "afterwards"] {
            assert_eq!(
                amiss(ask_everything(&replica, in_apart)),
                Vec::<String>::new(),
                "of node {of}, {when}"
            );
        }
    }
}

/// The holds (`failpoint.<name>.<n>`) there are in the directory of `node`.
fn holds_of(node: &Node, name: &str) -> Vec<PathBuf> {
    let prefix = format!("failpoint.{name}.");
    std::fs::read_dir(&node.dir)
        .unwrap()
        .filter_map(|f| f.ok().map(|f| f.path()))
        .filter(|f| f.to_string_lossy().contains(&prefix))
        .collect()
}

/// The parts of a search are read one after another: the other masters' first,
/// then that of the node it was sent to. Slots that change hands in between
/// are answered for by neither node, if that is their old owner, or by both, if
/// it is the new. The search finds their documents all the same, once. Held
/// here between the two (the failpoint `search-part-begins`) while the slots
/// change hands.
#[test]
fn a_search_during_which_a_slot_changes_hands_finds_its_documents() {
    const HELD: &str = "search-part-begins";
    for coordinator in 0..2 {
        // A search held on a thread of its runtime holds none of the others.
        let start = |held: bool| {
            let hold = [("KIVIDB_TEST_FAILPOINTS", HELD)];
            Node::start_with_env(&["--threads", "12"], if held { &hold } else { &[] })
        };
        let (nodes, _) = form_cluster_of(vec![
            start(coordinator == 0),
            start(coordinator == 1),
            start(false),
        ]);
        let in_apart = documents_across(&nodes, 0..=2999);
        let asks = &nodes[coordinator];
        let asked = ask_everything(asks, in_apart);
        let all = asked.len();
        wait_until(
            "every search to have the other parts",
            Duration::from_secs(30),
            || holds_of(asks, HELD).len() == all,
        );
        let new = nodes[1].id();
        let r = nodes[1]
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "2999"]);
        assert!(r.err().is_none(), "{r:?}");
        for node in &nodes[..2] {
            wait_until("the slots to move", Duration::from_secs(30), || {
                owner_in_view_of(node, 0).as_deref() == Some(new.as_str())
            });
        }
        // Let go on, each time one reaches it.
        wait_until("the searches to end", Duration::from_secs(60), || {
            for hold in holds_of(asks, HELD) {
                let _ = std::fs::remove_file(hold);
            }
            asked.iter().all(|t| t.is_finished())
        });
        assert_eq!(
            amiss(asked),
            Vec::<String>::new(),
            "asked of node {coordinator}"
        );
    }
}

/// A master hands its slots to its replica while it reads its own part of a
/// search it coordinates: between the claim of them and its following the new
/// owner, it serves none. It is held (`slots-claimed`) between the two while
/// that part is read, and the search finds every document all the same, or
/// says that it cannot.
#[test]
fn a_search_during_a_handover_to_a_replica_finds_every_document() {
    const BEGINS: &str = "search-part-begins";
    const READ: &str = "search-part-read";
    const CLAIMED: &str = "slots-claimed";
    let points = [BEGINS, READ, CLAIMED].join(",");
    let mut first = vec![Node::start_with_env(
        &["--threads", "8"],
        &[("KIVIDB_TEST_FAILPOINTS", &points)],
    )];
    first.extend((0..2).map(|_| Node::start(&[])));
    let (mut nodes, _) = form_cluster_of(first);
    let replica = add_replica(&nodes, &nodes[0]);
    nodes.push(replica);
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 4);
    documents_across(&nodes, 0..=2999);
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);

    let mut c = nodes[0].conn();
    send_search(&mut c);
    let begins = wait_hold(&nodes[0], BEGINS, 1);
    let r = nodes[3].conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    let claimed = wait_hold(&nodes[0], CLAIMED, 1);
    std::fs::remove_file(begins).unwrap();
    let read = wait_hold(&nodes[0], READ, 1);
    std::fs::remove_file(claimed).unwrap();
    wait_until("it to follow", Duration::from_secs(20), || {
        !nodes[0].is_master()
    });
    std::fs::remove_file(read).unwrap();
    // Run again, and not held then.
    let done = std::sync::atomic::AtomicBool::new(false);
    let reply = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                for name in [BEGINS, READ, CLAIMED] {
                    for hold in holds_of(&nodes[0], name) {
                        let _ = std::fs::remove_file(hold);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let reply = c.read();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        reply.unwrap()
    });
    match reply {
        Resp::Array(found) => assert_eq!(found[0].int(), 60),
        Resp::Error(why) => assert!(why.starts_with("CLUSTERDOWN"), "{why}"),
        other => panic!("{other:?}"),
    }
}

/// A search sent on `c`, its reply not read yet.
fn send_search(c: &mut Conn) {
    c.stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    c.stream
        .write_all(
            b"*6\r\n$9\r\nFT.SEARCH\r\n$4\r\ndocs\r\n$1\r\n*\r\n$5\r\nLIMIT\r\n$1\r\n0\r\n$1\r\n0\r\n",
        )
        .unwrap();
}

/// A search is run again for a slot that moved while its parts were read, and
/// twice at most, however many move; and after one that took all of that, the
/// next is not run again at once. A slot about to be imported has not moved.
#[test]
fn a_search_is_run_again_twice_at_most_and_only_for_slots_that_moved() {
    const HELD: &str = "search-part-begins";
    let (nodes, _) = form_cluster_of(vec![
        Node::start(&[]),
        Node::start_with_env(&["--threads", "8"], &[("KIVIDB_TEST_FAILPOINTS", HELD)]),
        Node::start(&[]),
    ]);
    documents_across(&nodes, 0..=2999);
    // Slots of node 0 without a document.
    let used: Vec<u16> = (0..60).map(|i| slot_of(&format!("d:{i}"))).collect();
    let mut free = (0..5000u16)
        .filter(|s| !used.contains(s))
        .map(|s| s.to_string());
    let ids = [nodes[0].id(), nodes[1].id()];
    let mut c = nodes[1].conn();
    let mut hold = 0;
    let mut held = |then: &dyn Fn()| {
        hold += 1;
        let file = wait_hold(&nodes[1], HELD, hold);
        then();
        std::fs::remove_file(file).unwrap();
        hold
    };
    let answered = |c: &mut Conn, holds: u32| {
        assert_eq!(c.read().unwrap().array()[0].int(), 60);
        let next = nodes[1].dir.join(format!("failpoint.{HELD}.{}", holds + 1));
        assert!(!next.exists(), "run again after {holds} holds");
    };

    // About to be imported.
    let slot = free.next().unwrap();
    send_search(&mut c);
    let holds = held(&|| {
        let r = nodes[1]
            .conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &ids[0]]);
        assert!(r.is_ok(), "{r:?}");
    });
    answered(&mut c, holds);

    // Moved here, each time the others' parts have been read.
    let move_one = |slot: &str| {
        for node in [&nodes[1], &nodes[0]] {
            let r = node
                .conn()
                .cmd(&["CLUSTER", "SETSLOT", slot, "NODE", &ids[1]]);
            assert!(r.is_ok(), "{r:?}");
        }
    };
    send_search(&mut c);
    let mut holds = 0;
    for _ in 0..3 {
        let slot = free.next().unwrap();
        holds = held(&|| {
            move_one(&slot);
            std::thread::sleep(Duration::from_millis(300));
        });
    }
    answered(&mut c, holds);

    let slot = free.next().unwrap();
    send_search(&mut c);
    let holds = held(&|| move_one(&slot));
    answered(&mut c, holds);
}

/// A replica that coordinates, whose master gives a slot away and has it
/// back while the replica's own part is read, runs the search again: the
/// slot's keys were gone for a moment.
#[test]
fn a_replica_runs_a_search_again_whose_slot_left_and_came_back() {
    const HELD: &str = "search-part-begins";
    let (nodes, ranges) = form_cluster_of(vec![Node::start(&[]), Node::start(&[])]);
    let replica = add_replica_with(
        &nodes,
        &nodes[1],
        &["--threads", "8"],
        &[("KIVIDB_TEST_FAILPOINTS", HELD)],
    );
    {
        let all: Vec<&Node> = nodes.iter().chain(std::iter::once(&replica)).collect();
        wait_cluster_ok(&all, 3);
    }
    documents_across(&nodes, 0..=2999);
    assert_eq!(nodes[1].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    let used: Vec<u16> = (0..60).map(|i| slot_of(&format!("d:{i}"))).collect();
    let slot = (ranges[1].0..=ranges[1].1)
        .find(|s| !used.contains(s))
        .unwrap();

    let mut c = replica.conn();
    send_search(&mut c);
    let first = wait_hold(&replica, HELD, 1);
    for owner in [nodes[0].id(), nodes[1].id()] {
        for node in &nodes {
            let r = node
                .conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot.to_string(), "NODE", &owner]);
            assert!(r.is_ok(), "{r:?}");
        }
        wait_until("the replica to hear", Duration::from_secs(20), || {
            owner_in_view_of(&replica, slot).as_deref() == Some(owner.as_str())
        });
    }
    std::fs::remove_file(first).unwrap();
    std::fs::remove_file(wait_hold(&replica, HELD, 2)).unwrap();
    assert_eq!(c.read().unwrap().array()[0].int(), 60);
}

/// 20 searches asked of `node`, each of which finds `want` documents, and
/// reaches each of `others` once: none is run again. How long they took.
fn asked_once_each(node: &Node, others: &[&Node], want: i64) -> Duration {
    let before: Vec<u64> = others.iter().map(|n| calls_of(n, "_ft.search")).collect();
    let mut c = node.conn();
    let from = Instant::now();
    for _ in 0..20 {
        let r = c.cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
        assert_eq!(r.array()[0].int(), want, "{r:?}");
    }
    let took = from.elapsed();
    for (other, before) in others.iter().zip(before) {
        assert_eq!(calls_of(other, "_ft.search") - before, 20);
    }
    took
}

/// A slot map the masters do not agree on, with no slot on the move, holds no
/// search up: each is run once, and takes no longer than with a map they do
/// agree on. An owner that gave slots up while the others still name it.
#[test]
fn slots_their_owner_gave_up_hold_no_search_up() {
    let (nodes, _) = form_cluster(3);
    let in_apart = documents_across(&nodes, 0..=2999);
    let others = [&nodes[0], &nodes[2]];
    let clean = asked_once_each(&nodes[1], &others, 60);

    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "DELSLOTSRANGE", "0", "2999"]);
    assert!(r.is_ok(), "{r:?}");
    let took = asked_once_each(&nodes[1], &others, 60 - in_apart);
    assert!(took < clean + Duration::from_secs(1), "{took:?}, {clean:?}");
    // Nor are the tags of a slot's documents there by a node that does not
    // serve it.
    let tags = nodes[1].conn().cmd(&["FT.TAGVALS", "docs", "in"]);
    let tags: Vec<String> = tags.array().iter().map(Resp::text).collect();
    assert_eq!(tags, ["rest"]);

    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "DELSLOTSRANGE", "3000", "5460"]);
    assert!(r.is_ok(), "{r:?}");
    let left = (0..60)
        .filter(|i| slot_of(&format!("d:{i}")) > 5460)
        .count() as i64;
    let took = asked_once_each(&nodes[1], &others, left);
    assert!(took < clean + Duration::from_secs(1), "{took:?}, {clean:?}");
}

/// The same with a master started afresh on another's address, both ids
/// known until the old one is forgotten: it is asked once, and holds no
/// search up.
#[test]
fn a_master_started_afresh_on_an_address_holds_no_search_up() {
    let (mut nodes, ranges) = form_cluster(3);
    documents_across(&nodes, 0..=2999);
    let old = nodes[2].id();
    nodes[2].kill();
    for file in std::fs::read_dir(&nodes[2].dir).unwrap() {
        let path = file.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(path);
        }
    }
    nodes[2].spawn();
    assert_ne!(nodes[2].id(), old);
    let (start, end) = ranges[2];
    let r = nodes[2].conn().cmd(&[
        "CLUSTER",
        "ADDSLOTSRANGE",
        &start.to_string(),
        &end.to_string(),
    ]);
    assert!(r.is_ok(), "{r:?}");
    let r = nodes[2]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &nodes[0].port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    let new = nodes[2].id();
    let knows = |node: &Node, id: &str| {
        let rows = node.conn().cmd(&["CLUSTER", "NODES"]).text();
        rows.lines()
            .any(|l| l.starts_with(id) && l.contains("master") && !l.contains("handshake"))
    };
    for node in &nodes[..2] {
        wait_until("both ids to be known", Duration::from_secs(20), || {
            knows(node, &new) && knows(node, &old)
        });
    }
    let left = (0..60)
        .filter(|i| slot_of(&format!("d:{i}")) < start)
        .count() as i64;
    // The first gives it the index.
    let r = nodes[0]
        .conn()
        .cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
    assert_eq!(r.array()[0].int(), left, "{r:?}");
    let took = asked_once_each(&nodes[0], &[&nodes[1], &nodes[2]], left);
    assert!(took < Duration::from_secs(2), "{took:?}");
    assert!(knows(&nodes[0], &old), "{old} is forgotten already");
}

/// A search that waits for slots on the move is not a blocked client:
/// `CLIENT UNBLOCK` does not find it, a change of its node's role does not
/// end it, and once its client has gone it is not run again.
#[test]
fn a_search_that_waits_for_slots_is_not_a_blocked_client() {
    for io in io_models() {
        let (mut nodes, _) = form_cluster_of(vec![
            Node::start(&["--io-model", io]),
            Node::start_with_env(
                &["--io-model", io],
                &[("KIVIDB_TEST_TAKEOVER_LOST_MS", "2000")],
            ),
            Node::start(&["--io-model", io]),
        ]);
        // A master without slots, which can become a replica.
        let empty = Node::start(&["--io-model", io]);
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &empty.port.to_string()]);
        assert!(r.is_ok(), "{r:?}");
        nodes.push(empty);
        wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 4);
        documents_across(&nodes[..3], 0..=2999);
        import_low_slots(&nodes[1]);

        let (mut stays, mut goes) = (nodes[3].conn(), nodes[3].conn());
        let id = stays.cmd(&["CLIENT", "ID"]).int().to_string();
        send_search(&mut stays);
        send_search(&mut goes);
        std::thread::sleep(Duration::from_millis(200));
        let mut c = nodes[3].conn();
        assert_eq!(c.cmd(&["CLIENT", "UNBLOCK", &id]).int(), 0, "{io}");
        let blocked = c.cmd(&["INFO", "clients"]).text();
        assert!(blocked.contains("blocked_clients:0\r\n"), "{io}: {blocked}");
        let asked = calls_of(&nodes[2], "_ft.search");
        drop(goes);
        let r = c.cmd(&["CLUSTER", "REPLICATE", &nodes[2].id()]);
        assert!(r.is_ok(), "{io}: {r:?}");
        // They were waiting all along.
        assert_eq!(owner_in_view_of(&nodes[0], 0), Some(nodes[0].id()));

        // Answered; or, as the new replica loads its master's dataset at that
        // moment, told so, on a connection that stays.
        let reply = stays.read().unwrap();
        match reply.err() {
            Some(e) => assert!(
                ["LOADING", "CLUSTERDOWN", "No such index", "docs"]
                    .iter()
                    .any(|w| e.contains(w)),
                "{io}: {e}"
            ),
            None => assert_eq!(reply.array()[0].int(), 60, "{io}"),
        }
        assert!(calls_of(&nodes[2], "_ft.search") <= asked + 1, "{io}");
        wait_until("the replica to answer", Duration::from_secs(30), || {
            let r = stays.cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
            r.err().is_none() && r.array()[0].int() == 60
        });
    }
}

/// A master whose ACL refuses the question what it serves to the user the
/// nodes log in as is searched all the same, and asked once a connection.
#[test]
fn a_master_that_may_not_say_what_it_serves_is_searched() {
    let (nodes, _) = form_cluster(3);
    documents_across(&nodes, 0..=2999);
    for node in &nodes {
        let mut c = node.conn();
        for cmd in [
            &[
                "ACL", "SETUSER", "limited", "on", ">pw", "~*", "&*", "+@all", "-cluster",
            ][..],
            &["CONFIG", "SET", "masteruser", "limited"],
            &["CONFIG", "SET", "masterauth", "pw"],
        ] {
            let r = c.cmd(cmd);
            assert!(r.is_ok(), "{r:?}");
        }
    }
    asked_once_each(&nodes[0], &[&nodes[1], &nodes[2]], 60);
    for node in &nodes[1..] {
        let errors = node.conn().cmd(&["INFO", "errorstats"]).text();
        let refused: u32 = errors
            .lines()
            .find_map(|l| l.strip_prefix("errorstat_NOPERM:count="))
            .map_or(0, |n| n.trim().parse().unwrap());
        // Ahead of the first search, and behind it.
        assert_eq!(refused, 2, "{errors}");
    }
}

/// Searches through a failover, asked of every node there is: one that is
/// answered finds every document once. A manual one, and one of a master
/// that died.
#[test]
fn searches_through_a_failover_count_each_document_once() {
    let (mut nodes, _) = form_cluster(3);
    let replica = add_replica(&nodes, &nodes[0]);
    nodes.push(replica);
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 4);
    documents_across(&nodes, 0..=2999);
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ports: Vec<u16> = nodes.iter().map(|n| n.port).collect();
    // One at a time, of each node in turn.
    let searcher = {
        let stop = std::sync::Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut conns: Vec<Option<Conn>> = ports.iter().map(|_| None).collect();
            let (mut whole, mut not) = (vec![0u32; ports.len()], Vec::new());
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                for (i, port) in ports.iter().enumerate() {
                    if conns[i].is_none() {
                        conns[i] = Conn::try_connect(*port);
                    }
                    let Some(c) = conns[i].as_mut() else {
                        continue;
                    };
                    match c.try_cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]) {
                        Ok(Resp::Array(r)) if r[0] == Resp::Int(60) => whole[i] += 1,
                        // Not from every master: told so.
                        Ok(Resp::Error(_)) => {}
                        Ok(r) => not.push(format!("{port}: {r:?}")),
                        Err(_) => conns[i] = None,
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            (whole, not)
        })
    };
    let r = nodes[3].conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    wait_until("the replica to take over", Duration::from_secs(20), || {
        nodes[3].is_master() && !nodes[0].is_master()
    });
    std::thread::sleep(Duration::from_secs(4));
    wait_until("the old master to sync", Duration::from_secs(20), || {
        nodes[0].repl_info("master_link_status").as_deref() == Some("up")
    });
    assert_eq!(nodes[3].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    nodes[3].kill();
    wait_until("the old master back", Duration::from_secs(40), || {
        nodes[0].is_master()
    });
    wait_until("a search to be answered", Duration::from_secs(20), || {
        let r = nodes[1]
            .conn()
            .cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
        r.err().is_none()
    });
    std::thread::sleep(Duration::from_secs(2));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let (whole, not) = searcher.join().unwrap();
    assert_eq!(not, Vec::<String>::new());
    assert!(whole.iter().all(|n| *n > 20), "{whole:?}");
}

/// How long the clients of [`searches_beside`] may take for all they send,
/// and the most any one command may: less than a node waits for another.
const ALL_WITHIN: Duration = Duration::from_secs(60);
const ONE_WITHIN: Duration = Duration::from_secs(5);

/// Three masters on `io` with `threads` threads each. On every one of them at
/// once, `clients` clients that search, a hundred times each; and, if `beside`,
/// others that run transactions, writes of several keys and, in a build with
/// Lua, scripts, for as long. Every search is answered, with every document,
/// and nothing waits for long.
fn searches_beside(io: &str, threads: &str, clients: usize, beside: bool) {
    let (nodes, _) = form_cluster_of(
        (0..3)
            .map(|_| Node::start(&["--io-model", io, "--threads", threads]))
            .collect(),
    );
    documents_across(&nodes, 0..=2999);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let from = Instant::now();
    let run = |port: u16, n: usize, cmds: Vec<Vec<String>>| {
        let stop = std::sync::Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut c = Conn::connect(port);
            c.stream.set_read_timeout(Some(ALL_WITHIN)).unwrap();
            let (mut longest, mut ran) = (Duration::ZERO, 0);
            while ran < n && !(n == usize::MAX && stop.load(std::sync::atomic::Ordering::Relaxed)) {
                for cmd in &cmds {
                    let parts: Vec<&str> = cmd.iter().map(String::as_str).collect();
                    let from = Instant::now();
                    let r = c.cmd(&parts);
                    longest = longest.max(from.elapsed());
                    if let Some(e) = r.err() {
                        return Err(format!("{port}: {cmd:?}: {e} after {:?}", from.elapsed()));
                    }
                    if cmd[0] == "FT.SEARCH" && r.array()[0] != Resp::Int(60) {
                        return Err(format!("{port}: {r:?}"));
                    }
                }
                ran += 1;
            }
            Ok((longest, ran))
        })
    };
    let words = |line: &str| -> Vec<String> { line.split(' ').map(String::from).collect() };
    let (mut searchers, mut others) = (Vec::new(), Vec::new());
    for (i, node) in nodes.iter().enumerate() {
        for _ in 0..clients {
            let search = vec![words("FT.SEARCH docs * SORTBY n LIMIT 0 5 NOCONTENT")];
            searchers.push(run(node.port, 100, search));
        }
        if !beside {
            continue;
        }
        let start = i as u16 * 5461;
        let tag = key_in(start..=start + 5000, "t");
        let (a, b) = (format!("{{{tag}}}a"), format!("{{{tag}}}b"));
        for _ in 0..2 {
            let exec = vec![
                words("MULTI"),
                words(&format!("SET {a} 1")),
                words(&format!("SET {b} 1")),
                words("EXEC"),
                words(&format!("MSET {a} 1 {b} 2")),
                words(&format!("DEL {a} {b}")),
            ];
            others.push(run(node.port, usize::MAX, exec));
        }
        if cfg!(feature = "lua") {
            let mut script = words("EVAL");
            script.push("return redis.call('SET', KEYS[1], 1)".into());
            script.extend(["1".to_string(), a.clone()]);
            others.push(run(node.port, usize::MAX, vec![script]));
        }
    }
    let mut failed = Vec::new();
    let mut slowest = Duration::ZERO;
    for t in searchers {
        match t.join().unwrap() {
            Ok((longest, _)) => slowest = slowest.max(longest),
            Err(e) => failed.push(e),
        }
    }
    let took = from.elapsed();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    for t in others {
        match t.join().unwrap() {
            Ok((longest, ran)) => {
                slowest = slowest.max(longest);
                assert!(ran > 0);
            }
            Err(e) => failed.push(e),
        }
    }
    let how = format!("{io}, {threads} threads, {clients} clients, beside others: {beside}");
    assert_eq!(failed, Vec::<String>::new(), "{how}");
    assert!(slowest < ONE_WITHIN, "{how}: one took {slowest:?}");
    assert!(took < ALL_WITHIN, "{how}: {took:?}");
}

/// Masters that search the cluster at once do not wait for each other: the
/// thread that serves a client is not what waits for the other masters.
#[test]
fn masters_that_search_at_once_do_not_wait_for_each_other() {
    for (threads, clients) in [("1", 2), ("2", 4), ("8", 12)] {
        searches_beside("tokio", threads, clients, false);
    }
}

/// Nor with transactions, writes of several keys and scripts on each, which
/// have the server to themselves: a search waits holding none of the gates.
#[test]
fn masters_that_search_beside_transactions_do_not_wait_for_each_other() {
    for (threads, clients) in [("1", 1), ("2", 2), ("8", 8)] {
        searches_beside("tokio", threads, clients, true);
    }
}

/// The same on io_uring, where a connection belongs to one thread: with one
/// thread, the one that serves the client is the one the others ask.
#[cfg(target_os = "linux")]
#[test]
fn masters_that_search_at_once_do_not_wait_for_each_other_on_io_uring() {
    for (threads, clients) in [("1", 2), ("2", 4), ("8", 12)] {
        searches_beside("uring", threads, clients, false);
    }
    for (threads, clients) in [("1", 1), ("2", 2), ("8", 8)] {
        searches_beside("uring", threads, clients, true);
    }
}

/// Definitions made on every master at once, each sent on to the others: the
/// same.
#[test]
fn masters_that_define_indexes_at_once_do_not_wait_for_each_other() {
    for io in io_models() {
        let (nodes, _) = form_cluster_of(
            (0..3)
                .map(|_| Node::start(&["--io-model", io, "--threads", "1"]))
                .collect(),
        );
        let makers: Vec<_> = nodes
            .iter()
            .enumerate()
            .map(|(n, node)| {
                let port = node.port;
                std::thread::spawn(move || {
                    let mut c = Conn::connect(port);
                    c.stream.set_read_timeout(Some(ALL_WITHIN)).unwrap();
                    let mut longest = Duration::ZERO;
                    for i in 0..20 {
                        let name = format!("i{n}-{i}");
                        let from = Instant::now();
                        let r = c.cmd(&["FT.CREATE", &name, "SCHEMA", "f", "TEXT"]);
                        assert!(r.is_ok(), "{r:?}");
                        longest = longest.max(from.elapsed());
                    }
                    longest
                })
            })
            .collect();
        for t in makers {
            let longest = t.join().unwrap();
            assert!(longest < Duration::from_secs(4), "{io}: {longest:?}");
        }
        for node in &nodes {
            let list = node.conn().cmd(&["FT._LIST"]);
            assert_eq!(list.array().len(), 60, "{io}");
        }
    }
}

/// A search finds what its client was told is written before it was sent:
/// on the node it is sent to, and on another.
#[test]
fn a_search_finds_what_was_written_before_it() {
    for io in io_models() {
        let (nodes, ranges) =
            form_cluster_of((0..3).map(|_| Node::start(&["--io-model", io])).collect());
        documents_across(&nodes, 0..=2999);
        let keys: Vec<String> = ranges.iter().map(|r| key_in(r.0..=r.1, "d:own")).collect();
        let mut on: Vec<Conn> = nodes.iter().map(Node::conn).collect();
        for i in 1000..1150 {
            let at = i % 3;
            let value = i.to_string();
            assert!(
                on[at]
                    .cmd(&["HSET", &keys[at], "n", &value])
                    .err()
                    .is_none()
            );
            let query = format!("@n:[{value} {value}]");
            for (n, c) in on.iter_mut().enumerate() {
                let r = c.cmd(&["FT.SEARCH", "docs", &query, "NOCONTENT"]);
                assert_eq!(
                    r.array().len(),
                    2,
                    "{io}: written on {at}, asked of {n}: {r:?}"
                );
                assert_eq!(r.array()[1].text(), keys[at], "{io}");
            }
        }
    }
}

/// Inside a transaction or a script a search is answered by its node alone,
/// from its own documents, and waits for no other: also with every master in
/// one at once.
#[test]
fn a_search_in_a_transaction_asks_no_other_master() {
    for io in io_models() {
        let (nodes, _) = form_cluster_of(
            (0..3)
                .map(|_| Node::start(&["--io-model", io, "--threads", "1"]))
                .collect(),
        );
        documents_across(&nodes, 0..=2999);
        let clients: Vec<_> = nodes
            .iter()
            .map(|n| {
                let port = n.port;
                std::thread::spawn(move || {
                    let mut c = Conn::connect(port);
                    let mut found = Vec::new();
                    for _ in 0..50 {
                        assert!(c.cmd(&["MULTI"]).is_ok());
                        c.cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
                        let r = c.cmd(&["EXEC"]);
                        found.push(r.array()[0].array()[0].int());
                        if cfg!(feature = "lua") {
                            let script = "return redis.call('FT.SEARCH', 'docs', '*')[1]";
                            found.push(c.cmd(&["EVAL", script, "0"]).int());
                        }
                    }
                    found.dedup();
                    found
                })
            })
            .collect();
        let mut sum = 0;
        for t in clients {
            let found = t.join().unwrap();
            assert_eq!(found.len(), 1, "{io}: {found:?}");
            sum += found[0];
        }
        assert_eq!(sum, 60, "{io}");
    }
}

/// `node` stopped where it stands until this is dropped: its connections stay
/// open, and nothing on them is answered.
#[cfg(unix)]
struct Stopped(libc::pid_t);

#[cfg(unix)]
impl Stopped {
    fn stop(node: &Node) -> Self {
        let pid = node.child.as_ref().unwrap().id() as libc::pid_t;
        // SAFETY: a signal to our own child, which has not been reaped.
        assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
        // The signal is taken by a thread of its own choice, when that thread
        // next runs: until then the others go on.
        #[cfg(target_os = "linux")]
        wait_until("the node to stop", Duration::from_secs(10), || {
            let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).unwrap();
            tasks.flatten().all(|task| {
                let stat = std::fs::read_to_string(task.path().join("stat"));
                stat.is_ok_and(|stat| stat.rsplit(") ").next().unwrap().starts_with('T'))
            })
        });
        Self(pid)
    }
}

#[cfg(unix)]
impl Drop for Stopped {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { libc::kill(self.0, libc::SIGCONT) };
    }
}

/// A master that does not answer: a search waits in the queue for it for as
/// long as its `TIMEOUT`, is told so then, and holds nothing up meanwhile; one
/// whose client was killed gives its place up; and once the master answers
/// again, so do the searches.
#[cfg(unix)]
#[test]
fn searches_wait_in_a_queue_for_a_master_that_does_not_answer() {
    for io in io_models() {
        let start = || {
            Node::start(&[
                "--io-model",
                io,
                "--threads",
                "2",
                "--cluster-node-timeout",
                "60000",
            ])
        };
        let (nodes, _) = form_cluster_of(vec![start(), start(), start()]);
        documents_across(&nodes, 0..=2999);
        let answered = |node: &Node| {
            let r = node
                .conn()
                .cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
            assert_eq!(r.array()[0].int(), 60, "{io}: {r:?}");
        };
        answered(&nodes[0]);
        // A client that waits is not an idle one.
        let r = nodes[0].conn().cmd(&["CONFIG", "SET", "timeout", "1"]);
        assert!(r.is_ok(), "{r:?}");
        let stopped = Stopped::stop(&nodes[2]);
        // As many as a node is asked by at once, and then some.
        let mut asking: Vec<Conn> = (0..16).map(|_| nodes[0].conn()).collect();
        asking.iter_mut().for_each(send_search);
        wait_until("the searches to begin", Duration::from_secs(10), || {
            let list = nodes[0].conn().cmd(&["CLIENT", "LIST"]).text();
            list.lines()
                .filter(|l| l.contains(" cmd=ft.search "))
                .count()
                == 16
        });
        // Until one is told that its turn did not come: the master is asked by
        // as many as may ask it.
        let search = [
            "FT.SEARCH",
            "docs",
            "*",
            "LIMIT",
            "0",
            "0",
            "TIMEOUT",
            "200",
        ];
        loop {
            let mut c = nodes[0].conn();
            // One whose turn does not come is told so after 200 ms; one that
            // is being asked for waits ten seconds.
            let wait = Duration::from_secs(3);
            c.stream.set_read_timeout(Some(wait)).unwrap();
            match c.try_cmd(&search) {
                Ok(r) => {
                    let e = r.err().unwrap_or_default().to_string();
                    assert!(e.contains("not asked: "), "{io}: {r:?}");
                    break;
                }
                Err(_) => asking.push(c),
            }
        }
        let mut killed = nodes[0].conn();
        let id = killed.cmd(&["CLIENT", "ID"]).int().to_string();
        send_search(&mut killed);
        let from = Instant::now();
        let queued: Vec<_> = (0..30)
            .map(|_| {
                let port = nodes[0].port;
                std::thread::spawn(move || {
                    let mut c = Conn::connect(port);
                    c.cmd(&[
                        "FT.SEARCH",
                        "docs",
                        "*",
                        "LIMIT",
                        "0",
                        "0",
                        "TIMEOUT",
                        "500",
                    ])
                })
            })
            .collect();
        // The node serves everything else.
        let mut c = nodes[0].conn();
        for _ in 0..50 {
            assert_eq!(c.cmd(&["PING"]), Resp::Simple("PONG".into()));
        }
        assert_eq!(c.cmd(&["CLIENT", "KILL", "ID", &id]).int(), 1);
        for t in queued {
            let r = t.join().unwrap();
            let e = r.err().unwrap_or_default().to_string();
            assert!(
                e.contains("could not be answered") && e.contains("not asked: "),
                "{io}: {r:?}"
            );
        }
        let took = from.elapsed();
        assert!(took >= Duration::from_millis(500), "{io}: {took:?}");
        assert!(took < Duration::from_secs(5), "{io}: {took:?}");

        // For longer than the `timeout` set.
        std::thread::sleep(Duration::from_secs(2));
        drop(stopped);
        for c in &mut asking {
            let wait = Duration::from_secs(30);
            c.stream.set_read_timeout(Some(wait)).unwrap();
            assert_eq!(c.read().unwrap().array()[0].int(), 60, "{io}");
        }
        let calls = calls_of(&nodes[2], "_ft.search");
        answered(&nodes[0]);
        assert_eq!(calls_of(&nodes[2], "_ft.search"), calls + 1, "{io}");
        // The first, those that waited, and this last one: not the killed
        // client's, nor those that gave up.
        assert_eq!(calls + 1, 1 + asking.len() as u64 + 1, "{io}");
    }
}

/// Clients of `node` whose last command is `cmd`.
fn clients_at(node: &Node, cmd: &str) -> usize {
    let list = node.conn().cmd(&["CLIENT", "LIST"]).text();
    let cmd = format!(" cmd={cmd} ");
    list.lines().filter(|l| l.contains(&cmd)).count()
}

/// The names of `node`'s indexes, sorted.
fn indexes_of(node: &Node) -> Vec<String> {
    let r = node.conn().cmd(&["FT._LIST"]);
    let mut names: Vec<String> = r.array().iter().map(Resp::text).collect();
    names.sort_unstable();
    names
}

/// Three nodes that take none of each other for failed.
fn three_patient_nodes(io: &str) -> Vec<Node> {
    let args = ["--io-model", io, "--threads", "4"];
    let args = [&args[..], &["--cluster-node-timeout", "60000"]].concat();
    form_cluster_of((0..3).map(|_| Node::start(&args)).collect()).0
}

/// `cmd` sent on a connection of its own, for its reply to be read later.
fn sent(node: &Node, cmd: &[&str]) -> Conn {
    let mut c = node.conn();
    let wait = Duration::from_secs(60);
    c.stream.set_read_timeout(Some(wait)).unwrap();
    let mut out = format!("*{}\r\n", cmd.len());
    for word in cmd {
        out.push_str(&format!("${}\r\n{word}\r\n", word.len()));
    }
    c.stream.write_all(out.as_bytes()).unwrap();
    c
}

/// `cmd` sent to `node` on a connection of its own, and run there: what it
/// changed is on its way to the other masters. Its reply is to be read later.
fn run_here(node: &Node, cmd: &[&str]) -> Conn {
    let stat = cmd[0].to_ascii_lowercase();
    let before = calls_of(node, &stat);
    let c = sent(node, cmd);
    wait_until("the command to run", Duration::from_secs(4), || {
        calls_of(node, &stat) > before
    });
    // It is counted, and then sent on.
    std::thread::sleep(Duration::from_millis(50));
    c
}

/// Searches wait for a master while the index they are of is dropped, and, in
/// every other round, created with another schema. Those that reach the master
/// after the drop find no index there, and do not bring the one they were sent
/// for back: every node has the same afterwards.
#[cfg(unix)]
#[test]
fn a_dropped_index_does_not_come_back_with_the_searches_that_waited() {
    for io in io_models() {
        let nodes = three_patient_nodes(io);
        for round in 0..6 {
            let r = nodes[0]
                .conn()
                .cmd(&["FT.CREATE", "docs", "SCHEMA", "f", "TEXT"]);
            assert!(r.is_ok(), "{io}: {r:?}");
            let stopped = Stopped::stop(&nodes[1]);
            let mut asking: Vec<Conn> = (0..40).map(|_| nodes[0].conn()).collect();
            asking.iter_mut().for_each(send_search);
            wait_until("the searches to begin", Duration::from_secs(10), || {
                clients_at(&nodes[0], "ft.search") == 40
            });
            let mut changes = vec![run_here(&nodes[0], &["FT.DROPINDEX", "docs"])];
            let again = round % 2 == 1;
            if again {
                let create = ["FT.CREATE", "docs", "SCHEMA", "other", "NUMERIC"];
                changes.push(run_here(&nodes[0], &create));
            }
            drop(stopped);
            for c in &mut changes {
                let r = c.read().unwrap();
                assert!(r.is_ok(), "{io}: {r:?}");
            }
            for c in &mut asking {
                c.read().unwrap();
            }
            for node in &nodes {
                if again {
                    let info = node.conn().cmd(&["FT.INFO", "docs"]);
                    let info = format!("{info:?}");
                    let other = format!("{:?}", b"other");
                    assert!(info.contains(&other), "{io}, {round}: {info}");
                } else {
                    assert_eq!(indexes_of(node), Vec::<String>::new(), "{io}, {round}");
                }
            }
            if again {
                let r = nodes[0].conn().cmd(&["FT.DROPINDEX", "docs"]);
                assert!(r.is_ok(), "{io}: {r:?}");
            }
        }
    }
}

/// An index dropped through one master while another creates it, at the same
/// moment: whoever is last there, a master that has it can search it at once,
/// though the others have just dropped it.
#[test]
fn an_index_created_while_it_is_dropped_can_be_searched_where_it_is() {
    for io in io_models() {
        let nodes = three_patient_nodes(io);
        let (mut differed, mut i) = (0, 0);
        while differed < 30 && i < 150 {
            i += 1;
            let name = format!("i{i}");
            let create = ["FT.CREATE", &name, "SCHEMA", "n", "NUMERIC"];
            assert!(nodes[0].conn().cmd(&create).is_ok(), "{io}");
            let mut changes = [
                sent(&nodes[0], &["FT.DROPINDEX", &name]),
                sent(&nodes[1], &create),
            ];
            for c in &mut changes {
                c.read().unwrap();
            }
            let have: Vec<&Node> = nodes
                .iter()
                .filter(|n| indexes_of(n).contains(&name))
                .collect();
            if have.is_empty() || have.len() == nodes.len() {
                continue;
            }
            differed += 1;
            let from = Instant::now();
            for node in &have {
                loop {
                    let r = node.conn().cmd(&["FT.SEARCH", &name, "*"]);
                    let Some(e) = r.err() else { break };
                    assert!(
                        from.elapsed() < Duration::from_secs(2),
                        "{io}, {i}, node {}: {e}",
                        node.port
                    );
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            for node in &nodes {
                assert!(indexes_of(node).contains(&name), "{io}, {i}");
            }
        }
        eprintln!("{io}: the nodes differed after {differed} of {i}");
    }
}

/// Definitions changed by many clients, one after another, while a master does
/// not answer: it is told in the same order, and ends with the same indexes.
#[cfg(unix)]
#[test]
fn definitions_reach_the_other_masters_in_the_order_they_were_made() {
    for io in io_models() {
        let nodes = three_patient_nodes(io);
        for _ in 0..3 {
            let stopped = Stopped::stop(&nodes[1]);
            let mut changes = Vec::new();
            for step in 0..4 {
                for i in 0..4 {
                    let name = format!("i{i}");
                    // Half of them end dropped.
                    if step == 3 && i % 2 == 0 {
                        continue;
                    }
                    let change = match step % 2 {
                        0 => vec!["FT.CREATE", &name, "SCHEMA", "f", "TEXT"],
                        _ => vec!["FT.DROPINDEX", &name],
                    };
                    changes.push(run_here(&nodes[0], &change));
                }
            }
            drop(stopped);
            for c in &mut changes {
                let r = c.read().unwrap();
                assert!(r.is_ok(), "{io}: {r:?}");
            }
            for node in &nodes {
                assert_eq!(indexes_of(node), ["i0", "i2"], "{io}");
            }
            for name in ["i0", "i2"] {
                let r = nodes[0].conn().cmd(&["FT.DROPINDEX", name]);
                assert!(r.is_ok(), "{io}: {r:?}");
            }
        }
    }
}

/// While one master does not answer, a node does not gather the others' parts
/// for every client there is: those parts are megabytes each here, and only
/// some are asked for until others have been read. All are answered in the end.
#[cfg(unix)]
#[test]
fn the_parts_held_for_a_master_that_does_not_answer_are_bounded() {
    for io in io_models() {
        let nodes = three_patient_nodes(io);
        let r = nodes[0]
            .conn()
            .cmd(&["FT.CREATE", "docs", "SCHEMA", "n", "NUMERIC"]);
        assert!(r.is_ok(), "{io}: {r:?}");
        // Eight megabytes, on the last node.
        let tag = key_in(10923..=16383, "t");
        let mut c = nodes[2].conn();
        let text = "x".repeat(8192);
        for i in 0..1000 {
            let key = format!("{{{tag}}}{i}");
            c.cmd(&["HSET", &key, "n", "1", "t", &text]);
        }
        let ask = [
            "FT.AGGREGATE",
            "docs",
            "*",
            "LOAD",
            "1",
            "@t",
            "GROUPBY",
            "0",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "n",
        ];
        let answered = |r: &Resp| {
            let counted = r.err().is_none() && r.array()[1].array()[1].text() == "1000";
            assert!(counted, "{io}: {:.200}", format!("{r:?}"));
        };
        answered(&nodes[0].conn().cmd(&ask));
        let before = calls_of(&nodes[2], "_ft.aggregate");
        let stopped = Stopped::stop(&nodes[1]);
        let mut asking: Vec<Conn> = (0..60).map(|_| sent(&nodes[0], &ask)).collect();
        let mut asked = 0;
        wait_until("no more to be asked for", Duration::from_secs(8), || {
            let last = asked;
            std::thread::sleep(Duration::from_millis(700));
            asked = calls_of(&nodes[2], "_ft.aggregate") - before;
            asked > 0 && asked == last
        });
        drop(stopped);
        assert!((4..=24).contains(&asked), "{io}: {asked} parts of 8 MB");
        for c in &mut asking {
            answered(&c.read().unwrap());
        }
    }
}

/// A search is one command in every count, however long it waits for the
/// other masters, and that time is in them; its client is not blocked.
#[cfg(unix)]
#[test]
fn a_search_across_masters_is_counted_once() {
    for io in io_models() {
        let (nodes, _) = form_cluster_of(
            (0..3)
                .map(|_| Node::start(&["--io-model", io, "--slowlog-log-slower-than", "100000"]))
                .collect(),
        );
        documents_across(&nodes, 0..=2999);
        let mut c = nodes[0].conn();
        let r = c.cmd(&["CONFIG", "SET", "latency-monitor-threshold", "100"]);
        assert!(r.is_ok(), "{r:?}");
        let number = |c: &mut Conn, section: &str, field: &str| -> u64 {
            let info = c.cmd(&["INFO", section]).text();
            info_field(&info, field).unwrap().parse().unwrap()
        };
        for (cmd, stat) in [
            (
                &["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"][..],
                "ft.search",
            ),
            (
                &["FT.AGGREGATE", "docs", "*", "GROUPBY", "1", "@in"][..],
                "ft.aggregate",
            ),
            (&["FT.TAGVALS", "docs", "in"][..], "ft.tagvals"),
            (&["FT.INFO", "docs"][..], "ft.info"),
            (
                &["FT.PROFILE", "docs", "SEARCH", "QUERY", "*"][..],
                "ft.profile",
            ),
        ] {
            assert!(c.cmd(&["SLOWLOG", "RESET"]).is_ok());
            c.cmd(&["LATENCY", "RESET"]);
            let calls = calls_of(&nodes[0], stat);
            let errors = number(&mut c, "stats", "total_error_replies");
            let mut asks = nodes[0].conn();
            let id = asks.cmd(&["CLIENT", "ID"]).int();
            let processed = number(&mut c, "stats", "total_commands_processed");
            let stopped = Stopped::stop(&nodes[2]);
            let asked = {
                let cmd: Vec<String> = cmd.iter().map(|w| w.to_string()).collect();
                std::thread::spawn(move || {
                    let cmd: Vec<&str> = cmd.iter().map(String::as_str).collect();
                    asks.cmd(&cmd)
                })
            };
            std::thread::sleep(Duration::from_millis(300));
            let row = c.cmd(&["CLIENT", "LIST", "ID", &id.to_string()]).text();
            assert!(row.contains(" flags=N "), "{io}, {stat}: {row}");
            assert_eq!(
                number(&mut c, "clients", "blocked_clients"),
                0,
                "{io}, {stat}"
            );
            drop(stopped);
            let r = asked.join().unwrap();
            assert!(r.err().is_none(), "{io}, {stat}: {r:?}");
            // The search, `CLIENT LIST`, and `INFO` twice.
            let now = number(&mut c, "stats", "total_commands_processed");
            assert_eq!(now - processed, 4, "{io}, {stat}");

            assert_eq!(calls_of(&nodes[0], stat), calls + 1, "{io}");
            let stats = c.cmd(&["INFO", "commandstats"]).text();
            let line = stats
                .lines()
                .find(|l| l.starts_with(&format!("cmdstat_{stat}:")))
                .unwrap()
                .to_string();
            let usec: u64 = line
                .split("usec=")
                .nth(1)
                .and_then(|l| l.split(',').next()?.parse().ok())
                .unwrap();
            assert!(usec >= 250_000, "{io}: {line}");
            assert!(
                line.contains("rejected_calls=0,failed_calls=0"),
                "{io}: {line}"
            );
            assert_eq!(
                number(&mut c, "stats", "total_error_replies"),
                errors,
                "{io}, {stat}: {}",
                c.cmd(&["INFO", "errorstats"]).text()
            );
            let slow = c.cmd(&["SLOWLOG", "GET"]);
            let of_it: Vec<&Resp> = slow
                .array()
                .iter()
                .filter(|e| e.array()[3].array()[0].text().eq_ignore_ascii_case(stat))
                .collect();
            assert_eq!(of_it.len(), 1, "{io}, {stat}: {slow:?}");
            assert!(
                of_it[0].array()[2].int() >= 250_000,
                "{io}, {stat}: {slow:?}"
            );
            let events = c.cmd(&["LATENCY", "HISTORY", "command"]);
            assert_eq!(
                events.array().len(),
                1,
                "{io}, {stat}: {events:?} {:?}",
                c.cmd(&["LATENCY", "LATEST"])
            );
        }
    }
}

/// Bytes sent on a connection of their own, then its side for writing shut;
/// what comes back, to the end.
fn sent_and_shut(port: u16, bytes: &[u8]) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s.write_all(bytes).unwrap();
    s.shutdown(std::net::Shutdown::Write).unwrap();
    let mut back = Vec::new();
    s.read_to_end(&mut back).unwrap();
    String::from_utf8_lossy(&back).into_owned()
}

/// Replies in the order of the commands around a search in one write, over
/// RESP2 and RESP3, with those a client wants none of left out; and to a
/// client that has shut its side for writing behind them.
#[test]
fn a_search_keeps_its_place_among_its_clients_commands() {
    for io in io_models() {
        let (nodes, _) =
            form_cluster_of((0..3).map(|_| Node::start(&["--io-model", io])).collect());
        documents_across(&nodes, 0..=2999);
        let count = "FT.SEARCH docs * LIMIT 0 0\r\n";
        for (sent, want) in [
            (
                format!("PING a\r\n{count}PING b\r\n{count}{count}PING c\r\n"),
                "$1\r\na\r\n*1\r\n:60\r\n$1\r\nb\r\n*1\r\n:60\r\n*1\r\n:60\r\n$1\r\nc\r\n",
            ),
            (count.to_string(), "*1\r\n:60\r\n"),
            (
                format!("CLIENT REPLY SKIP\r\n{count}PING b\r\n"),
                "$1\r\nb\r\n",
            ),
            (
                format!("CLIENT REPLY OFF\r\n{count}PING a\r\nCLIENT REPLY ON\r\n{count}"),
                "+OK\r\n*1\r\n:60\r\n",
            ),
            (
                format!("SET {{a}}x 1\r\nMULTI\r\nPING\r\nEXEC\r\n{count}"),
                "",
            ),
        ] {
            for _ in 0..10 {
                let back = sent_and_shut(nodes[0].port, sent.as_bytes());
                if want.is_empty() {
                    assert!(
                        back.ends_with("*1\r\n+PONG\r\n*1\r\n:60\r\n"),
                        "{io}: {back:?}"
                    );
                } else {
                    assert_eq!(back, want, "{io}: {sent:?}");
                }
            }
        }
        let back = sent_and_shut(
            nodes[0].port,
            format!("HELLO 3\r\n{count}PING b\r\n").as_bytes(),
        );
        assert!(
            back.starts_with('%') && back.ends_with("$1\r\nb\r\n"),
            "{io}: {back:?}"
        );
        assert!(back.contains("total_results\r\n:60\r\n"), "{io}: {back:?}");
    }
}

/// A search runs as the user its client is logged in as, whose rules are
/// looked at on the node it is sent to.
#[test]
fn a_search_across_masters_is_its_users() {
    let (nodes, _) = form_cluster(3);
    documents_across(&nodes, 0..=2999);
    let mut admin = nodes[0].conn();
    for user in [
        &["ACL", "SETUSER", "may", "on", ">p", "~*", "+@all"][..],
        &[
            "ACL",
            "SETUSER",
            "may-not",
            "on",
            ">p",
            "~*",
            "+@all",
            "-ft.search",
        ],
    ] {
        assert!(admin.cmd(user).is_ok());
    }
    let mut c = nodes[0].conn();
    assert!(c.cmd(&["AUTH", "may", "p"]).is_ok());
    let r = c.cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
    assert_eq!(r.array()[0].int(), 60, "{r:?}");
    assert!(c.cmd(&["AUTH", "may-not", "p"]).is_ok());
    let r = c.cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"]);
    assert!(r.err().is_some_and(|e| e.starts_with("NOPERM")), "{r:?}");
    let log = admin.cmd(&["ACL", "LOG"]);
    assert_eq!(log.array().len(), 1, "{log:?}");
    let at = log.array()[0]
        .array()
        .iter()
        .position(|f| matches!(f, Resp::Bulk(b) if b == b"count"))
        .unwrap();
    assert_eq!(log.array()[0].array()[at + 1].int(), 1, "{log:?}");
}

/// The reply to a count of every document, asked of `node`: how many, or the
/// error. `None` if the node does not answer.
fn count_of(node: &Node) -> Option<Result<i64, String>> {
    let mut c = Conn::try_connect(node.port)?;
    let r = c
        .try_cmd(&["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"])
        .ok()?;
    Some(match r.err() {
        Some(e) => Err(e.to_string()),
        None => Ok(r.array()[0].int()),
    })
}

/// Whether `node` answers a count now. Every document is in it, or it is an
/// error: never a part of them.
fn counts_all(node: &Node, want: i64) -> bool {
    match count_of(node) {
        Some(Ok(n)) => {
            assert_eq!(n, want, "node {}:\n{}", node.port, node.log());
            true
        }
        _ => false,
    }
}

/// A master killed outright, with no persistence, that is back empty: until
/// it knows whether it still owns its slots no search is answered from it, as
/// no key is, whether it is asked itself or another master is. Its replica
/// takes over, and both then answer with every document. Back before the
/// replica has taken over, which is held up here, and after.
#[cfg(unix)]
#[test]
fn a_master_back_without_its_documents_is_not_searched() {
    for late in [false, true] {
        let (mut masters, replicas, ranges) = form_with_replicas(3, &[]);
        documents_across(&masters, 0..=2999);
        assert_eq!(masters[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
        let key = key_in(ranges[0].0..=ranges[0].1, "k");
        let held = (!late).then(|| Stopped::stop(&replicas[0]));
        masters[0].kill();
        if late {
            wait_until("the replica to take over", Duration::from_secs(40), || {
                replicas[0].is_master() && counts_all(&masters[1], 60)
            });
        }
        masters[0].spawn();
        if let Some(held) = held {
            let from = Instant::now();
            while from.elapsed() < Duration::from_secs(1) {
                // Another first: a master that has no index is given it.
                for node in [&masters[1], &masters[0]] {
                    let mut c = node.conn();
                    for cmd in [
                        &["FT.SEARCH", "docs", "*", "LIMIT", "0", "0"][..],
                        &["FT.AGGREGATE", "docs", "*", "GROUPBY", "1", "@in"],
                        &["FT.TAGVALS", "docs", "in"],
                        &["FT.INFO", "docs"],
                        &["FT.PROFILE", "docs", "SEARCH", "QUERY", "*"],
                    ] {
                        let r = c.cmd(cmd);
                        assert!(
                            r.err().is_some_and(|e| e.starts_with("CLUSTERDOWN")),
                            "node {}, {cmd:?}: {r:?}",
                            node.port
                        );
                    }
                }
                let mut c = masters[0].conn();
                let r = c.cmd(&["GET", &key]);
                assert_eq!(r.err(), Some("CLUSTERDOWN The cluster is down"), "{r:?}");
                // In a transaction too, where a node answers alone.
                assert!(c.cmd(&["MULTI"]).is_ok());
                c.cmd(&["FT.SEARCH", "docs", "*"]);
                let r = c.cmd(&["EXEC"]);
                assert!(r.array()[0].err().is_some(), "{r:?}");
            }
            drop(held);
        }
        wait_until("the old master to answer", Duration::from_secs(60), || {
            // Replaced, it has no part to give, and holds no other up.
            let r = count_of(&masters[1]);
            assert!(!late || r == Some(Ok(60)), "{r:?}");
            let others = counts_all(&masters[1], 60);
            counts_all(&masters[0], 60) && others && !masters[0].is_master()
        });
        for node in masters.iter().chain(&replicas) {
            assert!(counts_all(node, 60), "{late}: {}", node.port);
        }
    }
}

/// A master that starts with its dataset, and one that has no replica, is
/// searched as soon as it serves its keys.
#[test]
fn a_master_back_with_its_documents_is_searched_at_once() {
    for aof in [true, false] {
        let (mut nodes, ranges) = {
            if aof {
                let (nodes, replicas, ranges) = form_with_replicas(3, &["--aof"]);
                let nodes: Vec<Node> = nodes.into_iter().chain(replicas).collect();
                (nodes, ranges)
            } else {
                form_cluster(3)
            }
        };
        documents_across(&nodes[..3], 0..=2999);
        if aof {
            assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
        }
        let key = key_in(ranges[0].0..=ranges[0].1, "k");
        nodes[0].kill();
        nodes[0].spawn();
        let mut c = nodes[0].conn();
        assert!(cmd_when_serving(&mut c, &["SET", &key, "v"]).is_ok());
        let want = if aof {
            60
        } else {
            (0..60)
                .filter(|i| slot_of(&format!("d:{i}")) > ranges[0].1)
                .count() as i64
        };
        // The other gives it the index, if it has none.
        for node in [&nodes[1], &nodes[0]] {
            let count = count_of(node);
            assert_eq!(
                count,
                Some(Ok(want)),
                "aof: {aof}, node {}:\n{}",
                node.port,
                nodes
                    .iter()
                    .map(|n| format!("node {}:\n{}", n.port, n.log()))
                    .collect::<String>()
            );
        }
    }
}

/// A master back with its dataset some time after its replica replaced it
/// serves nothing until it hears of that, a moment later. Its documents are
/// the new master's too, and are counted once.
#[test]
fn a_replaced_master_back_with_its_documents_counts_none_of_them_twice() {
    let (mut masters, replicas, _) = form_with_replicas(3, &["--aof"]);
    documents_across(&masters, 0..=2999);
    assert_eq!(masters[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    masters[0].kill();
    wait_until("the replica to take over", Duration::from_secs(60), || {
        replicas[0].is_master()
    });
    // Longer than a slot counts as one that moved lately.
    std::thread::sleep(Duration::from_secs(4));
    masters[0].spawn();
    wait_until("the old master to follow", Duration::from_secs(60), || {
        counts_all(&masters[1], 60);
        counts_all(&masters[2], 60);
        !masters[0].is_master()
            && masters[0].repl_info("master_link_status").as_deref() == Some("up")
    });
    wait_until("every node to answer", Duration::from_secs(60), || {
        masters.iter().chain(&replicas).all(|n| counts_all(n, 60))
    });
}

/// A whole cluster without persistence, killed and started at once: nobody has
/// the documents, and once a master serves its keys again it is searched.
#[test]
fn a_cluster_started_again_without_its_documents_is_searched_once_it_serves() {
    let (mut masters, mut replicas, ranges) = form_with_replicas(3, &[]);
    documents_across(&masters, 0..=2999);
    for node in masters.iter_mut().chain(&mut replicas) {
        node.kill();
    }
    for node in masters.iter_mut().chain(&mut replicas) {
        node.spawn();
    }
    let keys: Vec<String> = ranges.iter().map(|r| key_in(r.0..=r.1, "k")).collect();
    let nodes: Vec<&Node> = masters.iter().chain(&replicas).collect();
    // Whichever node of each shard serves it.
    let served = |key: &str| {
        nodes
            .iter()
            .any(|n| n.conn().cmd(&["SET", key, "v"]).is_ok())
    };
    wait_until("the keys to be served", Duration::from_secs(120), || {
        keys.iter().all(|key| served(key))
    });
    let first = nodes.iter().find(|n| n.is_master()).unwrap();
    let r = first
        .conn()
        .cmd(&["FT.CREATE", "docs", "ON", "HASH", "SCHEMA", "n", "NUMERIC"]);
    assert!(r.is_ok(), "{r:?}");
    for node in nodes.iter().filter(|n| n.is_master()) {
        assert_eq!(count_of(node), Some(Ok(0)), "{}", node.log());
    }
    wait_until("the replicas to answer", Duration::from_secs(40), || {
        nodes.iter().all(|n| count_of(n) == Some(Ok(0)))
    });
}

/// A replica answers a search once it has its master's documents: one that is
/// new, and one that was killed and started without its dataset. A master that
/// hands over to its replica and follows it had them, and goes on answering.
#[test]
fn a_replica_without_its_masters_documents_is_not_searched() {
    let (nodes, _) = form_cluster(3);
    documents_across(&nodes, 0..=2999);
    // In the cluster, with the index, and with no slot.
    let mut replica = Node::start(&[]);
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &replica.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    let master_id = nodes[0].id();
    wait_until("the node to be met", Duration::from_secs(20), || {
        let rows = replica.conn().cmd(&["CLUSTER", "NODES"]).text();
        // Asked for its part, it is given the index.
        rows.contains(&master_id)
            && count_of(&nodes[1]) == Some(Ok(60))
            && count_of(&replica) == Some(Ok(60))
    });
    let r = replica.conn().cmd(&["CLUSTER", "REPLICATE", &master_id]);
    assert!(r.is_ok(), "{r:?}");
    wait_until("the replica to answer", Duration::from_secs(30), || {
        counts_all(&replica, 60)
    });
    // The other masters hear within a heartbeat that it is a replica: until
    // then it is asked as well, and its master's documents are counted once.
    let from = Instant::now();
    while from.elapsed() < Duration::from_millis(1500) {
        assert_eq!(count_of(&nodes[1]), Some(Ok(60)));
        assert_eq!(count_of(&nodes[2]), Some(Ok(60)));
    }
    for _ in 0..3 {
        replica.kill();
        replica.spawn();
        wait_until("the replica to answer", Duration::from_secs(40), || {
            counts_all(&replica, 60)
        });
    }

    wait_until("the replica to be in step", Duration::from_secs(20), || {
        replica.repl_info("master_link_status").as_deref() == Some("up")
    });
    assert_eq!(nodes[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    let r = replica.conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "{r:?}");
    wait_until("the replica to take over", Duration::from_secs(20), || {
        if let Some(Err(e)) = count_of(&nodes[0]) {
            assert!(!e.contains("its master's data"), "{e}");
        }
        replica.is_master() && nodes[0].repl_info("master_link_status").as_deref() == Some("up")
    });
    assert!(counts_all(&nodes[0], 60) && counts_all(&replica, 60));
}

/// The ids of the clients a node has under `name`, by `CLIENT LIST`.
fn clients_named(node: &Node, name: &str) -> Vec<String> {
    let list = node.conn().cmd(&["CLIENT", "LIST"]).text();
    let name = format!(" name={name} ");
    list.lines()
        .filter(|l| l.contains(&name))
        .filter_map(|l| {
            l.split(' ')
                .find_map(|f| f.strip_prefix("id="))
                .map(String::from)
        })
        .collect()
}

fn connections_received(node: &Node) -> u64 {
    info_field(
        &node.conn().cmd(&["INFO", "stats"]).text(),
        "total_connections_received",
    )
    .unwrap()
    .parse()
    .unwrap()
}

/// The coordinator of a search asks the other masters over connections it
/// keeps, not a new one per search: 2,000 searches, eight at a time, open
/// a handful on each master where they used to open 2,000 and leave as
/// many sockets in TIME_WAIT on the coordinator, which ran out of ports
/// (#723). Kept connections the other masters close, by `CLIENT KILL` or a
/// restart, are replaced without the search failing.
#[test]
fn a_coordinator_keeps_its_connections_to_the_other_masters() {
    const SEARCH_NAME: &str = "kividb-cluster-search";
    // The most kept to one master: the node's command threads (`--threads
    // 2` here), or `search::POOL_IDLE_MAX` (16) if that is more.
    const KEPT_MAX: u64 = 16;
    let (mut nodes, _) = form_cluster(3);
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "docs",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "t",
        "TEXT",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let mut on = [0; 3];
    for i in 0..30 {
        let key = format!("doc:{i}");
        let at = (0..3)
            .find(|&n| {
                let r = nodes[n].conn().cmd(&["HSET", &key, "t", "hello"]);
                r.err().is_none_or(|e| !e.starts_with("MOVED"))
            })
            .unwrap();
        on[at] += 1;
    }
    assert!(on.iter().all(|n| *n > 0), "{on:?}");
    let all = |reply: &Resp| {
        assert_eq!(reply.array().first(), Some(&Resp::Int(30)), "{reply:?}");
    };
    all(&nodes[0]
        .conn()
        .cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT"]));

    let before: Vec<u64> = nodes[1..].iter().map(connections_received).collect();
    let port = nodes[0].port;
    let threads: Vec<_> = (0..8)
        .map(|_| {
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                for _ in 0..250 {
                    let r = c.cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT", "LIMIT", "0", "0"]);
                    assert_eq!(r.array().first(), Some(&Resp::Int(30)), "{r:?}");
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    for (node, before) in nodes[1..].iter().zip(&before) {
        // This test's own connections, to read the figure, count too.
        let grew = connections_received(node) - before;
        assert!(
            grew <= KEPT_MAX + 4,
            "{grew} connections for 2,000 searches"
        );
        let kept = clients_named(node, SEARCH_NAME).len() as u64;
        assert!((1..=KEPT_MAX).contains(&kept), "{kept} kept");
    }

    // The other masters close every connection kept to them: the next
    // searches are sent again on new ones, and answered.
    for node in &nodes[1..] {
        for id in clients_named(node, SEARCH_NAME) {
            node.conn().cmd(&["CLIENT", "KILL", "ID", &id]);
        }
        wait_until("kept connections closed", Duration::from_secs(10), || {
            clients_named(node, SEARCH_NAME).is_empty()
        });
    }
    let mut c = nodes[0].conn();
    for _ in 0..20 {
        let r = c.cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT", "LIMIT", "0", "0"]);
        assert_eq!(r.array().first(), Some(&Resp::Int(30)), "{r:?}");
    }

    // One restarts: the search reaches it on a new connection.
    nodes[2].restart();
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    let r = c.cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT", "LIMIT", "0", "0"]);
    assert!(r.err().is_none(), "{r:?}");
}

/// A master added after an index was created gets it: from the first
/// search sent anywhere in the cluster, or from the master it imports slots
/// from, before their keys. Its definition is the same in every detail.
#[test]
fn a_master_added_later_is_given_the_index() {
    let (mut nodes, _) = form_cluster(3);
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "idx",
        "ON",
        "HASH",
        "PREFIX",
        "2",
        "a:",
        "b:",
        "STOPWORDS",
        "1",
        "the",
        "SCORE",
        "0.5",
        "SCORE_FIELD",
        "rank",
        "SCHEMA",
        "title",
        "TEXT",
        "WEIGHT",
        "2.5",
        "NOSTEM",
        "tags",
        "AS",
        "t",
        "TAG",
        "SEPARATOR",
        ";",
        "CASESENSITIVE",
        "price",
        "NUMERIC",
        "SORTABLE",
        "rank",
        "NUMERIC",
        "name",
        "TEXT",
        "SORTABLE",
        "UNF",
        "v",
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
        "8",
        "EF_CONSTRUCTION",
        "100",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let attributes = |node: &Node| -> String {
        let info = node.conn().cmd(&["FT.INFO", "idx"]);
        let at = info
            .array()
            .iter()
            .position(|i| matches!(i, Resp::Bulk(b) if b == b"attributes"))
            .unwrap();
        format!("{:?}", info.array()[at + 1])
    };
    let definition = |node: &Node| -> String {
        let info = node.conn().cmd(&["FT.INFO", "idx"]);
        let at = info
            .array()
            .iter()
            .position(|i| matches!(i, Resp::Bulk(b) if b == b"index_definition"))
            .unwrap();
        format!("{:?}", info.array()[at + 1])
    };
    let want = attributes(&nodes[0]);
    let want_definition = definition(&nodes[0]);

    // Added empty, and given the index by a search.
    let late = Node::start(&[]);
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &late.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    nodes.push(late);
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 4);
    let found = nodes[1]
        .conn()
        .cmd(&["FT.SEARCH", "idx", "*", "LIMIT", "0", "0"]);
    assert_eq!(found.array()[0].int(), 0, "{found:?}");
    assert_eq!(attributes(&nodes[3]), want);
    assert_eq!(definition(&nodes[3]), want_definition);

    // Added, and given it by the master it imports from.
    let importer = Node::start(&[]);
    let r = nodes[0]
        .conn()
        .cmd(&["CLUSTER", "MEET", "127.0.0.1", &importer.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    nodes.push(importer);
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 5);
    let key = key_in(0..=99, "a");
    assert!(
        nodes[0]
            .conn()
            .cmd(&[
                "HSET",
                &key,
                "title",
                "hello world",
                "price",
                "0",
                "rank",
                "2"
            ])
            .int()
            == 3
    );
    let low = key_in(0..=99, "b");
    assert!(
        nodes[0]
            .conn()
            .cmd(&["HSET", &low, "title", "hello", "price", "1", "rank", "-inf"])
            .int()
            == 3
    );
    let mut d = nodes[4].conn();
    let id = d.cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "99"]).text();
    wait_until("the import", Duration::from_secs(30), || {
        let status = d.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &id]);
        status
            .array()
            .first()
            .is_some_and(|t| task_field(t, "state").text() == "completed")
    });
    assert_eq!(attributes(&nodes[4]), want);
    assert_eq!(definition(&nodes[4]), want_definition);
    let found = nodes[4]
        .conn()
        .cmd(&["FT.SEARCH", "idx", "hello", "NOCONTENT"]);
    assert_eq!(found.array()[0].int(), 1, "{found:?}");

    // Redis drops a document whose score is -inf only when the scores are
    // needed: a plain search does, but `SORTBY price` and `LIMIT 0 0` do not.
    // The coordinator asks every master for scores to merge its part, but must
    // tell them the client did not ask for them, or they drop `low` too.
    let found = nodes[4].conn().cmd(&[
        "FT.SEARCH",
        "idx",
        "hello",
        "SORTBY",
        "price",
        "ASC",
        "NOCONTENT",
    ]);
    assert_eq!(found.array()[0].int(), 2, "{found:?}");
    assert_eq!(found.array()[1].text(), key, "{found:?}");
    assert_eq!(found.array()[2].text(), low, "{found:?}");

    let found = nodes[4]
        .conn()
        .cmd(&["FT.SEARCH", "idx", "hello", "LIMIT", "0", "0"]);
    assert_eq!(found.array()[0].int(), 2, "{found:?}");

    let found = nodes[4].conn().cmd(&[
        "FT.SEARCH",
        "idx",
        "hello",
        "SORTBY",
        "price",
        "ASC",
        "WITHSCORES",
        "NOCONTENT",
        "SCORER",
        "DOCSCORE",
    ]);
    assert_eq!(found.array()[0].int(), 1, "{found:?}");
    assert_eq!(found.array()[1].text(), key, "{found:?}");
    assert_eq!(found.array()[2].text(), "2", "{found:?}");
}

/// What nodes send each other's client ports (index definitions, searches,
/// slot migration) logs in as `masteruser` / `masterauth`, as replication
/// does, with `default` limited the way a managed service limits it. The internal
/// user needs only the commands listed in `INTERNAL_USER`.
#[test]
fn nodes_talk_to_each_other_as_masteruser_with_default_limited() {
    const INTERNAL_USER: &[&str] = &[
        "on",
        ">int-s3cret",
        "-@all",
        "+auth",
        "+ping",
        "+psync",
        "+replconf",
        "+client|setname",
        "+cluster|syncslots",
        "+ft.create",
        "+ft.alter",
        "+ft.dropindex",
        "+ft.aliasadd",
        "+ft.aliasupdate",
        "+ft.aliasdel",
        "+ft.synupdate",
        "+ft.dictadd",
        "+ft.dictdel",
        "+ft.search",
        "+ft.aggregate",
        "+ft.info",
        "+ft.tagvals",
    ];
    let lock_down = |node: &Node| {
        let mut c = node.conn();
        let mut setuser = vec!["ACL", "SETUSER", "internal"];
        setuser.extend_from_slice(INTERNAL_USER);
        let r = c.cmd(&setuser);
        assert!(r.is_ok(), "{r:?}");
        let r = c.cmd(&["ACL", "SETUSER", "admin", "on", ">adm", "+@all", "~*", "&*"]);
        assert!(r.is_ok(), "{r:?}");
        assert!(c.cmd(&["CONFIG", "SET", "masteruser", "internal"]).is_ok());
        assert!(
            c.cmd(&["CONFIG", "SET", "masterauth", "int-s3cret"])
                .is_ok()
        );
        let r = c.cmd(&[
            "ACL",
            "SETUSER",
            "default",
            "reset",
            "on",
            "nopass",
            "-@all",
            "+auth",
            "+hello",
            "+psync",
            "+replconf",
            "+ping",
        ]);
        assert!(r.is_ok(), "{r:?}");
    };
    let admin = |node: &Node| {
        let mut c = node.conn();
        assert!(c.cmd(&["AUTH", "admin", "adm"]).is_ok());
        c
    };
    let (mut nodes, ranges) = form_cluster(3);
    for node in &nodes {
        lock_down(node);
    }
    let denied = nodes[0].conn().cmd(&["FT._LIST"]);
    assert!(
        denied.err().is_some_and(|e| e.contains("NOPERM")),
        "{denied:?}"
    );

    // Definitions reach every master.
    let r = admin(&nodes[0]).cmd(&[
        "FT.CREATE",
        "docs",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "title",
        "TEXT",
        "n",
        "NUMERIC",
        "SORTABLE",
        "t",
        "TAG",
    ]);
    assert!(r.is_ok(), "{r:?}");
    for node in &nodes {
        let list = admin(node).cmd(&["FT._LIST"]);
        assert!(list.array().iter().any(|i| i.text() == "docs"), "{list:?}");
    }
    for (i, (a, b)) in ranges.iter().enumerate() {
        let key = key_in(*a..=*b, "doc");
        let r = admin(&nodes[i]).cmd(&["HSET", &key, "title", "hello", "n", "1", "t", "x"]);
        assert_eq!(r.int(), 3, "{r:?}");
    }
    // Searches answer from every master.
    let mut c = admin(&nodes[1]);
    let found = c.cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT"]);
    assert_eq!(found.array()[0].int(), 3, "{found:?}");
    let grouped = c.cmd(&[
        "FT.AGGREGATE",
        "docs",
        "*",
        "GROUPBY",
        "1",
        "@t",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "c",
    ]);
    assert!(format!("{grouped:?}").contains("Bulk([51])"), "{grouped:?}");
    let tags = c.cmd(&["FT.TAGVALS", "docs", "t"]);
    assert_eq!(tags.array().len(), 1, "{tags:?}");
    let info = c.cmd(&["FT.INFO", "docs"]);
    let at = info
        .array()
        .iter()
        .position(|i| matches!(i, Resp::Bulk(b) if b == b"num_docs"))
        .unwrap();
    assert_eq!(info.array()[at + 1].int(), 3);

    // A master added later: given the index by a search, and slots by a
    // migration, both as the internal user.
    let late = Node::start(&[]);
    lock_down(&late);
    let r = admin(&nodes[0]).cmd(&["CLUSTER", "MEET", "127.0.0.1", &late.port.to_string()]);
    assert!(r.is_ok(), "{r:?}");
    nodes.push(late);
    wait_until("the late node to join", Duration::from_secs(30), || {
        nodes.iter().all(|n| {
            let info = admin(n).cmd(&["CLUSTER", "INFO"]).text();
            info.contains("cluster_state:ok") && info.contains("cluster_known_nodes:4")
        })
    });
    let found = admin(&nodes[2]).cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT"]);
    assert_eq!(found.array()[0].int(), 3, "{found:?}");
    let mut d = admin(&nodes[3]);
    let r = d.cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "99"]);
    let id = r.text();
    wait_until(
        "the import as the internal user",
        Duration::from_secs(30),
        || {
            let status = d.cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &id]);
            status
                .array()
                .first()
                .is_some_and(|t| task_field(t, "state").text() == "completed")
        },
    );
    let found = admin(&nodes[3]).cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT"]);
    assert_eq!(found.array()[0].int(), 3, "{found:?}");
}

/// `FT.INFO`'s `num_docs` is read off the documents each master's index
/// holds, those in the slots it serves (#590). Slots that move to another
/// master take their documents out of one index and into the other, so the
/// count of every master together stays what it was; and so again when the
/// slots move back. An index of vectors alone, which kept no list of its
/// documents.
#[test]
fn num_docs_follows_slots_that_move_out_and_back() {
    const DOCS: i64 = 60;
    let (nodes, ranges) = form_cluster(3);
    let owner = |key: &str| {
        let slot = slot_of(key);
        ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap()
    };
    let create = "FT.CREATE vecs ON HASH PREFIX 1 item: SCHEMA vec VECTOR FLAT 6 TYPE FLOAT32 \
                  DIM 2 DISTANCE_METRIC L2";
    let create: Vec<&str> = create.split_whitespace().collect();
    let r = nodes[0].conn().cmd(&create);
    assert!(r.is_ok(), "{r:?}");
    // The half of the first master's slots that moves, and how many of the
    // documents are in it.
    let (from, to) = (ranges[0].0, ranges[0].0 + (ranges[0].1 - ranges[0].0) / 2);
    let mut moving = 0;
    for i in 0..DOCS {
        let key = format!("item:{i}");
        moving += usize::from((from..=to).contains(&slot_of(&key)));
        let blob: Vec<u8> = [i as f32, 0.0]
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let r = nodes[owner(&key)]
            .conn()
            .cmd_bytes(&[b"HSET", key.as_bytes(), b"vec", &blob]);
        assert!(matches!(r, Resp::Int(1)), "{r:?}");
    }
    assert!(moving > 0, "no document in slots {from}-{to}");
    let num_docs = |node: &Node| {
        let info = node.conn().cmd(&["FT.INFO", "vecs"]);
        let at = info
            .array()
            .iter()
            .position(|i| matches!(i, Resp::Bulk(b) if b == b"num_docs"))
            .unwrap_or_else(|| panic!("no num_docs: {info:?}"));
        info.array()[at + 1].int()
    };
    let everywhere = |when: &str| {
        // The keys of a slot that left are deleted a moment after it did.
        wait_until(when, Duration::from_secs(30), || {
            nodes.iter().all(|node| num_docs(node) == DOCS)
        });
    };
    everywhere("every document counted");

    let (from, to) = (from.to_string(), to.to_string());
    for (taker, when) in [
        (1, "every document counted once the slots moved out"),
        (0, "every document counted once the slots moved back"),
    ] {
        let started = nodes[taker]
            .conn()
            .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &from, &to]);
        assert!(started.err().is_none(), "{when}: IMPORT: {started:?}");
        let id = started.text();
        wait_import_completed(&nodes[taker], &id);
        // The other node, the source, is still deleting its copy of the
        // slots when the taker is done, and an import the other way in that
        // window is refused ("already in progress"): the test took the
        // refusal for the import's id and then waited 60 s for it.
        wait_task_completed(
            &nodes[1 - taker],
            &id,
            "the source to finish its side of the migration",
        );
        everywhere(when);
    }
}

/// A shard that runs out of time tells the coordinator, which applies
/// `ON_TIMEOUT`: `fail` is an error, `return` a partial reply. RESP3 puts
/// the warning on the coordinator's reply; over RESP2 there is none.
/// Documents are loaded until a 1 ms search times out, then four times as
/// many again, so that a fast host does not finish the queries after it.
#[test]
fn a_timed_out_search_is_reported_across_the_cluster() {
    let (nodes, ranges) = form_cluster(3);
    let owner = |key: &str| {
        let slot = slot_of(key);
        ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap()
    };
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "to",
        "PREFIX",
        "1",
        "to:",
        "SCHEMA",
        "t",
        "TEXT",
    ]);
    assert!(r.is_ok(), "{r:?}");

    let insert = |start: usize, n: usize| {
        let mut buckets: Vec<Vec<String>> = vec![Vec::new(); nodes.len()];
        for i in start..start + n {
            let key = format!("to:{i}");
            let node = owner(&key);
            buckets[node].push(key);
        }
        for (i, keys) in buckets.iter().enumerate() {
            if keys.is_empty() {
                continue;
            }
            let mut c = nodes[i].conn();
            for chunk in keys.chunks(250) {
                let cmds: Vec<Vec<&str>> = chunk
                    .iter()
                    .map(|k| vec!["HSET", k.as_str(), "t", "x"])
                    .collect();
                for r in c.pipeline(&cmds) {
                    assert!(matches!(r, Resp::Int(_)), "{r:?}");
                }
            }
        }
    };

    let warned = |reply: &Resp| {
        reply.map().iter().any(|(k, v)| {
            k.text() == "warning"
                && v.array()
                    .iter()
                    .any(|w| w.text().contains("Timeout limit was reached"))
        })
    };

    let mut n = 0usize;
    let mut timed_out = false;
    while n < 200_000 {
        insert(n, 8_000);
        n += 8_000;
        let mut c = nodes[0].conn();
        let hello = c.cmd(&["HELLO", "3"]);
        assert!(matches!(hello, Resp::Map(_)), "{hello:?}");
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
    assert!(
        timed_out,
        "TIMEOUT 1 still finished after {n} documents across the cluster"
    );
    insert(n, 4 * n);
    n *= 5;

    // No limit: every master's part, whole.
    let mut c = nodes[1].conn();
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
    assert_eq!(all.array()[0].int(), n as i64, "{all:?}");
    let count = |c: &mut Conn, timeout: &str| {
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
    let all = count(&mut c, "0");
    assert_eq!(all.array()[1].array()[1].text(), n.to_string(), "{all:?}");

    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "fail"]).is_ok());
    let failed = c.cmd(&["FT.SEARCH", "to", "*", "TIMEOUT", "1"]);
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return"]).is_ok());
    assert!(
        failed
            .err()
            .is_some_and(|e| e.contains("Timeout limit was reached")),
        "{failed:?}"
    );

    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "fail"]).is_ok());
    let failed = count(&mut c, "1");
    assert!(c.cmd(&["FT.CONFIG", "SET", "ON_TIMEOUT", "return"]).is_ok());
    assert!(
        failed
            .err()
            .is_some_and(|e| e.contains("Timeout limit was reached")),
        "{failed:?}"
    );

    let mut c = nodes[2].conn();
    let hello = c.cmd(&["HELLO", "3"]);
    assert!(matches!(hello, Resp::Map(_)), "{hello:?}");
    let reply = c.cmd(&["FT.SEARCH", "to", "*", "NOCONTENT", "TIMEOUT", "1"]);
    assert!(warned(&reply), "{reply:?}");
    let reply = count(&mut c, "1");
    assert!(warned(&reply), "{reply:?}");

    // Over RESP2: a count short of the whole, and no error.
    let mut c = nodes[0].conn();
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
    assert!(reply.array()[0].int() < n as i64, "{reply:?}");
}

// ── A master back without its data ───────────────────────────────────────────

/// `masters` masters sharing the slots, each with one replica, every node
/// started with `extra`. Returns the masters, their replicas (in the same
/// order) and each master's inclusive slot range.
fn form_with_replicas(masters: usize, extra: &[&str]) -> (Vec<Node>, Vec<Node>, Vec<(u16, u16)>) {
    form_with_replicas_env(masters, extra, &[])
}

/// [`form_with_replicas`], every node's process given `env` besides.
fn form_with_replicas_env(
    masters: usize,
    extra: &[&str],
    env: &[(&str, &str)],
) -> (Vec<Node>, Vec<Node>, Vec<(u16, u16)>) {
    let nodes: Vec<Node> = (0..masters)
        .map(|_| Node::start_with_env(extra, env))
        .collect();
    let per = 16384 / masters;
    let mut ranges = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let start = (i * per) as u16;
        let end = if i == masters - 1 {
            16383
        } else {
            ((i + 1) * per - 1) as u16
        };
        let r = node.conn().cmd(&[
            "CLUSTER",
            "ADDSLOTSRANGE",
            &start.to_string(),
            &end.to_string(),
        ]);
        assert!(r.is_ok(), "ADDSLOTSRANGE: {r:?}");
        ranges.push((start, end));
    }
    for node in &nodes[1..] {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &node.port.to_string()]);
        assert!(r.is_ok(), "MEET: {r:?}");
    }
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), masters);
    let mut replicas = Vec::new();
    for master in &nodes {
        let replica = Node::start_with_env(extra, env);
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "127.0.0.1", &replica.port.to_string()]);
        assert!(r.is_ok(), "MEET: {r:?}");
        let master_id = master.id();
        wait_until(
            "replica to learn of its master",
            Duration::from_secs(15),
            || {
                replica
                    .conn()
                    .cmd(&["CLUSTER", "NODES"])
                    .text()
                    .lines()
                    .any(|l| l.starts_with(&master_id))
            },
        );
        let r = replica.conn().cmd(&["CLUSTER", "REPLICATE", &master_id]);
        assert!(r.is_ok(), "REPLICATE: {r:?}");
        wait_until("replica to sync", Duration::from_secs(20), || {
            replica.repl_info("master_link_status").as_deref() == Some("up")
        });
        replicas.push(replica);
    }
    let all: Vec<&Node> = nodes.iter().chain(replicas.iter()).collect();
    wait_cluster_ok(&all, 2 * masters);
    (nodes, replicas, ranges)
}

/// The port in a `MOVED <slot> <host>:<port>` error.
fn moved_port(error: &str) -> Option<u16> {
    error
        .strip_prefix("MOVED ")?
        .rsplit(':')
        .next()?
        .parse()
        .ok()
}

/// The port of the master serving `key`, asked of each of `ports` in turn
/// and following a redirect; `None` while no node will say.
fn serving_port(ports: &[u16], key: &str) -> Option<u16> {
    for &port in ports {
        let Some(mut c) = Conn::try_connect(port) else {
            continue;
        };
        match c.try_cmd(&["GET", key]) {
            Ok(Resp::Error(e)) => {
                if let Some(p) = moved_port(&e) {
                    return Some(p);
                }
            }
            Ok(_) => return Some(port),
            Err(_) => {}
        }
    }
    None
}

/// The keys of `keys` (all of one slot) that the master serving them does
/// not hold with the value `v`.
fn missing_keys(ports: &[u16], keys: &[String]) -> Vec<String> {
    let Some(first) = keys.first() else {
        return Vec::new();
    };
    let port = serving_port(ports, first).expect("a master serving the slot");
    let mut c = Conn::connect(port);
    let mut missing = Vec::new();
    for chunk in keys.chunks(500) {
        let gets: Vec<Vec<&str>> = chunk.iter().map(|k| vec!["GET", k.as_str()]).collect();
        for (k, r) in chunk.iter().zip(c.pipeline(&gets)) {
            if r != Resp::Bulk(b"v".to_vec()) {
                missing.push(k.clone());
            }
        }
    }
    missing
}

/// A writer that sets keys `{tag}:w0`, `{tag}:w1`, ... until `stop`, going
/// wherever it is redirected, round the nodes of `ports` when one does not
/// answer, and returns the keys whose `SET` was acknowledged. While `hold`
/// is set it sends nothing, and says so in `held` once its last write is
/// answered.
fn acknowledged_writer(
    stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    hold: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    held: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    ports: Vec<u16>,
    tag: &str,
) -> std::thread::JoinHandle<Vec<String>> {
    let stop = std::sync::Arc::clone(stop);
    let hold = std::sync::Arc::clone(hold);
    let held = std::sync::Arc::clone(held);
    let tag = tag.to_string();
    std::thread::spawn(move || {
        let mut acked = Vec::new();
        let mut i = 0u64;
        let mut at = 0usize;
        let mut port = ports[0];
        let mut conn: Option<Conn> = None;
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            if hold.load(std::sync::atomic::Ordering::SeqCst) {
                held.store(true, std::sync::atomic::Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            held.store(false, std::sync::atomic::Ordering::SeqCst);
            if conn.is_none() {
                conn = Conn::try_connect(port);
                if let Some(c) = &conn {
                    let _ = c.stream.set_read_timeout(Some(Duration::from_secs(2)));
                } else {
                    at = (at + 1) % ports.len();
                    port = ports[at];
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
            }
            let key = format!("{{{tag}}}:w{i}");
            i += 1;
            match conn.as_mut().map(|c| c.try_cmd(&["SET", &key, "v"])) {
                Some(Ok(r)) if r.is_ok() => acked.push(key),
                Some(Ok(Resp::Error(e))) => {
                    if let Some(p) = moved_port(&e) {
                        port = p;
                        conn = None;
                    } else {
                        // CLUSTERDOWN, TRYAGAIN: not acknowledged; again
                        // in a moment.
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                _ => {
                    conn = None;
                    at = (at + 1) % ports.len();
                    port = ports[at];
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        acked
    })
}

/// The AKS run's B2: a shard master with no persistence is killed outright
/// and is back, empty, well inside the node timeout, with its node id and
/// slots from nodes.conf, so nobody fails it over. Its replica holds the
/// shard's only copy. It used to refuse the empty master's dataset only
/// while the master had no keys at all; once clients had written a few, the
/// next attempt (10 s later) dropped every key it held and loaded those.
/// Now the master knows it came back without its dataset: it serves nothing
/// and its replica takes over. Every write acknowledged before the kill, or
/// after it by whichever node then served the slot, is there at the end.
#[test]
fn a_master_back_empty_inside_the_node_timeout_loses_no_acknowledged_write() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut masters, replicas, ranges) = form_with_replicas(3, &[]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "lost");
    let before: Vec<String> = (0..2000).map(|i| format!("{{{tag}}}:b{i}")).collect();
    {
        let mut c = masters[0].conn();
        for chunk in before.chunks(500) {
            let sets: Vec<Vec<&str>> = chunk.iter().map(|k| vec!["SET", k.as_str(), "v"]).collect();
            assert!(c.pipeline(&sets).iter().all(Resp::is_ok));
        }
        assert_eq!(c.cmd(&["WAIT", "1", "5000"]).int(), 1);
    }
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicBool::new(false));
    let held = Arc::new(AtomicBool::new(false));
    let writer = acknowledged_writer(&stop, &hold, &held, ports.clone(), &tag);
    std::thread::sleep(Duration::from_millis(500));

    // Replication is asynchronous: a write the master answered in the
    // moment before the kill may not have left it, and is lost by any
    // master killed outright, Redis's too. That is not what this test is
    // about, so the writer is held and the replica let catch up first.
    hold.store(true, Ordering::SeqCst);
    wait_until("the writer to hold", Duration::from_secs(10), || {
        held.load(Ordering::SeqCst)
    });
    wait_until(
        "the replica to have every acknowledged write",
        Duration::from_secs(30),
        || {
            let offset = |port: u16, field: &str| {
                Conn::try_connect(port)
                    .and_then(|mut c| c.try_cmd(&["INFO", "replication"]).ok())
                    .and_then(|i| info_field(&i.text(), field))
            };
            let sent = offset(masters[0].port, "master_repl_offset");
            sent.is_some() && sent == offset(replicas[0].port, "slave_repl_offset")
        },
    );

    // Killed and back in well under the node timeout.
    masters[0].kill();
    masters[0].spawn();
    hold.store(false, Ordering::SeqCst);

    // Long enough for the old behaviour to show: the replica's second try,
    // 10 s after it first refused, found keys on the master and gave in.
    // Meanwhile: does the master ever list the replica as online while the
    // replica says it is not in sync with it?
    let mut contradictions = Vec::new();
    let until = Instant::now() + Duration::from_secs(25);
    while Instant::now() < until {
        let replica_out = |r: &Node| {
            Conn::try_connect(r.port)
                .and_then(|mut c| c.try_cmd(&["INFO", "replication"]).ok())
                .map(|i| i.text())
                .is_some_and(|i| {
                    info_field(&i, "role").as_deref() == Some("slave")
                        && info_field(&i, "master_link_status").as_deref() == Some("down")
                })
        };
        if replica_out(&replicas[0])
            && let Some(info) = Conn::try_connect(masters[0].port)
                .and_then(|mut c| c.try_cmd(&["INFO", "replication"]).ok())
                .map(|i| i.text())
            && info.contains("state=online")
            && replica_out(&replicas[0])
        {
            contradictions.push(info);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    stop.store(true, Ordering::Relaxed);
    let during = writer.join().unwrap();

    wait_until(
        "a master to serve the slot",
        Duration::from_secs(30),
        || serving_port(&ports, &before[0]).is_some(),
    );
    let lost_before = missing_keys(&ports, &before);
    let lost_during = missing_keys(&ports, &during);
    assert!(
        lost_before.is_empty() && lost_during.is_empty(),
        "{} of {} keys written before the kill and {} of {} acknowledged after it are gone \
         (first: {:?}); the master listed a replica out of sync with it as online {} \
         time(s){}.\nrestarted master:\n{}\nreplica:\n{}",
        lost_before.len(),
        before.len(),
        lost_during.len(),
        during.len(),
        lost_before.first().or(lost_during.first()),
        contradictions.len(),
        contradictions
            .first()
            .map(|i| format!(":\n{i}"))
            .unwrap_or_default(),
        masters[0].log(),
        replicas[0].log()
    );
    assert!(
        contradictions.is_empty(),
        "the master listed as online a replica that was not in sync with it:\n{}",
        contradictions[0]
    );
    assert!(
        !during.is_empty(),
        "no write was acknowledged after the kill"
    );
    // The replica took over; the old master follows it.
    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(30),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    let log = masters[0].log();
    assert!(log.contains("came back without its dataset"), "{log}");
}

/// How long a promotion is held, the node's bus muted, between its claim of
/// the slots and its replication layer made a master, as a node that
/// answers no one would be: the time between a replica's win and its first
/// write can be tested.
const PROMOTION_DELAY: &str = "KIVIDB_TEST_PROMOTION_DELAY_MS";
/// What a node logs as that delay begins.
const PROMOTION_HELD: &str = "Promotion held for a test delay";
/// What a fenced master logs while it waits on a replica that has failed.
const HOLDING_BACK: &str = "Lost-dataset fence holding back";

/// Wait until `node`'s log has `what` in it.
fn wait_for_log(node: &Node, what: &str, timeout: Duration) {
    wait_until(&format!("`{what}` in the log"), timeout, || {
        node.log().contains(what)
    });
}

/// `n` keys of `tag`, written to `master` and acknowledged by a replica.
fn written_before(master: &Node, tag: &str, n: usize) -> Vec<String> {
    let keys: Vec<String> = (0..n).map(|i| format!("{{{tag}}}:b{i}")).collect();
    let mut c = master.conn();
    for chunk in keys.chunks(500) {
        let sets: Vec<Vec<&str>> = chunk.iter().map(|k| vec!["SET", k.as_str(), "v"]).collect();
        assert!(c.pipeline(&sets).iter().all(Resp::is_ok));
    }
    assert!(c.cmd(&["WAIT", "1", "5000"]).int() >= 1);
    keys
}

/// A write to a node whose promotion is held: refused (`READONLY`), never
/// acknowledged. Until the promotion goes on, its replication layer is a
/// replica's: nothing it acknowledges depends on the promotion completing,
/// nor on the old master.
fn assert_refuses_writes_while_held(node: &Node, tag: &str) {
    let r = node
        .conn()
        .cmd(&["SET", &format!("{{{tag}}}:during-hold"), "v"]);
    assert!(
        !r.is_ok(),
        "a write was acknowledged while the promotion was held: {r:?}"
    );
}

/// Every key of `before` and `during` held by the master serving them.
fn assert_none_lost(ports: &[u16], before: &[String], during: &[String], logs: &[&Node]) {
    wait_until(
        "a master to serve the slot",
        Duration::from_secs(30),
        || serving_port(ports, &before[0]).is_some(),
    );
    let lost_before = missing_keys(ports, before);
    let lost_during = if during.is_empty() {
        Vec::new()
    } else {
        missing_keys(ports, during)
    };
    assert!(
        lost_before.is_empty() && lost_during.is_empty(),
        "{} of {} keys written before and {} of {} acknowledged after are gone (first: {:?}).\n{}",
        lost_before.len(),
        before.len(),
        lost_during.len(),
        during.len(),
        lost_before.first().or(lost_during.first()),
        logs.iter()
            .map(|n| format!("node {}:\n{}", n.port, n.log()))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The same, with the replica held for six seconds once it has won its
/// election, during which it answers nobody and is failed (the restarted
/// master logs that it holds its fence for it). The master holds its fence
/// for a replica only just failed, the replica takes no full sync once the
/// cluster has it a master and answers writes `READONLY` while it is held,
/// and every key written before and every write acknowledged after the
/// restart is kept.
#[test]
fn a_replica_promoted_while_its_master_restarts_keeps_every_acknowledged_write() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut masters, replicas, ranges) =
        form_with_replicas_env(3, &[], &[(PROMOTION_DELAY, "6000")]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "slowsave");
    let before = written_before(&masters[0], &tag, 2000);
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicBool::new(true));
    let held = Arc::new(AtomicBool::new(false));
    let writer = acknowledged_writer(&stop, &hold, &held, ports.clone(), &tag);
    wait_until("the writer to hold", Duration::from_secs(10), || {
        held.load(Ordering::SeqCst)
    });

    // Killed and back in well under the node timeout.
    masters[0].kill();
    masters[0].spawn();
    hold.store(false, Ordering::SeqCst);

    wait_for_log(&replicas[0], PROMOTION_HELD, Duration::from_secs(30));
    assert_refuses_writes_while_held(&replicas[0], &tag);
    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(60),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    std::thread::sleep(Duration::from_secs(2));
    stop.store(true, Ordering::Relaxed);
    let during = writer.join().unwrap();

    assert_none_lost(&ports, &before, &during, &[&masters[0], &replicas[0]]);
    let master_log = masters[0].log();
    assert!(
        master_log.contains(HOLDING_BACK),
        "the window did not open: the master never saw its replica failed while it was held\n\
         {master_log}"
    );
    let replica_log = replicas[0].log();
    assert!(
        !replica_log.contains("local keys before loading"),
        "the replica dropped its dataset for a sync:\n{replica_log}"
    );
    assert!(
        !during.is_empty(),
        "no write was acknowledged after the kill"
    );
}

/// A replica that wins a manual failover with its master alive, and is
/// killed while its promotion is held (six seconds): it comes back, from its
/// AOF, and either follows the old master, which serves on, or completes its
/// promotion, if a majority of the masters hold it as the owner by then, and
/// the old master follows it. It acknowledges no write while it is held, and
/// every write acknowledged by either is kept.
#[test]
fn a_replica_killed_while_its_promotion_is_held_keeps_every_acknowledged_write() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let aof = ["--aof", "--appendfsync", "always"];
    let (masters, mut replicas, ranges) =
        form_with_replicas_env(3, &aof, &[(PROMOTION_DELAY, "6000")]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "killsave");
    let before = written_before(&masters[0], &tag, 500);
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicBool::new(false));
    let held = Arc::new(AtomicBool::new(false));
    let writer = acknowledged_writer(&stop, &hold, &held, ports.clone(), &tag);
    std::thread::sleep(Duration::from_millis(500));

    let r = replicas[0].conn().cmd(&["CLUSTER", "FAILOVER"]);
    assert!(r.is_ok(), "CLUSTER FAILOVER: {r:?}");
    wait_for_log(&replicas[0], PROMOTION_HELD, Duration::from_secs(30));
    assert_refuses_writes_while_held(&replicas[0], &tag);
    replicas[0].kill();
    replicas[0].spawn();

    let follows = |master: &Node, replica: &Node| {
        master.is_master()
            && !replica.is_master()
            && replica.repl_info("master_link_status").as_deref() == Some("up")
    };
    wait_until(
        "one of the two to serve, the other following it",
        Duration::from_secs(60),
        || follows(&masters[0], &replicas[0]) || follows(&replicas[0], &masters[0]),
    );
    std::thread::sleep(Duration::from_secs(2));
    stop.store(true, Ordering::Relaxed);
    let during = writer.join().unwrap();
    assert_none_lost(&ports, &before, &during, &[&masters[0], &replicas[0]]);
    assert!(!during.is_empty(), "no write was acknowledged");
}

/// A replica with the dataset guard off standing in an election to replace
/// its master (`CLUSTER FAILOVER FORCE`, its votes slow to count), while the
/// master comes back with nothing but trusts what it has (`appendonly yes`,
/// its AOF gone): it sends its dataset to no replica while one stands for
/// its slots, and the replica would take no full sync (an earlier version
/// offers one). The replica wins the election, and keeps every key.
#[test]
fn a_replica_in_an_election_keeps_its_dataset_with_the_guard_off() {
    let (mut masters, replicas, ranges) =
        form_with_replicas_env(3, &["--aof"], &[("KIVIDB_TEST_VOTE_DELAY_MS", "4000")]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "guardoff");
    let before = written_before(&masters[0], &tag, 500);
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    let r = replicas[0]
        .conn()
        .cmd(&["CONFIG", "SET", "replica-full-sync-guard", "off"]);
    assert!(r.is_ok(), "{r:?}");
    let r = replicas[0].conn().cmd(&["CLUSTER", "FAILOVER", "FORCE"]);
    assert!(r.is_ok(), "FORCE: {r:?}");
    wait_for_log(&replicas[0], "starting election", Duration::from_secs(10));

    masters[0].kill();
    remove_dataset_files(&masters[0]);
    masters[0].spawn();

    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(60),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    assert_none_lost(&ports, &before, &[], &[&masters[0], &replicas[0]]);
    let log = replicas[0].log();
    assert!(
        log.contains("stands in an election") || log.contains("LOADING this master has just"),
        "the window was not exercised: no full sync was asked for during the election\n{log}"
    );
}

/// A master failed outright (an automatic failover, in which it has no
/// vote) and back empty while its replica, having won, is held (ten
/// seconds), during which it answers nobody and is failed. The
/// master holds its fence until its replica has been failed for
/// `max(30 s, 6 node timeouts)`, by when the promotion is heard of, and
/// every acknowledged write is kept.
#[test]
fn an_automatic_failover_with_the_master_back_empty_keeps_every_write() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut masters, replicas, ranges) =
        form_with_replicas_env(3, &[], &[(PROMOTION_DELAY, "10000")]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "autosave");
    let before = written_before(&masters[0], &tag, 2000);
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicBool::new(true));
    let held = Arc::new(AtomicBool::new(false));
    let writer = acknowledged_writer(&stop, &hold, &held, ports.clone(), &tag);
    wait_until("the writer to hold", Duration::from_secs(10), || {
        held.load(Ordering::SeqCst)
    });

    masters[0].kill();
    hold.store(false, Ordering::SeqCst);
    wait_for_log(&replicas[0], PROMOTION_HELD, Duration::from_secs(30));
    masters[0].spawn();

    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(60),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    std::thread::sleep(Duration::from_secs(2));
    stop.store(true, Ordering::Relaxed);
    let during = writer.join().unwrap();
    assert_none_lost(&ports, &before, &during, &[&masters[0], &replicas[0]]);
    let master_log = masters[0].log();
    assert!(
        master_log.contains(HOLDING_BACK),
        "the window did not open: the master never saw its replica failed while it was held\n\
         {master_log}"
    );
}

/// A replica stopped for longer than its master's fence holds, while the
/// master is killed and back empty: the master waits for the replica, then
/// serves, and takes writes of its own. `repl-timeout` 5 s.
struct ServedWithoutItsReplica {
    masters: Vec<Node>,
    replicas: Vec<Node>,
    before: Vec<String>,
}

/// [`ServedWithoutItsReplica`]: set up, and the replica running again,
/// once it has refused the master's dataset. It has said why, kept every
/// key, and not taken over: the master may have acknowledged writes since
/// it served again, and has (`after`).
fn served_without_its_replica(tag: &str) -> ServedWithoutItsReplica {
    let (mut masters, replicas, ranges) = form_with_replicas(3, &["--repl-timeout", "5"]);
    let tag = key_in(ranges[0].0..=ranges[0].1, tag);
    let before = written_before(&masters[0], &tag, 2000);
    signal(&replicas[0], "-STOP");
    masters[0].kill();
    masters[0].spawn();
    let after = format!("{{{tag}}}:after");
    wait_until(
        "the master to serve again",
        Duration::from_secs(120),
        || masters[0].conn().cmd(&["SET", &after, "v"]).is_ok(),
    );
    let log = masters[0].log();
    assert!(log.contains(HOLDING_BACK), "{log}");
    assert!(log.contains("Lost-dataset fence lifted"), "{log}");
    signal(&replicas[0], "-CONT");

    wait_until(
        "the replica to refuse the master's dataset",
        Duration::from_secs(60),
        || {
            replicas[0]
                .repl_info("replica_last_sync_refusal")
                .is_some_and(|r| r.contains("restarted without the stream"))
        },
    );
    // A takeover, had one been asked for, is logged before the refusal is
    // recorded.
    let replica_log = replicas[0].log();
    assert!(
        !replica_log.contains("Taking over from master"),
        "the replica took over from a master that had served writes:\n{replica_log}"
    );
    assert!(masters[0].is_master() && !replicas[0].is_master());
    assert_eq!(
        masters[0].conn().cmd(&["GET", &after]),
        Resp::Bulk(b"v".to_vec())
    );
    let dbsize = replicas[0].conn().cmd(&["DBSIZE"]).int();
    assert_eq!(dbsize, before.len() as i64);
    ServedWithoutItsReplica {
        masters,
        replicas,
        before,
    }
}

/// A replica back long after its master, back empty, served again: offered
/// a dataset far smaller than its own from its own master under a new
/// replication id, it refuses it, says why (`replica_last_sync_refusal`),
/// keeps its keys, and does not take over, which would give up the writes the
/// master has acknowledged since. An operator who wants the master's
/// dataset turns the guard off, and the replica follows the master.
#[test]
fn a_replica_back_after_its_master_served_again_keeps_its_dataset_until_told() {
    let ServedWithoutItsReplica {
        masters, replicas, ..
    } = served_without_its_replica("cutoff");
    let dbsize = |n: &Node| n.conn().cmd(&["DBSIZE"]).int();
    let r = replicas[0]
        .conn()
        .cmd(&["CONFIG", "SET", "replica-full-sync-guard", "off"]);
    assert!(r.is_ok(), "{r:?}");
    wait_until("the replica to sync", Duration::from_secs(60), || {
        replicas[0].repl_info("master_link_status").as_deref() == Some("up")
            && dbsize(&replicas[0]) == dbsize(&masters[0])
    });
}

/// The same refusal, and an operator who wants the replica's dataset:
/// `CLUSTER FAILOVER TAKEOVER` on the replica (`REPLICAOF NO ONE` is refused
/// in cluster mode) makes it the master, with every key it held, and the old
/// master its replica.
#[test]
fn a_replica_that_refused_its_masters_dataset_can_be_made_master_with_takeover() {
    let ServedWithoutItsReplica {
        masters,
        replicas,
        before,
        ..
    } = served_without_its_replica("keepmine");
    let r = replicas[0].conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(r.is_ok(), "CLUSTER FAILOVER TAKEOVER: {r:?}");
    wait_until(
        "the old master to follow the replica",
        Duration::from_secs(60),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    assert_none_lost(&ports, &before, &[], &[&masters[0], &replicas[0]]);
}

/// Remove everything a node keeps on disk but its config and its log: its
/// AOF and snapshots.
fn remove_dataset_files(node: &Node) {
    for entry in std::fs::read_dir(&node.dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if name.ends_with(".conf") || name == "node.log" {
            continue;
        }
        if path.is_dir() {
            std::fs::remove_dir_all(&path).unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
    }
}

/// A master killed and back at once with nothing, but trusting what it has
/// (`appendonly yes`, its AOF gone), so not fenced: it offers its replica,
/// which was streaming from it a moment ago, a sync of nothing. The replica
/// refuses it and takes over (an election that does not wait for the master
/// to be failed), and completes the takeover: it serves the slots with every
/// key it held, and the old master follows it.
#[test]
fn a_replica_that_refuses_its_masters_empty_dataset_takes_over_with_its_keys() {
    let (mut masters, replicas, ranges) = form_with_replicas(3, &["--aof"]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "ratio");
    let before = written_before(&masters[0], &tag, 500);
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    masters[0].kill();
    remove_dataset_files(&masters[0]);
    masters[0].spawn();

    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(60),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    assert_none_lost(&ports, &before, &[], &[&masters[0], &replicas[0]]);
    let log = replicas[0].log();
    assert!(
        log.contains("Taking over from master"),
        "the takeover was not one asked for by a refused sync:\n{log}"
    );
    assert!(!log.contains("local keys before loading"), "{log}");
}

/// A whole shard killed: its master with no persistence, its replica with
/// an AOF. The master comes back first, empty, holds its fence while the
/// replica is down, then serves, and takes a write. The replica comes back
/// from its AOF, which says nothing of where it stood in the master's
/// stream: it still knows its dataset is that master's (the one its
/// `nodes.conf` names), refuses a dataset far smaller than its own, says
/// why, and keeps every key.
#[test]
fn a_replica_back_from_its_aof_keeps_its_dataset_from_a_master_that_lost_its_own() {
    let aof = ["--aof", "--appendfsync", "always"];
    let (mut masters, mut replicas, ranges) = form_with_replicas(3, &aof);
    let tag = key_in(ranges[0].0..=ranges[0].1, "aofback");
    let before = written_before(&masters[0], &tag, 2000);
    replicas[0].kill();
    masters[0].kill();
    // The master runs on without persistence from here.
    masters[0].extra.retain(|a| !aof.contains(&a.as_str()));
    remove_dataset_files(&masters[0]);
    masters[0].spawn();
    let after = format!("{{{tag}}}:after");
    wait_until(
        "the master to serve again",
        Duration::from_secs(120),
        || masters[0].conn().cmd(&["SET", &after, "v"]).is_ok(),
    );
    let log = masters[0].log();
    assert!(log.contains("came back without its dataset"), "{log}");
    assert!(log.contains("Lost-dataset fence lifted"), "{log}");

    replicas[0].spawn();
    wait_until(
        "the replica to refuse the master's dataset",
        Duration::from_secs(60),
        || {
            replicas[0]
                .repl_info("replica_last_sync_refusal")
                .is_some_and(|r| r.contains("restarted without the stream"))
        },
    );
    let log = replicas[0].log();
    assert!(!log.contains("local keys before loading"), "{log}");
    assert!(!log.contains("Taking over from master"), "{log}");
    assert_eq!(
        replicas[0].conn().cmd(&["DBSIZE"]).int(),
        before.len() as i64
    );
}

/// What a fenced master logs while it holds for a failed replica, every
/// live one having answered that it holds nothing.
const HOLDING_FOR_FAILED: &str = "Every live replica of this master holds nothing";

/// A master with two replicas: one holds the data, the other comes back
/// empty. The master is killed and back empty while the loaded replica,
/// having won the automatic election, is held (fifteen seconds), during
/// which it answers nobody and is failed. The empty replica
/// answers that it holds nothing: the master holds its fence for the failed
/// one all the same, until that one's promotion is heard of, and every
/// acknowledged write is kept.
#[test]
fn an_empty_replica_does_not_lift_the_fence_while_the_loaded_one_is_held() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut masters, replicas, ranges) =
        form_with_replicas_env(3, &[], &[(PROMOTION_DELAY, "15000")]);
    let mut empty = add_replica(&masters, &masters[0]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "twofence");
    let before = written_before(&masters[0], &tag, 2000);
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .chain(std::iter::once(&empty))
        .map(|n| n.port)
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicBool::new(true));
    let held = Arc::new(AtomicBool::new(false));
    let writer = acknowledged_writer(&stop, &hold, &held, ports.clone(), &tag);
    wait_until("the writer to hold", Duration::from_secs(10), || {
        held.load(Ordering::SeqCst)
    });

    // The second replica goes first: the loaded one is left to win.
    empty.kill();
    masters[0].kill();
    hold.store(false, Ordering::SeqCst);
    wait_for_log(&replicas[0], PROMOTION_HELD, Duration::from_secs(30));
    masters[0].spawn();
    // Back with nothing (its snapshot, if it saved one, removed), it
    // answers the master so.
    remove_dataset_files(&empty);
    empty.spawn();

    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(90),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    std::thread::sleep(Duration::from_secs(2));
    stop.store(true, Ordering::Relaxed);
    let during = writer.join().unwrap();
    assert_none_lost(
        &ports,
        &before,
        &during,
        &[&masters[0], &replicas[0], &empty],
    );
    let master_log = masters[0].log();
    assert!(
        master_log.contains(HOLDING_FOR_FAILED),
        "the window did not open: the empty replica never answered while the other was \
         failed\n{master_log}"
    );
}

/// A replica restarted empty takes a full sync with a search index to
/// rebuild; its master is killed as the rebuild begins, after the dataset
/// is in place and before the replica has streamed. While the index is
/// rebuilt (it answers `LOADING` meanwhile) a promotion is refused; then the
/// replica holds the master's whole snapshot, and `CLUSTER FAILOVER
/// TAKEOVER` makes it the master, with every key of it.
#[test]
fn a_replica_whose_master_died_right_after_its_full_sync_can_take_over_with_takeover() {
    let (mut masters, mut replicas, ranges) = form_with_replicas(3, &[]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "swapped");
    let prefix = format!("{{{tag}}}:doc:");
    let docs = 100_000usize;
    let mut c = masters[0].conn();
    // The index first: documents are indexed as they are written, and
    // FT.CREATE has nothing to backfill.
    let r = c.cmd(&[
        "FT.CREATE",
        "docs",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        &prefix,
        "SCHEMA",
        "body",
        "TEXT",
    ]);
    assert!(r.is_ok(), "FT.CREATE: {r:?}");
    let keys: Vec<String> = (0..docs).map(|i| format!("{prefix}{i}")).collect();
    for chunk in keys.chunks(500) {
        let sets: Vec<Vec<&str>> = chunk
            .iter()
            .map(|k| {
                vec![
                    "HSET",
                    k.as_str(),
                    "body",
                    "the quick brown fox jumps over the lazy dog again",
                ]
            })
            .collect();
        assert!(
            c.pipeline(&sets)
                .iter()
                .all(|r| !matches!(r, Resp::Error(_)))
        );
    }
    wait_until(
        "the replica to have every document",
        Duration::from_secs(120),
        || c.cmd(&["WAIT", "1", "5000"]).int() == 1,
    );

    let synced = |n: &Node| n.log().matches("Entering command stream").count();
    replicas[0].kill();
    let streamed_before = synced(&replicas[0]);
    replicas[0].spawn();
    wait_for_log(
        &replicas[0],
        "search index(es) from the synced dataset",
        Duration::from_secs(60),
    );
    masters[0].kill();
    assert_eq!(
        synced(&replicas[0]),
        streamed_before,
        "the window did not open: the replica streamed before its master was killed"
    );

    let r = replicas[0].conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(
        r.err()
            .is_some_and(|e| e.contains("rebuilding its search indexes")),
        "a promotion while the indexes were rebuilt: {r:?}"
    );
    wait_for_log(
        &replicas[0],
        "Search indexes rebuilt after the full sync",
        Duration::from_secs(120),
    );
    let r = replicas[0].conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(r.is_ok(), "CLUSTER FAILOVER TAKEOVER: {r:?}");
    wait_until(
        "the replica to be a master",
        Duration::from_secs(30),
        || replicas[0].is_master(),
    );
    wait_until(
        "the replica to serve every key of the snapshot",
        Duration::from_secs(30),
        || replicas[0].conn().cmd(&["DBSIZE"]).int() == docs as i64,
    );
}

/// A replica down while most of its keys expire on its master. Back from
/// its AOF, it loads them all, those past their time too; the master holds
/// the rest. The replica counts only its keys that have not expired against
/// the master's, so it is not refused for those, and follows the master.
#[test]
fn a_replica_whose_keys_expired_while_it_was_down_follows_its_master() {
    let aof = ["--aof", "--appendfsync", "always"];
    let (masters, mut replicas, ranges) = form_with_replicas(3, &aof);
    let tag = key_in(ranges[0].0..=ranges[0].1, "expired");
    let kept = written_before(&masters[0], &tag, 100);
    let mut c = masters[0].conn();
    let short: Vec<String> = (0..1000).map(|i| format!("{{{tag}}}:s{i}")).collect();
    for chunk in short.chunks(500) {
        let sets: Vec<Vec<&str>> = chunk
            .iter()
            .map(|k| vec!["SET", k.as_str(), "v", "PX", "3000"])
            .collect();
        assert!(c.pipeline(&sets).iter().all(Resp::is_ok));
    }
    assert_eq!(c.cmd(&["WAIT", "1", "5000"]).int(), 1);
    replicas[0].kill();
    wait_until(
        "the short-lived keys to expire on the master",
        Duration::from_secs(60),
        || masters[0].conn().cmd(&["DBSIZE"]).int() == kept.len() as i64,
    );
    replicas[0].spawn();
    wait_until(
        "the replica to follow its master",
        Duration::from_secs(60),
        || replicas[0].repl_info("master_link_status").as_deref() == Some("up"),
    );
    let log = replicas[0].log();
    assert!(!log.contains("FULL RESYNC REFUSED"), "{log}");
    assert!(!log.contains("Taking over from master"), "{log}");
    assert!(masters[0].is_master() && !replicas[0].is_master());
}

/// A master killed and back empty inside the node timeout, nothing failed:
/// its loaded replica is told `+LOSTDATA` and takes over, its election slow
/// (votes four seconds late). Meanwhile another replica, back empty,
/// answers that it holds nothing from an address the master knows no node
/// at: a replica outside the cluster's node table (here one that follows
/// the master with `replicaof`, as one announced at another address, or
/// one not yet in the master's nodes.conf, would be). The master holds its
/// fence for the replica it told that has not answered so, and every
/// acknowledged write is kept.
#[test]
fn an_empty_answer_from_an_unknown_address_does_not_lift_the_fence_during_a_takeover() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut masters, replicas, ranges) =
        form_with_replicas_env(3, &[], &[("KIVIDB_TEST_VOTE_DELAY_MS", "4000")]);
    let dir = tempfile::tempdir().unwrap();
    let master_port = masters[0].port.to_string();
    let mut spawn = |port: u16| {
        Command::new(env!("CARGO_BIN_EXE_kividb"))
            .current_dir(dir.path())
            .args([
                "--bind",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--io-model",
                "tokio",
                "--threads",
                "2",
                "--replicaof",
                "127.0.0.1",
                &master_port,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("could not start kividb")
    };
    let (mut outside, port) = common::start_verified(&mut spawn);
    let link_up = |port: u16| {
        info_field(
            &Conn::connect(port).cmd(&["INFO", "replication"]).text(),
            "master_link_status",
        )
        .as_deref()
            == Some("up")
    };
    wait_until("it to sync", Duration::from_secs(20), || link_up(port));
    let tag = key_in(ranges[0].0..=ranges[0].1, "unknownaddr");
    // Acknowledged by both replicas (`written_before` waits for one).
    let before: Vec<String> = (0..2000).map(|i| format!("{{{tag}}}:b{i}")).collect();
    let mut c = masters[0].conn();
    for chunk in before.chunks(500) {
        let sets: Vec<Vec<&str>> = chunk.iter().map(|k| vec!["SET", k.as_str(), "v"]).collect();
        assert!(c.pipeline(&sets).iter().all(Resp::is_ok));
    }
    assert_eq!(c.cmd(&["WAIT", "2", "5000"]).int(), 2);
    let ports: Vec<u16> = masters
        .iter()
        .chain(replicas.iter())
        .map(|n| n.port)
        .collect();
    let stop = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicBool::new(true));
    let held = Arc::new(AtomicBool::new(false));
    let writer = acknowledged_writer(&stop, &hold, &held, ports.clone(), &tag);
    wait_until("the writer to hold", Duration::from_secs(10), || {
        held.load(Ordering::SeqCst)
    });

    let _ = outside.kill();
    let _ = outside.wait();
    masters[0].kill();
    masters[0].spawn();
    // Back with nothing: whatever it saved is removed.
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path).unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
    }
    let (mut outside, _, _) = common::restart_verified(&mut spawn, port);
    hold.store(false, Ordering::SeqCst);

    wait_until(
        "the old master to follow its replica",
        Duration::from_secs(90),
        || replicas[0].is_master() && !masters[0].is_master(),
    );
    std::thread::sleep(Duration::from_secs(2));
    stop.store(true, Ordering::Relaxed);
    let during = writer.join().unwrap();
    let _ = outside.kill();
    let _ = outside.wait();
    let log = masters[0].log();
    assert!(
        log.contains("came back without its dataset"),
        "the master was not fenced:\n{log}"
    );
    assert!(
        log.contains("holds nothing of this master's lost dataset")
            || log.contains("has not answered that it holds nothing")
            || log.contains("Lost-dataset fence lifted: its replicas hold nothing"),
        "the window did not open: the empty replica never answered:\n{log}"
    );
    assert!(
        !log.contains("Lost-dataset fence lifted: its replicas hold nothing"),
        "the empty replica's answer lifted the fence while the other took over:\n{log}"
    );
    assert_none_lost(&ports, &before, &during, &[&masters[0], &replicas[0]]);
}

/// A replica whose full sync dropped its dataset and did not load the
/// master's (a test failpoint), its master then gone: it refuses every
/// promotion, `CLUSTER FAILOVER TAKEOVER` included, until an operator turns
/// the guard off, accepting that what it held is gone; then `TAKEOVER`
/// makes it the master.
#[test]
fn takeover_with_the_guard_off_promotes_a_replica_whose_load_did_not_complete() {
    let aof = ["--aof", "--appendfsync", "always"];
    let (mut masters, mut replicas, ranges) =
        form_with_replicas_env(3, &aof, &[("KIVIDB_TEST_FAILPOINTS", "full-sync-load")]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "partial");
    written_before(&masters[0], &tag, 500);
    replicas[0].kill();
    // A dataset the replica does not hold: a full sync, not a continuation.
    assert!(
        masters[0]
            .conn()
            .cmd(&["SET", &format!("{{{tag}}}:more"), "v"])
            .is_ok()
    );
    replicas[0].spawn();
    wait_for_log(
        &replicas[0],
        "test failpoint full-sync-load",
        Duration::from_secs(60),
    );
    masters[0].kill();

    let r = replicas[0].conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(
        r.err()
            .is_some_and(|e| e.contains("has not finished loading its last full sync")),
        "{r:?}"
    );
    let r = replicas[0]
        .conn()
        .cmd(&["CONFIG", "SET", "replica-full-sync-guard", "off"]);
    assert!(r.is_ok(), "{r:?}");
    let r = replicas[0].conn().cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]);
    assert!(r.is_ok(), "CLUSTER FAILOVER TAKEOVER: {r:?}");
    wait_until(
        "the replica to be a master",
        Duration::from_secs(30),
        || replicas[0].is_master(),
    );
}

/// A whole cluster with no persistence killed outright and started again:
/// every node is empty, so nobody holds anything to protect. Each master
/// asks its replica, hears that it has nothing, and serves; nobody fails
/// over.
#[test]
fn a_cluster_killed_whole_without_persistence_serves_again_without_failovers() {
    let (mut masters, mut replicas, ranges) = form_with_replicas(3, &[]);
    for node in masters.iter_mut().chain(replicas.iter_mut()) {
        node.kill();
    }
    // The replicas first: they are the ones that could take over.
    for node in replicas.iter_mut().chain(masters.iter_mut()) {
        node.spawn();
    }
    let all: Vec<&Node> = masters.iter().chain(replicas.iter()).collect();
    wait_cluster_ok(&all, 6);
    for (master, range) in masters.iter().zip(&ranges) {
        let key = key_in(range.0..=range.1, "cold");
        let mut c = master.conn();
        wait_until("the master to take writes", Duration::from_secs(20), || {
            c.cmd(&["SET", &key, "v"]).is_ok()
        });
    }
    for master in &masters {
        assert!(master.is_master(), "{}", master.log());
    }
    for replica in &replicas {
        assert!(!replica.is_master(), "{}", replica.log());
        let log = replica.log();
        assert!(!log.to_lowercase().contains("starting election"), "{log}");
    }
}

/// A master back empty whose replica is gone too: there is nothing anyone
/// could take over with. The master serves nothing at first, and its slots
/// once the replica is seen to be down, and has been for
/// `max(30 s, 6 node timeouts)`.
#[test]
fn a_master_back_empty_without_its_replica_serves_once_the_replica_is_down() {
    let (mut masters, mut replicas, ranges) = form_with_replicas(3, &[]);
    let key = key_in(ranges[0].0..=ranges[0].1, "alone");
    replicas[0].kill();
    masters[0].kill();
    masters[0].spawn();
    let first = masters[0].conn().cmd(&["SET", &key, "v"]);
    assert!(
        first.err().is_some_and(|e| e.starts_with("CLUSTERDOWN")),
        "{first:?}"
    );
    wait_until("the master to serve again", Duration::from_secs(90), || {
        masters[0].conn().cmd(&["SET", &key, "v"]).is_ok()
    });
    assert!(masters[0].is_master());
    // And answers searches, from what it has.
    let mut c = masters[0].conn();
    let r = c.cmd(&["FT.CREATE", "docs", "ON", "HASH", "SCHEMA", "n", "NUMERIC"]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(count_of(&masters[0]), Some(Ok(0)));
    let log = masters[0].log();
    assert!(log.contains("came back without its dataset"), "{log}");
}

/// With the AOF on, a master killed outright and back inside the node
/// timeout carries on as before: it has its dataset, serves once the others
/// have answered it, and nobody takes over.
#[test]
fn a_master_restarted_with_its_aof_carries_on_as_before() {
    let (mut masters, replicas, ranges) = form_with_replicas(3, &["--aof"]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "aof");
    let keys: Vec<String> = (0..500).map(|i| format!("{{{tag}}}:k{i}")).collect();
    {
        let mut c = masters[0].conn();
        let sets: Vec<Vec<&str>> = keys.iter().map(|k| vec!["SET", k.as_str(), "v"]).collect();
        assert!(c.pipeline(&sets).iter().all(Resp::is_ok));
        assert_eq!(c.cmd(&["WAIT", "1", "5000"]).int(), 1);
    }
    masters[0].kill();
    masters[0].spawn();
    let mut c = masters[0].conn();
    assert_eq!(cmd_when_serving(&mut c, &["GET", &keys[0]]).text(), "v");
    assert!(c.cmd(&["SET", &keys[0], "v"]).is_ok());
    let ports: Vec<u16> = masters.iter().map(|n| n.port).collect();
    assert!(missing_keys(&ports, &keys).is_empty());
    wait_until(
        "the replica to follow it again",
        Duration::from_secs(30),
        || replicas[0].repl_info("master_link_status").as_deref() == Some("up"),
    );
    assert!(masters[0].is_master() && !replicas[0].is_master());
    let log = masters[0].log();
    assert!(!log.contains("came back without its dataset"), "{log}");
}

/// A master stopped cleanly (SIGTERM, its final snapshot written) with no
/// AOF has its whole dataset when it starts again: it is not taken for one
/// that lost it.
#[cfg(unix)]
#[test]
fn a_master_stopped_cleanly_without_an_aof_carries_on_as_before() {
    let (mut masters, replicas, ranges) = form_with_replicas(3, &[]);
    let tag = key_in(ranges[0].0..=ranges[0].1, "clean");
    let keys: Vec<String> = (0..500).map(|i| format!("{{{tag}}}:k{i}")).collect();
    {
        let mut c = masters[0].conn();
        let sets: Vec<Vec<&str>> = keys.iter().map(|k| vec!["SET", k.as_str(), "v"]).collect();
        assert!(c.pipeline(&sets).iter().all(Resp::is_ok));
        assert_eq!(c.cmd(&["WAIT", "1", "5000"]).int(), 1);
    }
    let mut child = masters[0].child.take().unwrap();
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
    }
    let _ = child.wait();
    masters[0].spawn();
    let mut c = masters[0].conn();
    assert_eq!(cmd_when_serving(&mut c, &["GET", &keys[0]]).text(), "v");
    assert!(c.cmd(&["SET", &keys[0], "v"]).is_ok());
    let ports: Vec<u16> = masters.iter().map(|n| n.port).collect();
    assert!(missing_keys(&ports, &keys).is_empty());
    wait_until(
        "the replica to follow it again",
        Duration::from_secs(30),
        || replicas[0].repl_info("master_link_status").as_deref() == Some("up"),
    );
    assert!(masters[0].is_master() && !replicas[0].is_master());
    let log = masters[0].log();
    assert!(!log.contains("came back without its dataset"), "{log}");
}

/// A key that is not text in a slot an atomic migration moves. The
/// destination's `RESTORE` refused it, and the import failed and tried again
/// until it was canceled. It moves now, whole, as any key does.
#[test]
fn a_slot_migration_moves_a_key_that_is_not_text() {
    // A key that is not text, in a slot the first node owns (0..=8191).
    let key: Vec<u8> = (0u32..)
        .map(|i| {
            let mut k = b"bin:\xff".to_vec();
            k.extend_from_slice(&i.to_be_bytes());
            k
        })
        .find(|k| kividb::cluster::key_hash_slot(k) < 8192)
        .unwrap();
    let slot = kividb::cluster::key_hash_slot(&key).to_string();
    let mut rdb = b"REDIS0011\xfe\x00\x00".to_vec();
    rdb.push(key.len() as u8);
    rdb.extend_from_slice(&key);
    rdb.extend_from_slice(b"\x05value\xff");
    rdb.extend_from_slice(&[0u8; 8]);
    let seed = tempfile::tempdir().unwrap().keep().join("seed.rdb");
    std::fs::write(&seed, rdb).unwrap();
    let preload = format!("rdb:{}", seed.display());

    let src = Node::start(&["--preload-file", &preload]);
    let dst = Node::start(&[]);
    let (nodes, _) = form_cluster_of(vec![src, dst]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    assert_eq!(src.conn().cmd(&["DBSIZE"]).int(), 1, "{}", src.log());

    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &slot, &slot])
        .text();
    let status = || {
        dst.conn()
            .cmd(&["CLUSTER", "MIGRATION", "STATUS", "ID", &task_id])
            .array()[0]
            .clone()
    };
    wait_until("the import to complete", Duration::from_secs(60), || {
        task_field(&status(), "state").text() == "completed"
    });

    // At the destination, whole, in its slot; gone from the source.
    let mut d = dst.conn();
    assert_eq!(d.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 1);
    assert_eq!(d.cmd_bytes(&[b"GET", &key]), Resp::Bulk(b"value".to_vec()));
    // The source deletes a moved slot's keys after the import completes,
    // in the background.
    wait_until(
        "the source to delete the moved key",
        Duration::from_secs(30),
        || src.conn().cmd(&["DBSIZE"]).int() == 0,
    );
}

/// A key that is not text, and one with characters of the hash-field
/// escape's block (U+F780..U+F7FF) in it, found by FT.SEARCH and loaded as
/// `@__key` by FT.AGGREGATE on whichever master is asked: the coordinator
/// gives back the key's bytes, from its own shard and from the others. It
/// decoded the other masters' FT.SEARCH replies lossily (U+FFFD for the
/// first key, and other bytes for the second) (#437).
#[test]
fn cluster_searches_give_back_keys_of_any_bytes() {
    let (nodes, ranges) = form_cluster(2);
    let owner = |key: &[u8]| {
        let slot = kividb::cluster::key_hash_slot(key);
        ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap()
    };
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "docs",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "f",
        "TEXT",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let raw: &[u8] = b"doc:\xff\xfe";
    let pua = "doc:k\u{F7C3}\u{F7A9}".as_bytes().to_vec();
    // A few of each, so that both masters hold some.
    let mut want: Vec<Vec<u8>> = Vec::new();
    for i in 0..8u8 {
        for base in [raw, pua.as_slice()] {
            let mut key = base.to_vec();
            key.push(b'0' + i);
            let r = nodes[owner(&key)]
                .conn()
                .cmd_bytes(&[b"HSET", &key, b"f", b"hello"]);
            assert!(matches!(r, Resp::Int(1)), "{r:?}");
            want.push(key);
        }
    }
    want.sort();
    let on_first = want.iter().filter(|k| owner(k) == 0).count();
    assert!(on_first > 0 && on_first < want.len(), "{on_first}");

    for node in &nodes {
        let mut c = node.conn();
        let page = c.cmd(&[
            "FT.SEARCH",
            "docs",
            "hello",
            "NOCONTENT",
            "LIMIT",
            "0",
            "100",
        ]);
        assert_eq!(page.array()[0].int(), want.len() as i64, "{page:?}");
        let mut found: Vec<Vec<u8>> = page.array()[1..]
            .iter()
            .map(|r| match r {
                Resp::Bulk(b) => b.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        found.sort();
        assert_eq!(found, want, "FT.SEARCH on port {}", node.port);

        let rows = c.cmd(&["FT.AGGREGATE", "docs", "hello", "LOAD", "1", "@__key"]);
        let mut keys: Vec<Vec<u8>> = rows.array()[1..]
            .iter()
            .filter_map(|row| {
                let cells = row.array();
                let at = cells
                    .iter()
                    .position(|c| *c == Resp::Bulk(b"__key".to_vec()))?;
                match &cells[at + 1] {
                    Resp::Bulk(b) => Some(b.clone()),
                    other => panic!("{other:?}"),
                }
            })
            .collect();
        keys.sort();
        assert_eq!(keys, want, "FT.AGGREGATE on port {}", node.port);
    }
}

/// `CONFIG SET` changes `cluster-announce-ip`, `-port`, `-bus-port` and
/// `cluster-require-full-coverage` while the node runs, as Redis 8 allows:
/// testcontainers-style harnesses learn a node's address only once it runs
/// (#391). `CONFIG GET` and `CONFIG REWRITE` give the value set, the node's
/// own address follows, and nodes.conf is saved with it.
/// `cluster-node-timeout` stays fixed at startup, and says so.
#[test]
fn announce_settings_and_full_coverage_change_at_runtime() {
    let node = Node::start(&[]);
    let mut c = node.conn();
    let get = |c: &mut Conn, name: &str| c.cmd(&["CONFIG", "GET", name]).array()[1].text();
    for (name, value) in [
        ("cluster-announce-ip", "172.17.0.9"),
        ("cluster-announce-port", "6379"),
        ("cluster-announce-bus-port", "16379"),
        ("cluster-require-full-coverage", "no"),
    ] {
        let r = c.cmd(&["CONFIG", "SET", name, value]);
        assert!(r.is_ok(), "CONFIG SET {name} {value}: {r:?}");
        assert_eq!(get(&mut c, name), value);
    }
    assert_eq!(
        node.my_row()[1].split(',').next().unwrap(),
        "172.17.0.9:6379@16379"
    );
    let saved = std::fs::read_to_string(node.dir.join("nodes.conf")).unwrap();
    assert!(
        saved
            .lines()
            .any(|l| l.contains("myself") && l.contains("172.17.0.9:6379@16379")),
        "{saved}"
    );
    assert!(c.cmd(&["CONFIG", "REWRITE"]).is_ok());
    let conf = std::fs::read_to_string(node.dir.join("kividb.conf")).unwrap();
    for line in [
        "cluster-announce-ip 172.17.0.9",
        "cluster-announce-port 6379",
        "cluster-announce-bus-port 16379",
        "cluster-require-full-coverage no",
    ] {
        assert!(conf.lines().any(|l| l == line), "no '{line}' in:\n{conf}");
    }
    // Unset again: an empty address is not left at the one set before.
    assert!(c.cmd(&["CONFIG", "SET", "cluster-announce-ip", ""]).is_ok());
    assert_eq!(get(&mut c, "cluster-announce-ip"), "");
    assert!(c.cmd(&["CONFIG", "REWRITE"]).is_ok());
    let conf = std::fs::read_to_string(node.dir.join("kividb.conf")).unwrap();
    assert!(!conf.contains("cluster-announce-ip"), "{conf}");

    // Refused as Redis refuses them.
    let long = "x".repeat(46);
    for (name, value, why) in [
        (
            "cluster-announce-ip",
            "a_b",
            "Hostnames may only contain alphanumeric characters, hyphens or dots",
        ),
        (
            "cluster-announce-ip",
            long.as_str(),
            "Hostnames for cluster-announce-ip must be less than 46 characters",
        ),
        (
            "cluster-announce-port",
            "70000",
            "argument must be between 0 and 65535 inclusive",
        ),
        (
            "cluster-announce-bus-port",
            "abc",
            "argument couldn't be parsed into an integer",
        ),
        (
            "cluster-require-full-coverage",
            "maybe",
            "argument must be 'yes' or 'no'",
        ),
    ] {
        let r = c.cmd(&["CONFIG", "SET", name, value]);
        assert_eq!(
            r.err(),
            Some(
                format!("ERR CONFIG SET failed (possibly related to argument '{name}') - {why}")
                    .as_str()
            ),
            "CONFIG SET {name} {value}"
        );
    }

    let timeout = NODE_TIMEOUT_MS.to_string();
    assert!(
        c.cmd(&["CONFIG", "SET", "cluster-node-timeout", &timeout])
            .is_ok()
    );
    let r = c.cmd(&["CONFIG", "SET", "cluster-node-timeout", "6000"]);
    let err = r.err().unwrap_or_else(|| panic!("{r:?}"));
    assert!(err.contains("only at startup"), "{err}");
    assert_eq!(get(&mut c, "cluster-node-timeout"), timeout);
}

/// A node's address changed with `CONFIG SET` reaches its peers from its
/// own heartbeats, and the cluster goes on with it (#391).
#[test]
fn peers_learn_an_announce_address_changed_at_runtime() {
    let (nodes, _) = form_cluster(3);
    let id = nodes[1].id();
    let row_of = |node: &Node| {
        let text = node.conn().cmd(&["CLUSTER", "NODES"]).text();
        text.lines()
            .find(|l| l.starts_with(&id))
            .unwrap_or_else(|| panic!("no row for {id} in:\n{text}"))
            .split(' ')
            .nth(1)
            .and_then(|address| address.split(',').next())
            .unwrap()
            .to_string()
    };
    let port = nodes[1].port;
    let original = format!("127.0.0.1:{port}@{}", port + 10_000);
    assert_eq!(row_of(&nodes[0]), original);

    // An address nobody listens on: the peers still take it from node 1.
    let mut c = nodes[1].conn();
    assert!(
        c.cmd(&["CONFIG", "SET", "cluster-announce-port", "1"])
            .is_ok()
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "cluster-announce-bus-port", "2"])
            .is_ok()
    );
    wait_until(
        "the peers to learn node 1's new address",
        Duration::from_secs(15),
        || {
            [&nodes[0], &nodes[2]]
                .iter()
                .all(|n| row_of(n) == "127.0.0.1:1@2")
        },
    );

    // And back: the cluster is whole again.
    assert!(
        c.cmd(&["CONFIG", "SET", "cluster-announce-port", "0"])
            .is_ok()
    );
    assert!(
        c.cmd(&["CONFIG", "SET", "cluster-announce-bus-port", "0"])
            .is_ok()
    );
    wait_until(
        "the peers to learn node 1's own address again",
        Duration::from_secs(15),
        || [&nodes[0], &nodes[2]].iter().all(|n| row_of(n) == original),
    );
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
}

// ── Keys of a slot (#294) ────────────────────────────────────────────────────

/// The slot of `key` as a cluster sees it: of its hash tag, if it has one.
fn tagged_slot_of(key: &str) -> u16 {
    let tag = key.find('{').and_then(|open| {
        let rest = &key[open + 1..];
        rest.find('}')
            .filter(|&len| len > 0)
            .map(|len| &rest[..len])
    });
    slot_of(tag.unwrap_or(key))
}

/// Every key the node is expected to hold, by slot.
type KeysBySlot = std::collections::BTreeMap<u16, std::collections::BTreeSet<String>>;

/// Writes keys of every kind on `c`, some of them under hash tags (a slot
/// with many keys), some with a time to live, and returns them by slot.
/// `DEBUG POPULATE` writes `key:0` to `key:{populate - 1}`.
fn fill_slots(c: &mut Conn, populate: usize) -> KeysBySlot {
    let mut keys: Vec<String> = (0..populate).map(|i| format!("key:{i}")).collect();
    assert!(c.cmd(&["DEBUG", "POPULATE", &populate.to_string()]).is_ok());
    let mut writes: Vec<Vec<String>> = Vec::new();
    for i in 0..300 {
        let key = format!("{{busy}}:{i}");
        writes.push(vec![
            "SET".into(),
            key.clone(),
            "v".into(),
            "EX".into(),
            "100000".into(),
        ]);
        keys.push(key);
    }
    for i in 0..200 {
        let (h, l, z, s) = (
            format!("h:{i}"),
            format!("{{list}}:{i}"),
            format!("z:{i}"),
            format!("s:{{{i}}}"),
        );
        writes.push(vec!["HSET".into(), h.clone(), "f".into(), "v".into()]);
        writes.push(vec!["RPUSH".into(), l.clone(), "a".into(), "b".into()]);
        writes.push(vec!["ZADD".into(), z.clone(), "1".into(), "m".into()]);
        writes.push(vec!["SADD".into(), s.clone(), "m".into()]);
        keys.extend([h, l, z, s]);
    }
    for chunk in writes.chunks(500) {
        let chunk: Vec<Vec<&str>> = chunk
            .iter()
            .map(|w| w.iter().map(String::as_str).collect())
            .collect();
        for reply in c.pipeline(&chunk) {
            assert!(reply.err().is_none(), "{reply:?}");
        }
    }
    let mut by_slot = KeysBySlot::new();
    for key in keys {
        by_slot.entry(tagged_slot_of(&key)).or_default().insert(key);
    }
    by_slot
}

/// `commands` sent in pipelines of a thousand, their replies in order.
fn pipelined(c: &mut Conn, commands: &[Vec<String>]) -> Vec<Resp> {
    let mut replies = Vec::with_capacity(commands.len());
    for chunk in commands.chunks(1000) {
        let chunk: Vec<Vec<&str>> = chunk
            .iter()
            .map(|args| args.iter().map(String::as_str).collect())
            .collect();
        replies.extend(c.pipeline(&chunk));
    }
    replies
}

/// `COUNTKEYSINSLOT` and `GETKEYSINSLOT` give exactly the keys of `want` for
/// every slot, every key is found by a read, and there are no others.
fn assert_slots_hold(c: &mut Conn, want: &KeysBySlot, what: &str) {
    let total: usize = want.values().map(|k| k.len()).sum();
    assert_eq!(c.cmd(&["DBSIZE"]).int(), total as i64, "{what}: DBSIZE");
    let counts = pipelined(
        c,
        &(0..16384u16)
            .map(|s| vec!["CLUSTER".into(), "COUNTKEYSINSLOT".into(), s.to_string()])
            .collect::<Vec<_>>(),
    );
    for (slot, count) in counts.iter().enumerate() {
        let expected = want.get(&(slot as u16)).map_or(0, |k| k.len());
        assert_eq!(
            count.int(),
            expected as i64,
            "{what}: COUNTKEYSINSLOT {slot}"
        );
    }
    let lists = pipelined(
        c,
        &want
            .keys()
            .map(|s| {
                vec![
                    "CLUSTER".into(),
                    "GETKEYSINSLOT".into(),
                    s.to_string(),
                    "100000".into(),
                ]
            })
            .collect::<Vec<_>>(),
    );
    for ((slot, keys), got) in want.iter().zip(&lists) {
        let got: std::collections::BTreeSet<String> = got.array().iter().map(Resp::text).collect();
        assert_eq!(&got, keys, "{what}: GETKEYSINSLOT {slot}");
    }
    // Found by key, too: each where a read looks for it.
    let all: Vec<&String> = want.values().flatten().collect();
    let found = pipelined(
        c,
        &all.iter()
            .map(|k| vec!["EXISTS".into(), k.to_string()])
            .collect::<Vec<_>>(),
    );
    for (key, found) in all.iter().zip(&found) {
        assert_eq!(found.int(), 1, "{what}: EXISTS {key}");
    }
}

/// `CLUSTER COUNTKEYSINSLOT` and `GETKEYSINSLOT` look at the one store
/// shard that holds a slot's keys, not at every key of the node (#294:
/// `redis-cli --cluster reshard` asks for each batch of keys it moves, and
/// on a node of millions of keys each call took a third of a second). For
/// that a cluster node places each key in the shard of its slot. This holds
/// the counts and lists to every key, for keys written, deleted, loaded
/// from a snapshot (the node's own, and one written by a server not in
/// cluster mode), from the AOF, and sent to a replica in a full sync.
#[test]
fn keys_in_slot_are_found_wherever_they_came_from() {
    let (mut nodes, _) = form_cluster(1);
    // A cluster node places keys by slot: what the rest of this checks.
    let log = nodes[0].log();
    assert!(log.contains("Keys placed by : cluster slot"), "{log}");
    let mut want = {
        let mut c = nodes[0].conn();
        let mut want = fill_slots(&mut c, 20_000);
        assert_slots_hold(&mut c, &want, "written");

        // Deleted: from the counts and the lists as well.
        for i in (0..20_000).step_by(7) {
            let key = format!("key:{i}");
            assert_eq!(c.cmd(&["DEL", &key]).int(), 1);
            let slot = tagged_slot_of(&key);
            let keys = want.get_mut(&slot).unwrap();
            keys.remove(&key);
            if keys.is_empty() {
                want.remove(&slot);
            }
        }
        assert_slots_hold(&mut c, &want, "after deletes");
        assert!(c.cmd(&["SAVE"]).is_ok());
        want
    };

    // The node's own snapshot.
    nodes[0].restart();
    wait_cluster_ok(&[&nodes[0]], 1);
    assert_slots_hold(&mut nodes[0].conn(), &want, "loaded from the snapshot");

    // A replica's full sync.
    let replica = add_replica(&nodes, &nodes[0]);
    let mut r = replica.conn();
    assert!(r.cmd(&["READONLY"]).is_ok());
    wait_until(
        "the replica to have every key",
        Duration::from_secs(20),
        || r.cmd(&["DBSIZE"]).int() == nodes[0].conn().cmd(&["DBSIZE"]).int(),
    );
    assert_slots_hold(&mut r, &want, "on the replica");
    drop(r);
    drop(replica);

    // The AOF: the snapshot it starts from, and the writes in it after.
    {
        let mut c = nodes[0].conn();
        assert!(c.cmd(&["CONFIG", "SET", "appendonly", "yes"]).is_ok());
        assert!(c.cmd(&["CONFIG", "REWRITE"]).is_ok());
        // Done once a rewrite has finished: this process had none before
        // (`aof_last_rewrite_time_ms:-1`), so `aof_rewrite_in_progress:0`
        // alone could be read before the one asked for had begun.
        wait_until("the AOF's first rewrite", Duration::from_secs(20), || {
            let info = c.cmd(&["INFO", "persistence"]).text();
            info.contains("aof_rewrite_in_progress:0")
                && !info.contains("aof_last_rewrite_time_ms:-1")
                && info.contains("aof_last_bgrewrite_status:ok")
        });
        let writes: Vec<Vec<String>> = (0..2000)
            .map(|i| vec!["SET".into(), format!("aof:{i}"), "v".into()])
            .chain(
                (0..20_000)
                    .step_by(11)
                    .map(|i| vec!["DEL".into(), format!("key:{i}")]),
            )
            .collect();
        for reply in pipelined(&mut c, &writes) {
            assert!(reply.err().is_none(), "{reply:?}");
        }
        for i in 0..2000 {
            let key = format!("aof:{i}");
            want.entry(tagged_slot_of(&key)).or_default().insert(key);
        }
        for i in (0..20_000).step_by(11) {
            let key = format!("key:{i}");
            let slot = tagged_slot_of(&key);
            if let Some(keys) = want.get_mut(&slot) {
                keys.remove(&key);
                if keys.is_empty() {
                    want.remove(&slot);
                }
            }
        }
        // Long enough for the AOF to have them on disk (fsync every second).
        std::thread::sleep(Duration::from_millis(1500));
    }
    nodes[0].restart();
    // The replica, gone, is still in its table.
    wait_until("the node to be up", Duration::from_secs(30), || {
        nodes[0].cluster_info("cluster_state") == "ok"
    });
    assert_slots_hold(&mut nodes[0].conn(), &want, "loaded from the AOF");
}

/// A snapshot written by a server not in cluster mode, where keys are
/// placed by another hash, is loaded by a cluster node into the shards of
/// their slots (#294).
#[test]
fn a_standalone_snapshot_loads_into_the_shards_of_its_slots() {
    let dir = tempfile::tempdir().unwrap().keep();
    let port = cluster_port();
    let mut plain = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(&dir)
        .args(["--bind", "127.0.0.1", "--port", &port.to_string()])
        .args(["--enable-debug-command", "yes"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let want = {
        let mut c = Conn::connect(port);
        let want = fill_slots(&mut c, 20_000);
        assert!(c.cmd(&["SAVE"]).is_ok());
        want
    };
    let _ = plain.kill();
    let _ = plain.wait();

    let mut node = Node::start(&[]);
    node.kill();
    std::fs::copy(dir.join("dump.kdb"), node.dir.join("dump.kdb")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    node.spawn();
    let (nodes, _) = form_cluster_of(vec![node]);
    assert_slots_hold(&mut nodes[0].conn(), &want, "a standalone snapshot");
}

/// A write of several keys of one hash tag is one step, as it is in Redis:
/// a reader never finds some of a `DEL`'s keys gone and others not, nor a
/// `RENAME`'s source gone and its destination not there yet (#159). A
/// cluster client's multi-key writes are all of this kind, and a write of
/// keys that share a store shard takes the command gate alone as one of
/// keys of several shards does.
#[test]
fn readers_never_see_a_write_of_one_hash_tag_half_done() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    let (nodes, _) = form_cluster(1);
    let port = nodes[0].port;
    let keys: Vec<String> = (0..200).map(|i| format!("{{t}}d{i}")).collect();
    let (from, to) = ("{t}from", "{t}to");
    let mut w = nodes[0].conn();
    assert!(w.cmd(&["SET", from, "x"]).is_ok());
    let stop = Arc::new(AtomicBool::new(false));
    let torn = Arc::new(AtomicU64::new(0));
    // Several readers, and many rounds: the window is a few microseconds.
    let readers: Vec<_> = (0..3)
        .map(|_| {
            let (stop, torn, keys) = (Arc::clone(&stop), Arc::clone(&torn), keys.clone());
            std::thread::spawn(move || {
                let mut r = Conn::connect(port);
                let mut args = vec!["MGET"];
                args.extend(keys.iter().map(String::as_str));
                while !stop.load(Ordering::Relaxed) {
                    let got = r.cmd(&args);
                    let present = got.array().iter().filter(|v| **v != Resp::Nil).count();
                    if present != 0 && present != keys.len() {
                        torn.fetch_add(1, Ordering::Relaxed);
                    }
                    let renamed = r.cmd(&["MGET", from, to]);
                    if renamed.array().iter().all(|v| *v == Resp::Nil) {
                        torn.fetch_add(1, Ordering::Relaxed);
                    }
                }
            })
        })
        .collect();
    for _ in 0..1500 {
        let mut mset = vec!["MSET"];
        for k in &keys {
            mset.push(k);
            mset.push("v");
        }
        assert!(w.cmd(&mset).is_ok());
        let mut del = vec!["DEL"];
        del.extend(keys.iter().map(String::as_str));
        assert_eq!(w.cmd(&del).int(), keys.len() as i64);
        assert!(w.cmd(&["RENAME", from, to]).is_ok());
        assert!(w.cmd(&["RENAME", to, from]).is_ok());
    }
    stop.store(true, Ordering::Relaxed);
    for reader in readers {
        reader.join().unwrap();
    }
    assert_eq!(
        torn.load(Ordering::Relaxed),
        0,
        "a reader saw a write half done"
    );
}

/// `RANDOMKEY` picks every key as often as any other, however its keys fill
/// the store's shards: on a cluster node, where keys are placed by slot,
/// the keys of one hash tag fill one shard, and picking a shard evenly gave
/// them 3% of the picks for half of the keys (#294).
#[test]
fn randomkey_is_even_over_a_busy_hash_tag() {
    let (nodes, _) = form_cluster(1);
    let mut c = nodes[0].conn();
    let writes: Vec<Vec<String>> = (0..2_000)
        .flat_map(|i| {
            [
                vec!["SET".into(), format!("{{a}}k{i}"), "v".into()],
                vec!["SET".into(), format!("k{i}"), "v".into()],
            ]
        })
        .collect();
    for reply in pipelined(&mut c, &writes) {
        assert!(reply.is_ok(), "{reply:?}");
    }
    let picks = pipelined(&mut c, &vec![vec!["RANDOMKEY".to_string()]; 4_000]);
    let tagged = picks.iter().filter(|k| k.text().starts_with("{a}")).count();
    // Half; about 0.008 either way.
    let share = tagged as f64 / picks.len() as f64;
    assert!((0.44..0.56).contains(&share), "tagged share {share}");
}

/// FT.HYBRID is not answered across masters yet: sent to any master of a
/// cluster of more than one, it is refused rather than answered from that
/// master's slots alone. A cluster of one master holds every document, and
/// answers it.
#[test]
fn hybrid_search_is_refused_across_masters() {
    let create: [&str; 16] = [
        "FT.CREATE",
        "hy",
        "ON",
        "HASH",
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
    ];
    let blob: Vec<u8> = [1.0f32, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
    let hybrid = |c: &mut Conn| {
        c.cmd_bytes(&[
            b"FT.HYBRID",
            b"hy",
            b"SEARCH",
            b"hello",
            b"VSIM",
            b"@v",
            b"$b",
            b"PARAMS",
            b"2",
            b"b",
            &blob,
        ])
    };

    let (nodes, _) = form_cluster(2);
    let mut args = create.to_vec();
    args.push("L2");
    let r = nodes[0].conn().cmd(&args);
    assert!(r.is_ok(), "{r:?}");
    for node in &nodes {
        let reply = hybrid(&mut node.conn());
        assert_eq!(
            reply.err(),
            Some("ERR FT.HYBRID is not supported across a cluster's masters yet"),
            "{reply:?}"
        );
    }

    let (lone, _) = form_cluster(1);
    let mut c = lone[0].conn();
    assert!(c.cmd(&args).is_ok());
    let r = c.cmd_bytes(&[b"HSET", b"doc", b"t", b"hello", b"v", &blob]);
    assert!(matches!(r, Resp::Int(2)), "{r:?}");
    let reply = hybrid(&mut c);
    let fields = reply.array();
    assert_eq!(fields[0].text(), "total_results", "{reply:?}");
    assert_eq!(fields[1].int(), 1, "{reply:?}");
}

/// `HELLO` says `mode: cluster` on a node that runs in cluster mode, which
/// clients read to decide whether to route by slot. On a replica the role is
/// `replica`.
#[test]
fn hello_reports_the_cluster_mode() {
    let (nodes, _) = form_cluster(3);
    let field = |reply: &Resp, name: &str| {
        let fields = reply.array();
        let at = fields.iter().position(|f| f.text() == name).unwrap();
        fields[at + 1].text()
    };
    let reply = nodes[0].conn().cmd(&["HELLO", "2"]);
    assert_eq!(field(&reply, "mode"), "cluster", "{reply:?}");
    let reply = nodes[0].conn().cmd(&["HELLO", "3"]);
    let (_, value) = reply
        .map()
        .iter()
        .find(|(k, _)| k.text() == "mode")
        .expect("a mode field");
    assert_eq!(value.text(), "cluster", "{reply:?}");

    // A replica is in cluster mode too, and HELLO calls its role `replica`
    // where ROLE still says `slave`, as Redis does.
    let replica = add_replica(&nodes, &nodes[0]);
    let reply = replica.conn().cmd(&["HELLO", "2"]);
    assert_eq!(field(&reply, "mode"), "cluster", "{reply:?}");
    assert_eq!(field(&reply, "role"), "replica", "{reply:?}");
    let reply = nodes[0].conn().cmd(&["HELLO", "2"]);
    assert_eq!(field(&reply, "role"), "master", "{reply:?}");
    assert_eq!(replica.conn().cmd(&["ROLE"]).array()[0].text(), "slave");
}

/// A time series keeps its labels in the order they were given through an
/// atomic slot migration (#612): they were held in a hash map, whose order
/// differs from process to process, so the destination's `TS.INFO` (and its
/// `DEBUG DIGEST-VALUE`) showed the same pairs in another order. The labels
/// are the ones `TS.CREATE`, `TS.ALTER` and an auto-created `TS.ADD` set,
/// in an order that is neither sorted nor the order of any hash.
#[test]
fn an_atomic_import_keeps_the_order_of_a_series_labels() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let slot = ranges[0].0 + 7;
    let slot_s = slot.to_string();
    let tag = key_in(slot..=slot, "tsl");
    let mut s = src.conn();
    let mut d = dst.conn();

    let names = ["zeta", "alpha", "mid", "beta", "omega", "delta", "c", "b"];
    let mut keys = Vec::new();
    for i in 0..30 {
        let key = format!("{{{tag}}}:{i}");
        // Each series with its own rotation of the names.
        let mut given = Vec::new();
        for (j, name) in names.iter().enumerate() {
            given.push(name.to_string());
            given.push(format!("v{}", (i + j) % 5));
        }
        given.rotate_left(2 * (i % names.len()));
        let mut cmd = vec!["TS.CREATE", key.as_str(), "LABELS"];
        let mut altered = vec!["TS.ALTER", key.as_str(), "LABELS"];
        match i % 3 {
            // Created with them.
            0 => {
                cmd.extend(given.iter().map(String::as_str));
                assert!(s.cmd(&cmd).is_ok());
            }
            // Altered to them.
            1 => {
                assert!(s.cmd(&["TS.CREATE", &key, "LABELS", "old", "1"]).is_ok());
                altered.extend(given.iter().map(String::as_str));
                assert!(s.cmd(&altered).is_ok());
            }
            // Made by an auto-creating TS.ADD.
            _ => {
                let mut add = vec!["TS.ADD", key.as_str(), "5", "1", "LABELS"];
                add.extend(given.iter().map(String::as_str));
                assert_eq!(s.cmd(&add).int(), 5);
            }
        }
        keys.push((key, given));
    }

    let labels_of = |c: &mut Conn, key: &str| -> Vec<String> {
        let info = c.cmd(&["TS.INFO", key]);
        let info = info.array();
        let at = info
            .iter()
            .position(|v| matches!(v, Resp::Simple(_)) && v.text() == "labels")
            .expect("labels in TS.INFO");
        info[at + 1]
            .array()
            .iter()
            .flat_map(|pair| pair.array().iter().map(Resp::text))
            .collect()
    };
    let digests = |c: &mut Conn| -> Vec<String> {
        keys.iter()
            .map(|(key, _)| c.cmd(&["DEBUG", "DIGEST-VALUE", key]).array()[0].text())
            .collect()
    };
    for (key, given) in &keys {
        assert_eq!(&labels_of(&mut s, key), given, "{key} on the source");
    }
    let before = digests(&mut s);

    let task_id = d
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", &slot_s, &slot_s])
        .text();
    assert_eq!(task_id.len(), 40, "{task_id}");
    wait_import_completed(dst, &task_id);

    for (key, given) in &keys {
        assert_eq!(&labels_of(&mut d, key), given, "{key} on the destination");
    }
    assert_eq!(digests(&mut d), before);
    // Found by its labels there.
    let found = d.cmd(&["TS.QUERYINDEX", "alpha=v1"]);
    assert!(!found.array().is_empty(), "{found:?}");
}

/// Lists of every form a slot migration moves arrive whole and in order,
/// in the form they make there: one chunk, many chunks, one made irregular
/// by inserts in the middle, and one whose elements are kept apart (an
/// element over 1,024 bytes).
#[test]
fn migrate_moves_lists_in_every_form() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let tag = key_in(ranges[0].0..=ranges[0].1, "lists");
    let slot = slot_of(&tag).to_string();
    let k = |name: &str| format!("{{{tag}}}:{name}");
    let mut s = src.conn();

    let elements =
        |n: usize| -> Vec<String> { (0..n).map(|i| format!("element:{i:024}")).collect() };
    let push = |s: &mut Conn, key: &str, items: &[String]| {
        for batch in items.chunks(100) {
            let mut all = vec!["RPUSH".to_string(), key.to_string()];
            all.extend(batch.iter().cloned());
            let refs: Vec<&str> = all.iter().map(String::as_str).collect();
            s.cmd(&refs);
        }
    };
    push(&mut s, &k("one"), &elements(10));
    push(&mut s, &k("many"), &elements(1000));
    push(&mut s, &k("irregular"), &elements(1000));
    for j in [500, 100, 900] {
        s.cmd(&[
            "LINSERT",
            &k("irregular"),
            "BEFORE",
            &format!("element:{j:024}"),
            "inserted",
        ]);
    }
    let mut plain = elements(50);
    plain.push("L".repeat(2000));
    plain.extend(elements(10));
    push(&mut s, &k("plain"), &plain);
    let want = [
        ("one", "listpack"),
        ("many", "quicklist"),
        ("irregular", "quicklist"),
        ("plain", "quicklist"),
    ];
    let mut before = Vec::new();
    let mut contents = Vec::new();
    for (name, form) in want {
        assert_eq!(
            s.cmd(&["OBJECT", "ENCODING", &k(name)]).text(),
            form,
            "{name}"
        );
        before.push(s.cmd(&["DEBUG", "DIGEST-VALUE", &k(name)]));
        let all = s.cmd(&["LRANGE", &k(name), "0", "-1"]);
        contents.push(all.array().iter().map(Resp::text).collect::<Vec<_>>());
    }

    assert!(
        dst.conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );
    let port = dst.port.to_string();
    let mut args: Vec<String> = ["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.extend(want.iter().map(|(n, _)| k(n)));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let reply = s.cmd(&refs);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
    for node in [dst, src] {
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
                .is_ok()
        );
    }

    let mut d = dst.conn();
    for (((name, form), digest), elements) in want.iter().zip(&before).zip(&contents) {
        let key = k(name);
        assert_eq!(d.cmd(&["OBJECT", "ENCODING", &key]).text(), *form, "{name}");
        assert_eq!(d.cmd(&["DEBUG", "DIGEST-VALUE", &key]), *digest, "{name}");
        let all = d.cmd(&["LRANGE", &key, "0", "-1"]);
        let got: Vec<String> = all.array().iter().map(Resp::text).collect();
        assert_eq!(&got, elements, "{name}: the elements in their order");
    }
}

/// Sorted sets of every form a slot migration moves arrive whole, in order,
/// scores bit for bit, in the form they make there: a block, one at the
/// limit, a large set, one made large by a long member, and one made large
/// and taken back under the limit (which arrives as a block, as Redis loads
/// one).
#[test]
fn migrate_moves_sorted_sets_in_every_form() {
    let (nodes, ranges) = form_cluster(2);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let (src_id, dst_id) = (src.id(), dst.id());
    let tag = key_in(ranges[0].0..=ranges[0].1, "zsets");
    let slot = slot_of(&tag).to_string();
    let k = |name: &str| format!("{{{tag}}}:{name}");
    let mut s = src.conn();

    let add = |s: &mut Conn, key: &str, n: usize, from: usize| {
        let mut all = vec!["ZADD".to_string(), key.to_string()];
        for i in from..from + n {
            all.push(format!("{}", (i % 13) as f64 / 4.0 - 1.0));
            all.push(format!("member:{i:08}"));
        }
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        s.cmd(&refs);
    };
    add(&mut s, &k("small"), 10, 0);
    add(&mut s, &k("full"), 128, 0);
    add(&mut s, &k("large"), 1000, 0);
    add(&mut s, &k("long"), 10, 0);
    s.cmd(&["ZADD", &k("long"), "3", &"L".repeat(65)]);
    add(&mut s, &k("shrunk"), 200, 0);
    s.cmd(&["ZREMRANGEBYRANK", &k("shrunk"), "0", "189"]);
    let want = [
        ("small", "listpack", "listpack"),
        ("full", "listpack", "listpack"),
        ("large", "skiplist", "skiplist"),
        ("long", "skiplist", "skiplist"),
        ("shrunk", "skiplist", "listpack"),
    ];
    let mut before = Vec::new();
    let mut contents = Vec::new();
    for (name, form, _) in want {
        assert_eq!(
            s.cmd(&["OBJECT", "ENCODING", &k(name)]).text(),
            form,
            "{name}"
        );
        before.push(s.cmd(&["DEBUG", "DIGEST-VALUE", &k(name)]));
        let all = s.cmd(&["ZRANGE", &k(name), "0", "-1", "WITHSCORES"]);
        contents.push(all.array().iter().map(Resp::text).collect::<Vec<_>>());
    }

    assert!(
        dst.conn()
            .cmd(&["CLUSTER", "SETSLOT", &slot, "IMPORTING", &src_id])
            .is_ok()
    );
    assert!(
        s.cmd(&["CLUSTER", "SETSLOT", &slot, "MIGRATING", &dst_id])
            .is_ok()
    );
    let port = dst.port.to_string();
    let mut args: Vec<String> = ["MIGRATE", "127.0.0.1", &port, "", "0", "5000", "KEYS"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.extend(want.iter().map(|(n, _, _)| k(n)));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let reply = s.cmd(&refs);
    assert!(reply.is_ok(), "MIGRATE: {reply:?}");
    assert_eq!(s.cmd(&["CLUSTER", "COUNTKEYSINSLOT", &slot]).int(), 0);
    for node in [dst, src] {
        assert!(
            node.conn()
                .cmd(&["CLUSTER", "SETSLOT", &slot, "NODE", &dst_id])
                .is_ok()
        );
    }

    let mut d = dst.conn();
    for (((name, _, form), digest), members) in want.iter().zip(&before).zip(&contents) {
        let key = k(name);
        assert_eq!(d.cmd(&["OBJECT", "ENCODING", &key]).text(), *form, "{name}");
        assert_eq!(d.cmd(&["DEBUG", "DIGEST-VALUE", &key]), *digest, "{name}");
        let all = d.cmd(&["ZRANGE", &key, "0", "-1", "WITHSCORES"]);
        let got: Vec<String> = all.array().iter().map(Resp::text).collect();
        assert_eq!(&got, members, "{name}: the members in their order");
    }
}

/// A master coordinating searches while tagged scripts run beside others on
/// both masters: every search is answered, and none waits for long. A
/// coordinator holds the locks that keep such scripts out
/// (`tag_locks::walk`) for its own part of the search only, and lets go of
/// them before it waits for the other master's part, which takes them
/// there. Searches are coordinated by one master: two that coordinate at
/// once can each hold the thread the other's part would be answered on, as
/// a coordinator waits for the other masters on its thread, scripts or not.
/// Not deterministic: it runs the mix for a few seconds.
#[cfg(feature = "lua")]
#[test]
fn coordinated_searches_beside_tagged_scripts_on_both_masters() {
    let (nodes, ranges) = form_cluster(2);
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "docs",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "doc:",
        "SCHEMA",
        "f",
        "TEXT",
    ]);
    assert!(r.is_ok(), "{r:?}");
    for i in 0..40 {
        let key = format!("doc:{i}");
        let slot = slot_of(&key);
        let node = ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap();
        let r = nodes[node].conn().cmd(&["HSET", &key, "f", "hello"]);
        assert_eq!(r, Resp::Int(1), "{r:?}");
    }
    // A tag of each node's slots, and a script on it that runs beside others
    // once it has run quickly a few times.
    let tag_of = |node: usize| -> String {
        let (a, b) = ranges[node];
        (0..)
            .map(|i| format!("w{i}"))
            // A tagged key's slot is its tag's (`slot_of` does not look for
            // a tag itself).
            .find(|tag| (a..=b).contains(&slot_of(tag)))
            .unwrap()
    };
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut loops = Vec::new();
    for (n, node) in nodes.iter().enumerate() {
        let key = format!("{{{}}}:k", tag_of(n));
        let sha = node
            .conn()
            .cmd(&["SCRIPT", "LOAD", "redis.call('INCR', KEYS[1]) return 1"])
            .text();
        for _ in 0..3 {
            assert_eq!(node.conn().cmd(&["EVALSHA", &sha, "1", &key]), Resp::Int(1));
        }
        for _ in 0..3 {
            let mut c = node.conn();
            let (sha, key) = (sha.clone(), key.clone());
            loops.push(std::thread::spawn(move || {
                let mut slowest = Duration::ZERO;
                while Instant::now() < deadline {
                    let asked = Instant::now();
                    assert_eq!(c.cmd(&["EVALSHA", &sha, "1", &key]), Resp::Int(1));
                    slowest = slowest.max(asked.elapsed());
                }
                ("script", slowest)
            }));
        }
        for _ in 0..if n == 0 { 2 } else { 0 } {
            let mut c = node.conn();
            loops.push(std::thread::spawn(move || {
                let mut slowest = Duration::ZERO;
                while Instant::now() < deadline {
                    let asked = Instant::now();
                    let found = c.cmd(&["FT.SEARCH", "docs", "hello", "NOCONTENT"]);
                    assert_eq!(found.array()[0].int(), 40, "{found:?}");
                    slowest = slowest.max(asked.elapsed());
                }
                ("search", slowest)
            }));
        }
    }
    for done in loops {
        let (what, slowest) = done.join().unwrap();
        assert!(
            slowest < Duration::from_secs(3),
            "a {what} waited {slowest:?}"
        );
    }
}
/// A query that names no dialect is read in the dialect of the node it was
/// sent to, on every master: that node tells the others which (a master's own
/// default could otherwise be another, and the page its part of the answer).
#[test]
fn a_query_is_read_in_the_dialect_of_the_node_asked_on_every_master() {
    let (nodes, ranges) = form_cluster(3);
    let owner = |key: &str| {
        let slot = slot_of(key);
        ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap()
    };
    let r = nodes[0].conn().cmd(&[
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
    ]);
    assert!(r.is_ok(), "{r:?}");
    let mut on = [0usize; 3];
    for i in 0..60u32 {
        let key = format!("dd:{i}");
        let node = owner(&key);
        on[node] += 1;
        // red apple / red cherry / apple: in dialect 1 `-apple red` is not
        // (apple and red), in dialect 2 it is red without apple.
        let text = ["red apple", "red cherry", "apple"][(i % 3) as usize];
        let r = nodes[node].conn().cmd(&["HSET", &key, "t", text]);
        assert!(matches!(r, Resp::Int(1)), "{r:?}");
    }
    assert!(on.iter().all(|n| *n > 5), "{on:?}");
    let found = |c: &mut Conn, extra: &[&str]| -> Vec<String> {
        let mut args = vec![
            "FT.SEARCH",
            "dd",
            "-apple red",
            "NOCONTENT",
            "LIMIT",
            "0",
            "100",
        ];
        args.extend_from_slice(extra);
        let reply = c.cmd(&args);
        let mut keys: Vec<String> = reply.array()[1..]
            .iter()
            .filter_map(|r| match r {
                Resp::Bulk(b) => Some(String::from_utf8_lossy(b).into_owned()),
                _ => None,
            })
            .collect();
        keys.sort();
        keys
    };
    // Only the node asked has dialect 2 as its default.
    assert!(
        nodes[0]
            .conn()
            .cmd(&["CONFIG", "SET", "search-default-dialect", "2"])
            .is_ok()
    );
    let second: Vec<String> = (0..60u32)
        .filter(|i| i % 3 == 1)
        .map(|i| format!("dd:{i}"))
        .collect();
    let mut first: Vec<String> = (0..60u32)
        .filter(|i| i % 3 != 0)
        .map(|i| format!("dd:{i}"))
        .collect();
    first.sort();
    let mut second_sorted = second;
    second_sorted.sort();
    let mut c = nodes[0].conn();
    assert_eq!(found(&mut c, &[]), second_sorted);
    assert_eq!(found(&mut c, &["DIALECT", "2"]), second_sorted);
    assert_eq!(found(&mut c, &["DIALECT", "1"]), first);
    // And the aggregation, grouped.
    let reply = c.cmd(&[
        "FT.AGGREGATE",
        "dd",
        "-apple red",
        "GROUPBY",
        "0",
        "REDUCE",
        "COUNT",
        "0",
        "AS",
        "n",
    ]);
    assert_eq!(reply.array()[1].array()[1].text(), "20", "{reply:?}");
    // Another node, whose default is 1, reads it in 1.
    assert_eq!(found(&mut nodes[1].conn(), &[]), first);
}

/// The shape of a search reply over RESP3 is the client's, whatever the
/// masters answer one another in: the node that is asked gathers the parts
/// as RESP2 and writes the reply as `search-resp3-reply` says (a GLIDE client
/// gets valkey-search's), and the nodes that were asked for their part are
/// not changed by it.
#[test]
fn search_replies_over_resp3_take_the_clients_shape() {
    let (nodes, ranges) = form_cluster(3);
    let owner = |key: &str| {
        let slot = slot_of(key);
        ranges
            .iter()
            .position(|(a, b)| (*a..=*b).contains(&slot))
            .unwrap()
    };
    let r = nodes[0].conn().cmd(&[
        "FT.CREATE",
        "shapes",
        "ON",
        "HASH",
        "PREFIX",
        "1",
        "sh:",
        "SCHEMA",
        "color",
        "TAG",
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
    assert!(r.is_ok(), "{r:?}");
    let colors = ["red", "green", "blue"];
    let mut on = [0usize; 3];
    for i in 0..30u32 {
        let key = format!("sh:{i}");
        let node = owner(&key);
        on[node] += 1;
        let blob: Vec<u8> = [i as f32, 0.0f32]
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let r = nodes[node].conn().cmd_bytes(&[
            b"HSET",
            key.as_bytes(),
            b"color",
            colors[(i % 3) as usize].as_bytes(),
            b"vec",
            &blob,
        ]);
        assert!(matches!(r, Resp::Int(2)), "{r:?}");
    }
    assert!(on.iter().all(|n| *n > 3), "{on:?}");
    let blob: Vec<u8> = [0.0f32, 0.0f32]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    let search = |c: &mut Conn| {
        c.cmd_bytes(&[
            b"FT.SEARCH",
            b"shapes",
            b"*=>[KNN 5 @vec $B AS d]",
            b"RETURN",
            b"1",
            b"d",
            b"PARAMS",
            b"2",
            b"B",
            &blob,
            b"DIALECT",
            b"2",
        ])
    };
    let expected: Vec<String> = (0..5).map(|i| format!("sh:{i}")).collect();
    // Key names of a reply in the Redis shape (a map) and in valkey-search's
    // (an array of the count, then each key and its fields).
    let redis_keys = |reply: &Resp| -> Vec<String> {
        let results = reply
            .map()
            .iter()
            .find(|(k, _)| k.text() == "results")
            .map(|(_, v)| v)
            .unwrap();
        results
            .array()
            .iter()
            .map(|hit| {
                hit.map()
                    .iter()
                    .find(|(k, _)| k.text() == "id")
                    .map(|(_, v)| v.text())
                    .unwrap()
            })
            .collect()
    };
    let valkey_keys = |reply: &Resp| -> Vec<String> {
        let items = reply.array();
        assert!(matches!(items[0], Resp::Int(5)), "{reply:?}");
        items[1..]
            .chunks(2)
            .map(|pair| {
                assert!(matches!(pair[1], Resp::Array(_)), "{reply:?}");
                pair[0].text()
            })
            .collect()
    };
    for node in &nodes {
        let mut plain = node.conn();
        plain.cmd(&["HELLO", "3"]);
        assert_eq!(redis_keys(&search(&mut plain)), expected);

        let mut glide = node.conn();
        glide.cmd(&["HELLO", "3"]);
        assert!(
            glide
                .cmd(&["CLIENT", "SETINFO", "LIB-NAME", "GlideGo"])
                .is_ok()
        );
        assert_eq!(valkey_keys(&search(&mut glide)), expected);
        // The aggregation, grouped, and the index, as valkey-search writes them.
        let agg = glide.cmd(&[
            "FT.AGGREGATE",
            "shapes",
            "*",
            "GROUPBY",
            "1",
            "@color",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "n",
        ]);
        assert!(matches!(agg.array()[0], Resp::Int(3)), "{agg:?}");
        assert_eq!(agg.array().len(), 4, "{agg:?}");
        let info = glide.cmd(&["FT.INFO", "shapes"]);
        let at = info
            .array()
            .iter()
            .position(|r| matches!(r, Resp::Simple(n) if n == "num_docs"))
            .unwrap();
        assert!(matches!(info.array()[at + 1], Resp::Int(30)), "{info:?}");
    }
    // `valkey` on the node that is asked only: the others still give their
    // parts to it as before.
    assert!(
        nodes[0]
            .conn()
            .cmd(&["CONFIG", "SET", "search-resp3-reply", "valkey"])
            .is_ok()
    );
    let mut plain = nodes[0].conn();
    plain.cmd(&["HELLO", "3"]);
    assert_eq!(valkey_keys(&search(&mut plain)), expected);
    let mut other = nodes[1].conn();
    other.cmd(&["HELLO", "3"]);
    assert_eq!(redis_keys(&search(&mut other)), expected);
    // RESP2 is the same.
    let two = search(&mut nodes[0].conn());
    assert_eq!(valkey_keys(&two), expected);
}

/// While keys without a tag are locked (a script that keeps to its keys has
/// run) and an atomic slot migration's handoff holds writes for 1.5 s (the
/// destination's `TAKEOVER` waits), the quiet time passes: the switch of
/// those locks off waits for the handoff to end, reads of a slot that stays
/// are answered meanwhile, and the keys stop being locked after it.
#[cfg(feature = "lua")]
#[test]
fn switching_key_locks_off_waits_out_a_slot_handoff() {
    let (nodes, ranges) = form_cluster_of(vec![
        Node::start_with_env(
            &[],
            &[
                ("KIVIDB_TEST_KEEP_FAST_SCRIPTS", "1"),
                ("KIVIDB_TEST_KEY_LOCKS_QUIET_MS", "300"),
            ],
        ),
        Node::start_with_env(&[], &[("KIVIDB_TEST_TAKEOVER_DELAY_MS", "1500")]),
    ]);
    let (src, dst) = (&nodes[0], &nodes[1]);
    let mut c = src.conn();
    let r = c.cmd(&[
        "CONFIG",
        "SET",
        "cluster-slot-migration-write-pause-timeout",
        "10000",
    ]);
    assert!(r.is_ok(), "{r:?}");
    let staying = key_in(1001..=ranges[0].1, "keys");
    let moving = key_in(0..=1000, "moving");
    assert!(c.cmd(&["SET", &moving, "1"]).is_ok());
    let locked = |c: &mut Conn| {
        info_field(&c.cmd(&["INFO", "stats"]).text(), "untagged_key_locks").as_deref() == Some("1")
    };
    for _ in 0..30 {
        let r = c.cmd(&[
            "EVAL",
            "return redis.call('SET', KEYS[1], ARGV[1])",
            "1",
            &staying,
            "v",
        ]);
        assert!(r.is_ok(), "{r:?}");
        if locked(&mut c) {
            break;
        }
    }
    assert!(locked(&mut c), "keys without a tag were never locked");
    let port = src.port;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let getters: Vec<_> = (0..8)
        .map(|_| {
            let stop = stop.clone();
            let key = staying.clone();
            std::thread::spawn(move || {
                let mut c = Conn::connect(port);
                let mut longest = Duration::ZERO;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let started = Instant::now();
                    let _ = c.cmd(&["GET", &key]);
                    longest = longest.max(started.elapsed());
                    std::thread::sleep(Duration::from_millis(2));
                }
                longest
            })
        })
        .collect();
    let task_id = dst
        .conn()
        .cmd(&["CLUSTER", "MIGRATION", "IMPORT", "0", "1000"])
        .text();
    wait_import_completed(dst, &task_id);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    // The shortest of the connections' longest waits: which thread each
    // lands on is the server's choice.
    let waits: Vec<Duration> = getters.into_iter().map(|g| g.join().unwrap()).collect();
    assert!(
        waits.iter().min().unwrap() < &Duration::from_millis(400),
        "GETs of a slot that stays waited {waits:?}"
    );
    wait_until(
        "the key locks to be switched off",
        Duration::from_secs(10),
        || !locked(&mut c),
    );
}

// ── Over IPv6 ─────────────────────────────────────────────────────────────────

/// Three masters listening on IPv4 and IPv6 loopback, introduced in `meet`
/// by the addresses given (one per node after the first). A node's own
/// address is the first of its `bind`: `::1` for node 1.
fn ipv6_cluster(extra: &[&str], meet: [&str; 2]) -> Vec<Node> {
    let nodes: Vec<Node> = ["127.0.0.1 ::1", "::1 127.0.0.1", "127.0.0.1 ::1"]
        .iter()
        .map(|bind| {
            let mut args = vec!["--bind", bind];
            args.extend_from_slice(extra);
            Node::start(&args)
        })
        .collect();
    let ranges = [(0u16, 5460u16), (5461, 10922), (10923, 16383)];
    for (node, (a, b)) in nodes.iter().zip(&ranges) {
        let r = node
            .conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", &a.to_string(), &b.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
    for (node, ip) in nodes[1..].iter().zip(meet) {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", ip, &node.port.to_string()]);
        assert!(r.is_ok(), "MEET {ip}: {r:?}");
    }
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    nodes
}

fn host_has_ipv6() -> bool {
    std::net::TcpListener::bind("[::1]:0").is_ok()
}

/// Nodes meet over IPv6 (and one pair over IPv4): `CLUSTER NODES` writes
/// the IPv6 address bare (`::1:7000@17000`), as Redis does, a redirect to
/// that node names it so, and the addresses are kept across a restart.
#[test]
fn a_cluster_forms_over_ipv6() {
    if !host_has_ipv6() {
        return;
    }
    let mut nodes = ipv6_cluster(&[], ["::1", "127.0.0.1"]);
    let (p1, p2) = (nodes[1].port, nodes[2].port);
    let at_v6 = format!("::1:{p1}@{}", p1 + 10_000);
    for node in &nodes {
        let view = node.conn().cmd(&["CLUSTER", "NODES"]).text();
        if node.port != p1 {
            assert!(view.contains(&at_v6), "{view}");
        }
        assert!(view.contains(&format!(":{p2}@{}", p2 + 10_000)), "{view}");
    }
    // A redirect to the node met over IPv6: its address bare, as Redis
    // writes it; a client splits it at the last colon.
    let key = key_in(5461..=10922, "six");
    let r = nodes[0].conn().cmd(&["GET", &key]);
    let moved = format!("MOVED {} ::1:{p1}", slot_of(&key));
    assert_eq!(r.err(), Some(moved.as_str()), "{r:?}");
    // The node answers there.
    let mut there = Conn::connect_v6(p1);
    assert!(there.cmd(&["SET", &key, "v"]).is_ok());
    // nodes.conf keeps the address.
    nodes[0].restart();
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    let view = nodes[0].conn().cmd(&["CLUSTER", "NODES"]).text();
    assert!(view.contains(&at_v6), "{view}");
    let saved = std::fs::read_to_string(nodes[0].dir.join("nodes.conf")).unwrap();
    assert!(saved.contains(&at_v6), "{saved}");
}

/// The same over TLS between the nodes.
#[cfg(feature = "tls")]
#[test]
fn a_cluster_forms_over_ipv6_with_tls_between_its_nodes() {
    if !host_has_ipv6() {
        return;
    }
    let (_pki, [ca, cert, key]) = node_pki();
    let tls_port = || cluster_port().to_string();
    let (t0, t1, t2) = (tls_port(), tls_port(), tls_port());
    let ports = [t0, t1, t2];
    let mut args: Vec<Vec<String>> = Vec::new();
    for port in &ports {
        args.push(
            [
                "--tls-port",
                port,
                "--tls-cert-file",
                &cert,
                "--tls-key-file",
                &key,
                "--tls-ca-cert-file",
                &ca,
                "--tls-cluster",
                "yes",
                // Each node's own address is the first of its `bind`.
                "--bind",
                "::1 127.0.0.1",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        );
    }
    let nodes: Vec<Node> = args
        .iter()
        .map(|a| Node::start(&a.iter().map(String::as_str).collect::<Vec<_>>()))
        .collect();
    let ranges = [(0u16, 5460u16), (5461, 10922), (10923, 16383)];
    for (node, (a, b)) in nodes.iter().zip(&ranges) {
        let r = node
            .conn()
            .cmd(&["CLUSTER", "ADDSLOTSRANGE", &a.to_string(), &b.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
    for node in &nodes[1..] {
        let r = nodes[0]
            .conn()
            .cmd(&["CLUSTER", "MEET", "::1", &node.port.to_string()]);
        assert!(r.is_ok(), "{r:?}");
    }
    wait_cluster_ok(&nodes.iter().collect::<Vec<_>>(), 3);
    let view = nodes[0].conn().cmd(&["CLUSTER", "NODES"]).text();
    assert!(
        view.contains(&format!("@{}", nodes[1].port + 10_000)),
        "{view}"
    );
    assert!(view.contains("::1:"), "{view}");
}

/// The slots, the epoch and the port of `CLUSTER` commands are read in
/// Redis's integer form, and a refusal changes nothing.
#[test]
fn cluster_integer_arguments_use_redis_integer_form() {
    let (nodes, _) = form_cluster(1);
    let mut c = nodes[0].conn();
    let slots_before = c.cmd(&["CLUSTER", "SLOTS"]);
    let slot = "Invalid or out of range slot";
    let not_integer = "value is not an integer or out of range";
    let rows: &[(&[&str], &str)] = &[
        (&["CLUSTER", "ADDSLOTS", "{}"], slot),
        (&["CLUSTER", "DELSLOTS", "{}"], slot),
        (&["CLUSTER", "ADDSLOTSRANGE", "{}", "5"], slot),
        (&["CLUSTER", "DELSLOTSRANGE", "5", "{}"], slot),
        (&["CLUSTER", "SETSLOT", "{}", "STABLE"], slot),
        (&["CLUSTER", "COUNTKEYSINSLOT", "{}"], not_integer),
        (&["CLUSTER", "GETKEYSINSLOT", "{}", "1"], not_integer),
        (&["CLUSTER", "GETKEYSINSLOT", "0", "{}"], not_integer),
        (&["CLUSTER", "SET-CONFIG-EPOCH", "{}"], not_integer),
    ];
    for (template, error) in rows {
        for form in ["+5", "05", "-0"] {
            let args: Vec<String> = template.iter().map(|a| a.replace("{}", form)).collect();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            assert_eq!(
                c.cmd(&args),
                Resp::Error(format!("ERR {error}")),
                "{args:?}"
            );
        }
    }
    for form in ["+7000", "07000", "-0", " 7000"] {
        assert_eq!(
            c.cmd(&["CLUSTER", "MEET", "127.0.0.1", form]),
            Resp::Error(format!("ERR Invalid base port specified: {form}")),
            "{form}"
        );
    }
    assert_eq!(c.cmd(&["CLUSTER", "SLOTS"]), slots_before);
}

// ── A master that has just started, and its slots ────────────────────────────
//
// A master serves its slots after a start once it knows that no other node
// has taken them over meanwhile (`src/cluster/start_check.rs`).

/// What a master that does not know yet whether its slots are its own
/// answers a command on them with.
const NOT_YET: &str = "CLUSTERDOWN The cluster is down";

/// Start `node`, with nobody to answer it, and see that it answers nothing
/// on `key`, a key of its slots, whichever way it is asked: a write, a read,
/// a read on a `READONLY` connection, a transaction, a blocking command, a
/// search, a script, a write that names no key, a replica that asks for its
/// dataset.
fn assert_serves_nothing_yet(node: &Node, key: &str) {
    let mut c = node.conn();
    let refused = |r: Resp, what: &str| {
        assert_eq!(r, Resp::Error(NOT_YET.into()), "{what}\n{}", node.log());
    };
    refused(c.cmd(&["SET", key, "late"]), "SET");
    refused(c.cmd(&["GET", key]), "GET");
    refused(c.cmd(&["BLPOP", key, "0"]), "BLPOP");
    refused(c.cmd(&["FT.SEARCH", "docs", "*"]), "FT.SEARCH");
    refused(c.cmd(&["FLUSHALL"]), "FLUSHALL");
    refused(c.cmd(&["FLUSHDB", "ASYNC"]), "FLUSHDB");
    assert!(c.cmd(&["READONLY"]).is_ok());
    refused(c.cmd(&["GET", key]), "GET after READONLY");
    assert!(c.cmd(&["READWRITE"]).is_ok());
    assert!(c.cmd(&["MULTI"]).is_ok());
    refused(c.cmd(&["SET", key, "late"]), "SET in MULTI");
    let r = c.cmd(&["EXEC"]);
    assert!(r.err().is_some_and(|e| e.starts_with("EXECABORT")), "{r:?}");
    #[cfg(feature = "lua")]
    refused(
        c.cmd(&[
            "EVAL",
            "return redis.call('SET', KEYS[1], 'late')",
            "1",
            key,
        ]),
        "EVAL",
    );
    #[cfg(feature = "lua")]
    {
        let r = c.cmd(&["EVAL", "return redis.call('FLUSHALL')", "0"]);
        let down = "ERR Script attempted to execute a command while the cluster is down";
        assert!(r.err().is_some_and(|e| e.starts_with(down)), "{r:?}");
    }
    let r = c.cmd(&["PSYNC", "?", "-1"]);
    assert!(r.err().is_some_and(|e| e.starts_with("LOADING ")), "{r:?}");
    assert_eq!(node.cluster_info("cluster_state"), "fail");
}

/// A master down for longer than the node timeout, replaced by its replica,
/// and back with its dataset. Until it hears of the new owner (here, for as
/// long as the other nodes answer nobody) it answers nothing on its slots:
/// a write it acknowledged would go when it follows the new owner, and a
/// read would be answered from before the new owner's writes. Then it
/// redirects, as the new owner's replica.
#[test]
fn a_master_back_after_it_was_replaced_acknowledges_no_write() {
    let (mut masters, replicas, ranges) =
        form_with_replicas_env(3, &["--aof", "--appendfsync", "always"], &[BUS_CONTROL]);
    let key = key_in(ranges[0].0..=ranges[0].1, "replaced");
    assert!(masters[0].conn().cmd(&["SET", &key, "old"]).is_ok());
    assert_eq!(masters[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    masters[0].kill();
    wait_until("the replica to take over", Duration::from_secs(30), || {
        replicas[0].is_master() && replicas[0].cluster_info("cluster_state") == "ok"
    });
    // Its replication layer is a replica's for a moment longer.
    wait_until("it to take writes", Duration::from_secs(10), || {
        replicas[0].conn().cmd(&["SET", &key, "new"]).is_ok()
    });

    let others: Vec<&Node> = masters[1..].iter().chain(&replicas).collect();
    for n in &others {
        set_bus(n, "mute");
    }
    std::thread::sleep(Duration::from_millis(300));
    masters[0].spawn();
    assert_serves_nothing_yet(&masters[0], &key);
    for n in masters[1..].iter().chain(&replicas) {
        set_bus(n, "run");
    }

    let mut c = masters[0].conn();
    let mut answers = Vec::new();
    wait_until(
        "the old master to redirect",
        Duration::from_secs(30),
        || {
            let r = c.cmd(&["SET", &key, "late"]);
            let moved = r.err().is_some_and(|e| e.starts_with("MOVED "));
            answers.push(r);
            moved
        },
    );
    for r in &answers[..answers.len() - 1] {
        assert_eq!(*r, Resp::Error(NOT_YET.into()));
    }
    wait_until(
        "it to follow the new owner",
        Duration::from_secs(30),
        || {
            !masters[0].is_master()
                && masters[0].repl_info("master_link_status").as_deref() == Some("up")
        },
    );
    assert_eq!(replicas[0].conn().cmd(&["GET", &key]).text(), "new");
    let mut c = masters[0].conn();
    assert!(c.cmd(&["READONLY"]).is_ok());
    assert_eq!(c.cmd(&["GET", &key]).text(), "new");
}

/// The same after a `CLUSTER FAILOVER TAKEOVER`, which asks for no votes,
/// in a cluster of one master: only the replica knows of it.
#[test]
fn a_master_back_after_a_takeover_acknowledges_no_write() {
    let (mut masters, replicas, _) =
        form_with_replicas_env(1, &["--aof", "--appendfsync", "always"], &[BUS_CONTROL]);
    let key = "taken";
    assert!(masters[0].conn().cmd(&["SET", key, "old"]).is_ok());
    assert_eq!(masters[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    masters[0].kill();
    let mut r = replicas[0].conn();
    assert!(r.cmd(&["CLUSTER", "FAILOVER", "TAKEOVER"]).is_ok());
    wait_until("the takeover", Duration::from_secs(10), || {
        r.cmd(&["SET", key, "new"]).is_ok()
    });
    set_bus(&replicas[0], "mute");
    std::thread::sleep(Duration::from_millis(300));
    masters[0].spawn();
    assert_serves_nothing_yet(&masters[0], key);
    set_bus(&replicas[0], "run");
    let mut c = masters[0].conn();
    wait_until(
        "the old master to redirect",
        Duration::from_secs(30),
        || {
            let r = c.cmd(&["SET", key, "late"]);
            assert!(!r.is_ok(), "acknowledged:\n{}", masters[0].log());
            r.err().is_some_and(|e| e.starts_with("MOVED "))
        },
    );
    assert_eq!(replicas[0].conn().cmd(&["GET", key]).text(), "new");
}

/// A master down while its replica took over, a new replica joined that one,
/// and was given the shard in turn: the new owner is a node the master does
/// not know, and answers nobody when the master is back. The other nodes say
/// that the slots are not the master's, and it serves nothing until the new
/// owner is heard.
#[test]
fn a_master_back_after_a_node_it_does_not_know_took_over_acknowledges_no_write() {
    let extra = ["--aof", "--appendfsync", "always"];
    let (mut masters, replicas, ranges) = form_with_replicas_env(3, &extra, &[BUS_CONTROL]);
    let key = key_in(ranges[0].0..=ranges[0].1, "unknown");
    assert!(masters[0].conn().cmd(&["SET", &key, "old"]).is_ok());
    assert_eq!(masters[0].conn().cmd(&["WAIT", "1", "5000"]).int(), 1);
    masters[0].kill();
    wait_until("the replica to take over", Duration::from_secs(30), || {
        replicas[0].is_master() && replicas[0].cluster_info("cluster_state") == "ok"
    });
    let new = add_replica_with(&masters[1..], &replicas[0], &extra, &[BUS_CONTROL]);
    let new_id = new.id();
    let others: Vec<&Node> = masters[1..].iter().chain(&replicas).collect();
    // Asked again: the other masters vote once for a replica of a node they
    // have heard to be the master of the shard.
    let mut asked: Option<Instant> = None;
    wait_until("the shard to be handed on", Duration::from_secs(60), || {
        if !new.is_master() && asked.is_none_or(|at| at.elapsed() > Duration::from_secs(6)) {
            let r = new.conn().cmd(&["CLUSTER", "FAILOVER"]);
            assert!(r.is_ok(), "{r:?}");
            asked = Some(Instant::now());
        }
        new.is_master()
            && !replicas[0].is_master()
            && new.conn().cmd(&["SET", &key, "new"]).is_ok()
            && others
                .iter()
                .all(|n| owner_in_view_of(n, ranges[0].0).as_deref() == Some(new_id.as_str()))
    });
    set_bus(&new, "mute");
    std::thread::sleep(Duration::from_millis(300));
    masters[0].spawn();
    assert_serves_nothing_yet(&masters[0], &key);
    set_bus(&new, "run");
    let mut c = masters[0].conn();
    wait_until(
        "the old master to redirect",
        Duration::from_secs(30),
        || {
            let r = c.cmd(&["SET", &key, "late"]);
            assert!(!r.is_ok(), "acknowledged:\n{}", masters[0].log());
            r.err().is_some_and(|e| e.starts_with("MOVED "))
        },
    );
    assert_eq!(new.conn().cmd(&["GET", &key]).text(), "new");
}

/// A master of a cluster whose nodes are all up serves soon after a start:
/// they all say that its slots are its own, and nothing is waited for. The
/// quickest of five, so that a busy machine does not decide.
#[test]
fn a_master_restarted_among_nodes_that_are_up_serves_at_once() {
    let (mut masters, _replicas, ranges) = form_with_replicas(3, &["--aof"]);
    let key = key_in(ranges[0].0..=ranges[0].1, "soon");
    let mut quickest = Duration::MAX;
    for i in 0..5 {
        masters[0].restart();
        let up = Instant::now();
        let r = cmd_when_serving(&mut masters[0].conn(), &["SET", &key, "v"]);
        assert!(r.is_ok(), "{r:?}");
        assert!(up.elapsed() < Duration::from_secs(20), "{:?}", up.elapsed());
        let log = masters[0].log();
        let checks: Vec<&str> = log
            .lines()
            .filter(|l| l.contains("is over after"))
            .collect();
        assert_eq!(checks.len(), i + 1, "{log}");
        if checks[i].contains("every other node says that its slots are its own") {
            let ms = checks[i].split("is over after ").nth(1).unwrap();
            let ms = ms.split(' ').next().unwrap().parse().unwrap();
            quickest = quickest.min(Duration::from_millis(ms));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    assert!(
        quickest < Duration::from_secs(1),
        "{quickest:?}\n{}",
        masters[0].log()
    );
}

/// A node with no other to ask serves from its first answer on, and so does
/// one that has been reset and given slots.
#[test]
fn a_cluster_of_one_node_serves_from_its_first_answer() {
    let (mut nodes, _) = form_cluster_of(vec![Node::start(&["--aof"])]);
    assert!(nodes[0].conn().cmd(&["SET", "k", "v"]).is_ok());
    nodes[0].restart();
    assert_eq!(nodes[0].conn().cmd(&["GET", "k"]).text(), "v");
    assert!(nodes[0].conn().cmd(&["SET", "k", "v"]).is_ok());

    let (mut nodes, _) = form_cluster(3);
    nodes[0].restart();
    let mut c = nodes[0].conn();
    assert!(c.cmd(&["CLUSTER", "RESET"]).is_ok());
    let r = c.cmd(&["CLUSTER", "ADDSLOTSRANGE", "0", "16383"]);
    assert!(r.is_ok(), "{r:?}");
    assert!(c.cmd(&["SET", "k", "v"]).is_ok());
}

/// Every node of a cluster started at once: they answer each other while
/// they wait themselves, and each master serves soon after the last is up.
#[test]
fn a_cluster_started_whole_serves_soon() {
    let (mut masters, mut replicas, ranges) = form_with_replicas(3, &["--aof"]);
    let mut all: Vec<Node> = masters.drain(..).chain(replicas.drain(..)).collect();
    // Each knows the others when it starts.
    wait_cluster_ok(&all.iter().collect::<Vec<_>>(), 6);
    for n in &mut all {
        n.kill();
    }
    for n in &mut all {
        n.spawn();
    }
    let up = Instant::now();
    for (n, range) in all.iter().zip(&ranges) {
        let key = key_in(range.0..=range.1, "whole");
        let r = cmd_when_serving(&mut n.conn(), &["SET", &key, "v"]);
        assert!(r.is_ok(), "{r:?}\n{}", n.log());
    }
    eprintln!(
        "every master serves {:?} after the last start",
        up.elapsed()
    );
}

/// A master alone of three serves nothing while no other is up: a majority
/// may have elected its replica. It serves once a second one is. With
/// `cluster-require-full-coverage no`, where it serves its slots cut off
/// from the others too, it does after two node timeouts.
#[test]
fn a_master_started_without_a_majority_waits_for_it() {
    for full_coverage in ["yes", "no"] {
        let extra = ["--aof", "--cluster-require-full-coverage", full_coverage];
        let (mut nodes, ranges) = form_cluster_of((0..3).map(|_| Node::start(&extra)).collect());
        let key = key_in(ranges[0].0..=ranges[0].1, "alone");
        for n in &mut nodes {
            n.kill();
        }
        let started = Instant::now();
        nodes[0].spawn();
        let mut c = nodes[0].conn();
        let two_timeouts = Duration::from_millis(2 * NODE_TIMEOUT_MS);
        if full_coverage == "no" {
            let r = cmd_when_serving(&mut c, &["SET", &key, "v"]);
            assert!(r.is_ok(), "{r:?}");
            assert!(started.elapsed() >= two_timeouts, "{:?}", started.elapsed());
            continue;
        }
        while started.elapsed() < two_timeouts + Duration::from_secs(2) {
            let r = c.cmd(&["SET", &key, "v"]);
            assert_eq!(r, Resp::Error(NOT_YET.into()));
            std::thread::sleep(Duration::from_millis(50));
        }
        nodes[1].spawn();
        nodes[2].spawn();
        for (n, range) in nodes.iter().zip(&ranges) {
            let key = key_in(range.0..=range.1, "alone");
            let r = cmd_when_serving(&mut n.conn(), &["SET", &key, "v"]);
            assert!(r.is_ok(), "{r:?}\n{}", n.log());
        }
    }
}

/// A replica that is gone for good does not keep its master from serving
/// after a start: it is waited for two seconds at most.
#[test]
fn a_master_started_without_its_replica_serves() {
    let (mut masters, mut replicas, _) = form_with_replicas(1, &["--aof"]);
    replicas[0].kill();
    masters[0].restart();
    let r = cmd_when_serving(&mut masters[0].conn(), &["SET", "k", "v"]);
    assert!(r.is_ok(), "{r:?}");
    let log = masters[0].log();
    assert!(
        log.contains("as far as the nodes that answered know"),
        "{log}"
    );
}
