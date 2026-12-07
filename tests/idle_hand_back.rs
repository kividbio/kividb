#![allow(clippy::disallowed_methods)]
//! The builds with mimalloc (lua, full): once the server has been quiet for
//! two seconds after it was busy, every worker thread hands its free
//! mimalloc pages back
//! (`src/give_back.rs`). After hundreds of connections that each had large
//! replies waiting have closed, the server's RSS falls without another
//! command; with `allocator-give-back no`, a `MEMORY PURGE` brings it down.
//! Real `kividb` processes, on both I/O models where io_uring exists, or the
//! one `KIVIDB_TEST_IO_MODEL` names.
#![cfg(all(target_os = "linux", feature = "mimalloc"))]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

mod common;
use common::start_verified;

/// Suite 58's `10k-mixed-conns`: values of 1.5 to 12 KB, spread. Replies
/// that hold copies of them are what the connections leave behind.
const KEYS: usize = 10_000;
const VALUE_MIN: usize = 1_536;
const VALUE_SPREAD: usize = 10_752;
const CONNS: usize = 500;
const GETS: usize = 20;
const ROUNDS: usize = 3;

fn io_models() -> &'static [&'static str] {
    match std::env::var("KIVIDB_TEST_IO_MODEL").as_deref() {
        Ok("tokio") => &["tokio"],
        Ok("uring") => &["uring"],
        _ => &["tokio", "uring"],
    }
}

/// A directory of its own for each server: nothing loaded at start.
fn fresh_dir() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "kividb-idle-hand-back-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn spawn(port: u16, model: &str, give_back: &str) -> Child {
    Command::new(env!("CARGO_BIN_EXE_kividb"))
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--threads",
            "4",
            "--io-model",
            model,
            "--allocator-give-back",
            give_back,
        ])
        .arg("--dir")
        .arg(fresh_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("could not start kividb")
}

/// The server's resident set, in bytes.
fn rss(pid: u32) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let kb: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .unwrap()
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .unwrap();
    kb * 1024
}

fn command(args: &[&str]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        out.extend_from_slice(format!("${}\r\n{}\r\n", a.len(), a).as_bytes());
    }
    out
}

/// Read one reply, whole, and give back its first line.
fn read_reply(r: &mut BufReader<TcpStream>) -> String {
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    if let Some(len) = line.strip_prefix('$') {
        let len: i64 = len.trim().parse().unwrap();
        if len >= 0 {
            let mut data = vec![0u8; len as usize + 2];
            r.read_exact(&mut data).unwrap();
        }
    }
    line
}

fn connect(port: u16) -> (TcpStream, BufReader<TcpStream>) {
    let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let r = BufReader::new(s.try_clone().unwrap());
    (s, r)
}

/// `KEYS` values of 1.5 to 12 KB, pipelined.
fn load(port: u16) {
    let (mut s, mut r) = connect(port);
    let value = "x".repeat(VALUE_MIN + VALUE_SPREAD);
    for chunk in (0..KEYS).collect::<Vec<_>>().chunks(100) {
        let mut out = Vec::new();
        for i in chunk {
            let len = VALUE_MIN + i * 7_919 % VALUE_SPREAD;
            out.extend(command(&["SET", &format!("k:{i}"), &value[..len]]));
        }
        s.write_all(&out).unwrap();
        for _ in chunk {
            assert_eq!(read_reply(&mut r), "+OK\r\n");
        }
    }
}

/// `ROUNDS` times: `CONNS` connections at once, `GETS` GETs sent on each
/// before any reply is read, every reply read, all closed.
fn connections(port: u16) {
    for round in 0..ROUNDS {
        let mut conns: Vec<_> = (0..CONNS).map(|_| connect(port)).collect();
        for (n, (s, _)) in conns.iter_mut().enumerate() {
            let mut out = Vec::new();
            for g in 0..GETS {
                out.extend(command(&[
                    "GET",
                    &format!("k:{}", (round * 7 + n * 31 + g * 101) % KEYS),
                ]));
            }
            s.write_all(&out).unwrap();
        }
        for (_, r) in conns.iter_mut() {
            for _ in 0..GETS {
                assert!(read_reply(r).starts_with('$'));
            }
        }
    }
}

/// Wait up to `secs` for the server's RSS to fall to `bound`; what it is
/// then. Nothing is sent to the server meanwhile.
fn rss_falls_to(pid: u32, bound: u64, secs: u64) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut now = rss(pid);
    while now > bound && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(100));
        now = rss(pid);
    }
    now
}

/// `field` of `INFO memory`, asked on the connection `s`, `r`.
fn info_on(s: &mut TcpStream, r: &mut BufReader<TcpStream>, field: &str) -> u64 {
    s.write_all(&command(&["INFO", "memory"])).unwrap();
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    let len: usize = line.trim().trim_start_matches('$').parse().unwrap();
    let mut body = vec![0u8; len + 2];
    r.read_exact(&mut body).unwrap();
    String::from_utf8_lossy(&body)
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{field}:")))
        .map(|v| v.trim().parse().unwrap())
        .unwrap_or_else(|| panic!("no {field} in INFO memory"))
}

fn info_field(port: u16, field: &str) -> u64 {
    let (mut s, mut r) = connect(port);
    info_on(&mut s, &mut r, field)
}

/// Wait until the server has freed what the connections held: the bytes it
/// has allocated (`used_memory`, asked on the connection `s`, `r`) are back
/// within `SLACK` of `used`, what they were before the connections. A
/// worker closes a connection after the client has, and frees its buffers
/// then; what a worker frees after it handed back stays in its heap until
/// the next hand-back. So `MEMORY PURGE` comes after the last of them is
/// freed, as the idle hand-back does (two seconds after the burst).
fn wait_for_the_connections_to_be_freed(
    s: &mut TcpStream,
    r: &mut BufReader<TcpStream>,
    used: u64,
) {
    /// What the server allocates beyond `used` for the one connection that
    /// is open and the replies that were sent.
    const SLACK: u64 = 4 << 20;
    let deadline = Instant::now() + Duration::from_secs(30);
    while info_on(s, r, "used_memory") > used + SLACK {
        assert!(
            Instant::now() < deadline,
            "the server still holds the connections' memory 30 s after the test closed them"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Load, settle, and run the connections: RSS before them and after, and
/// the bytes the server has allocated (`used_memory`) before them.
fn burst(pid: u32, port: u16) -> (u64, u64, u64) {
    load(port);
    thread::sleep(Duration::from_secs(2));
    let before = rss(pid);
    let used = info_field(port, "used_memory");
    connections(port);
    let after = rss(pid);
    let grew = after.saturating_sub(before);
    // Far more than the noise, so that the test cannot pass vacuously.
    assert!(
        grew >= 32 << 20,
        "RSS grew by only {grew} bytes for the connections"
    );
    (before, after, used)
}

/// One test at a time when both run in one process (`cargo test`): each
/// opens 500 connections, which together would come near the process's
/// limit of open files. Under nextest each test is a process of its own.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn idle_workers_hand_their_free_pages_back() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for model in io_models() {
        let (mut child, port) = start_verified(|port| spawn(port, model, "yes"));
        let pid = child.id();
        let (before, after, _) = burst(pid, port);
        // Read at once: the workers hand back two seconds after the burst.
        let trims_before = info_field(port, "allocator_trims");
        let bound = before + (after - before) / 3;
        let now = rss_falls_to(pid, bound, 20);
        let trims = info_field(port, "allocator_trims");
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            now <= bound,
            "{model}: RSS {before} before the connections, {after} after, {now} once idle"
        );
        assert!(
            trims > trims_before,
            "{model}: allocator_trims {trims_before} after the burst, {trims} once idle"
        );
    }
}

#[test]
fn memory_purge_hands_back_on_every_worker() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for model in io_models() {
        let (mut child, port) = start_verified(|port| spawn(port, model, "no"));
        let pid = child.id();
        let (before, after, used) = burst(pid, port);
        let (mut s, mut r) = connect(port);
        wait_for_the_connections_to_be_freed(&mut s, &mut r, used);
        s.write_all(&command(&["MEMORY", "PURGE"])).unwrap();
        assert_eq!(read_reply(&mut r), "+OK\r\n");
        // The workers hand back at once, each on its own heap, and mimalloc
        // returns the memory of its arenas to the system one thread at a
        // time: a thread whose turn comes while another is at it leaves its
        // memory to the next purge. So some of the growth can stay (up to
        // 30% in runs on a loaded machine, little on an idle one); workers
        // that hand back nothing leave most of it.
        let bound = before + (after - before) / 3;
        let now = rss_falls_to(pid, bound, 10);
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            now <= bound,
            "{model}: RSS {before} before the connections, {after} after, {now} after MEMORY PURGE"
        );
    }
}
