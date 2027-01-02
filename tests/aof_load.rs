// tests/aof_load.rs
//
// A start from an append-only file, which is read record by record: what is loaded,
// and a file that changes while it is read. And a checkpoint after it, which adds the
// log to the old log of one that did not finish.
#![allow(clippy::disallowed_methods)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server(Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn server(dir: &Path, port: u16) -> Command {
    let mut server = Command::new(env!("CARGO_BIN_EXE_kividb"));
    server
        .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
        .args(["--threads", "2", "--appendonly", "yes"])
        .current_dir(dir);
    server
}

fn start(dir: &Path) -> Server {
    let (child, port) = common::start_verified(|port| {
        server(dir, port)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    });
    Server(child, port)
}

impl Server {
    /// A reply of one line, or of a length and as many bytes.
    fn cmd(&self, args: &[&[u8]]) -> Vec<u8> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.1)).unwrap();
        stream.write_all(&record(args)).unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let Some(len) = line.strip_prefix('$') else {
            return line.trim_end().as_bytes().to_vec();
        };
        let mut value = vec![0; len.trim_end().parse().unwrap()];
        reader.read_exact(&mut value).unwrap();
        value
    }
}

fn record(args: &[&[u8]]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for arg in args {
        out.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
        out.extend_from_slice(arg);
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Records longer than what is read of a log at once, among short ones, and a record
/// that is cut short, which is cut off.
#[test]
fn records_of_any_length_are_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("appendonly.aof");
    let long: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
    let mut whole = Vec::new();
    for i in 0..3 {
        for j in 0..20_000 {
            whole.extend(record(&[b"INCR", format!("n{}", (i + j) % 100).as_bytes()]));
        }
        whole.extend(record(&[b"SET", format!("long{i}").as_bytes(), &long]));
    }
    let many: Vec<String> = (0..200_000).map(|i| format!("m{i}")).collect();
    let mut add: Vec<&[u8]> = vec![b"SADD", b"set"];
    add.extend(many.iter().map(|member| member.as_bytes()));
    whole.extend(record(&add));
    let torn = record(&[b"SET", b"torn", &long]);
    std::fs::write(&log, [&whole[..], &torn[..torn.len() / 2]].concat()).unwrap();

    let server = start(dir.path());
    assert_eq!(server.cmd(&[b"DBSIZE"]), b":104");
    assert_eq!(server.cmd(&[b"GET", b"n7"]), b"600");
    for key in [&b"long0"[..], b"long1", b"long2"] {
        assert!(server.cmd(&[b"GET", key]) == long);
    }
    assert_eq!(server.cmd(&[b"SCARD", b"set"]), b":200000");
    assert_eq!(server.cmd(&[b"EXISTS", b"torn"]), b":0");
    assert_eq!(std::fs::metadata(&log).unwrap().len(), whole.len() as u64);
}

/// A log that loses its end while it is replayed: the start ends with what is wrong,
/// and not on what it had read by then.
#[test]
fn a_log_that_changes_while_it_is_replayed_ends_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("appendonly.aof");
    let value = [b'v'; 4000];
    let records = (0..2000).map(|i| record(&[b"SET", format!("k{i}").as_bytes(), &value]));
    std::fs::write(&log, records.collect::<Vec<_>>().concat()).unwrap();
    let out = dir.path().join("said");
    let to = std::fs::File::create(&out).unwrap();
    let mut child = server(dir.path(), common::free_port())
        .env("KIVIDB_TEST_REPLAY_DELAY_MS", "3")
        .stdout(to.try_clone().unwrap())
        .stderr(to)
        .spawn()
        .unwrap();
    // Gone through once by then, and being replayed.
    std::thread::sleep(Duration::from_millis(1500));
    let file = std::fs::OpenOptions::new().write(true).open(&log);
    file.unwrap().set_len(3 << 20).unwrap();
    let until = Instant::now() + Duration::from_secs(60);
    let ended = loop {
        match child.try_wait().unwrap() {
            Some(ended) => break ended,
            None if Instant::now() > until => {
                let _ = child.kill();
                panic!("it started");
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let said = std::fs::read_to_string(&out).unwrap();
    assert_eq!(ended.code(), Some(1), "{said}");
    assert!(said.contains("changed while it was read"), "{said}");
}

/// The most memory the server has held, in MiB.
#[cfg(target_os = "linux")]
fn most_memory(server: &Server) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{}/status", server.0.id())).unwrap();
    let most = status.lines().find_map(|l| l.strip_prefix("VmHWM:"));
    let kib = most.unwrap().trim().trim_end_matches(" kB");
    kib.parse::<u64>().unwrap() / 1024
}

/// Neither a start nor the checkpoint after it holds the log: with the old log of a
/// checkpoint that did not finish there, the log is added to it a part at a time. Killed
/// after that checkpoint, it starts with every key.
#[cfg(target_os = "linux")]
#[test]
fn a_checkpoint_after_one_that_did_not_finish_does_not_hold_the_log() {
    const LOG_MIB: usize = 400;
    let dir = tempfile::tempdir().unwrap();
    let old: Vec<u8> = (0..1000)
        .flat_map(|i| record(&[b"SET", format!("old{i}").as_bytes(), b"1"]))
        .collect();
    std::fs::write(dir.path().join("appendonly.aof.prev"), old).unwrap();
    let mut log = std::fs::File::create(dir.path().join("appendonly.aof")).unwrap();
    let value = vec![b'v'; 1 << 20];
    for i in 0..LOG_MIB {
        // Keys of a few MiB: what is above them is the log's.
        let key = format!("k{}", i % 4);
        log.write_all(&record(&[b"SET", key.as_bytes(), &value]))
            .unwrap();
        log.write_all(&record(&[b"INCR", b"n"])).unwrap();
    }
    drop(log);

    let server = start(dir.path());
    let started = most_memory(&server);
    assert!(started < LOG_MIB as u64 / 2, "a start took {started} MiB");
    assert_eq!(server.cmd(&[b"SET", b"new", b"1"]), b"+OK");
    assert!(server.cmd(&[b"BGREWRITEAOF"]).starts_with(b"+"));
    let until = Instant::now() + Duration::from_secs(60);
    while dir.path().join("appendonly.aof.prev").exists() {
        assert!(Instant::now() < until, "the checkpoint did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
    let after = most_memory(&server);
    assert!(after < LOG_MIB as u64 / 2, "a checkpoint took {after} MiB");
    assert_eq!(server.cmd(&[b"SET", b"last", b"1"]), b"+OK");
    drop(server);

    let server = start(dir.path());
    assert_eq!(server.cmd(&[b"DBSIZE"]), b":1007");
    assert_eq!(server.cmd(&[b"GET", b"n"]), format!("{LOG_MIB}").as_bytes());
    assert!(server.cmd(&[b"GET", b"k3"]) == value);
}
