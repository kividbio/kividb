#![allow(clippy::disallowed_methods)]
// tests/connection_turns.rs
//
// Every connection has its turn: with several hundred busy connections on
// one worker thread, none waits while others are served many times over.
// Counted in replies, not in time, so that a slow machine changes nothing.
//
// And that a busy worker, which writes the replies of the requests that are
// ready together, writes each client's in their place: before what the client
// is told of a change made after its request ran, and none left out, however
// a client splits its requests and wherever its socket fills.
//
// Each test runs a real `kividb`.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;
use common::start_verified;

/// More than one worker's queue has places for (256 on the Tokio runtime).
const CONNECTIONS: usize = 600;
/// Replies counted, once every connection has had its first.
const REPLIES: usize = CONNECTIONS * 100;
/// How many replies the others may get while one connection waits for its
/// own, in rounds of all the connections.
const ROUNDS: usize = 3;

/// A server, with one worker unless told otherwise, ended when dropped.
struct Server {
    child: std::process::Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    fn start(io_model: &str) -> Self {
        Self::with_workers(io_model, 1)
    }

    fn with_workers(io_model: &str, workers: usize) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (child, port) = start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .current_dir(dir.path())
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--threads", &workers.to_string(), "--io-model", io_model])
                .args(["--save", ""])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("could not start kividb")
        });
        Server {
            child,
            port,
            _dir: dir,
        }
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_nodelay(true).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        stream
    }

    /// Clients that send `PING` after `PING`, until `stop`: the worker does
    /// not sleep while they do.
    fn keep_busy(&self, clients: usize, stop: &Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
        let mut clients: Vec<TcpStream> = (0..clients).map(|_| self.connect()).collect();
        let stop = Arc::clone(stop);
        std::thread::spawn(move || {
            let mut pong = [0u8; 7];
            while !stop.load(Ordering::Relaxed) {
                for client in &mut clients {
                    client.write_all(b"PING\r\n").unwrap();
                }
                for client in &mut clients {
                    client.read_exact(&mut pong).unwrap();
                    assert_eq!(&pong, b"+PONG\r\n");
                }
            }
        })
    }
}

/// `CONNECTIONS` clients that each send a `PING` as soon as the last is
/// answered: the most replies that came between a `PING` and its answer.
fn longest_wait(io_model: &str) -> usize {
    let server = Server::start(io_model);
    let mut clients: Vec<TcpStream> = (0..CONNECTIONS)
        .map(|_| {
            let stream = server.connect();
            stream.set_nonblocking(true).unwrap();
            stream
        })
        .collect();
    let mut sent_at = vec![0usize; CONNECTIONS];
    for client in &mut clients {
        client.write_all(b"PING\r\n").unwrap();
    }
    let (mut replies, mut longest) = (0usize, 0usize);
    // Until the server has accepted every connection and answered it once,
    // nothing is counted: `counted_from` is where the count starts.
    let (mut unanswered, mut counted_from) = (CONNECTIONS, usize::MAX);
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut buffer = [0u8; 64];
    while replies < counted_from.saturating_add(REPLIES) {
        assert!(Instant::now() < deadline, "{replies} replies in 120 s");
        for (client, sent_at) in clients.iter_mut().zip(&mut sent_at) {
            match client.read(&mut buffer) {
                Ok(n) => assert_eq!(&buffer[..n], b"+PONG\r\n"),
                Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                Err(e) => panic!("{e}"),
            }
            replies += 1;
            if *sent_at == 0 {
                unanswered -= 1;
                if unanswered == 0 {
                    counted_from = replies + CONNECTIONS * ROUNDS;
                }
            }
            if replies > counted_from {
                longest = longest.max(replies - *sent_at);
            }
            *sent_at = replies;
            client.write_all(b"PING\r\n").unwrap();
        }
    }
    longest
}

fn check(io_model: &str) {
    let longest = longest_wait(io_model);
    eprintln!("{io_model}: {longest} replies, {CONNECTIONS} connections");
    assert!(
        longest <= CONNECTIONS * ROUNDS,
        "a connection waited while {longest} replies went to {CONNECTIONS} connections"
    );
}

#[test]
fn every_connection_has_its_turn_on_tokio() {
    check("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn every_connection_has_its_turn_on_io_uring() {
    check("uring");
}

/// A line the server sent, without its end.
fn line(from: &mut BufReader<TcpStream>) -> String {
    let mut line = String::new();
    from.read_line(&mut line).unwrap();
    assert!(line.ends_with("\r\n"), "{line:?}");
    line.truncate(line.len() - 2);
    line
}

/// A client that tracks a key reads it while another writes it. If what it
/// was sent is not the last value, it is told so, and after that reply, not
/// before it: a client that caches what it reads would keep the old value.
/// The values end in `padding`: large ones are written from where they are, a
/// small one's reply before them in the same read.
fn invalidations_follow_the_reply(io_model: &str, padding: usize, times: usize) {
    let padding = "x".repeat(padding);
    let server = Server::start(io_model);
    let stop = Arc::new(AtomicBool::new(false));
    let busy = server.keep_busy(60, &stop);
    let mut reader = server.connect();
    let mut from_reader = BufReader::new(reader.try_clone().unwrap());
    let mut writer = server.connect();
    let mut from_writer = BufReader::new(writer.try_clone().unwrap());
    reader
        .write_all(b"HELLO 3\r\nCLIENT TRACKING ON\r\nPING\r\n")
        .unwrap();
    while line(&mut from_reader) != "+PONG" {}
    let mut raced = 0;
    for i in 0..times {
        // In turn first, so that each comes before the other now and then.
        let value = format!("{i}{padding}");
        let set = format!(
            "*3\r\n$3\r\nSET\r\n$3\r\nkey\r\n${}\r\n{value}\r\n",
            value.len()
        );
        if i % 2 == 0 {
            reader.write_all(b"GET key\r\n").unwrap();
            writer.write_all(set.as_bytes()).unwrap();
        } else {
            writer.write_all(set.as_bytes()).unwrap();
            reader.write_all(b"GET key\r\n").unwrap();
        }
        assert_eq!(line(&mut from_writer), "+OK");
        reader.write_all(b"PING\r\n").unwrap();
        // The value read, and whether the key was said to have changed after
        // that.
        let (mut read, mut told_after) = (None, false);
        loop {
            let first = line(&mut from_reader);
            match first.as_bytes()[0] {
                b'+' => break,
                b'_' => read = Some(None),
                b'$' => read = Some(Some(line(&mut from_reader))),
                b'>' => {
                    // `>2`, `$10`, `invalidate`, `*1`, `$3`, `key`.
                    for _ in 0..5 {
                        line(&mut from_reader);
                    }
                    told_after = read.is_some();
                }
                _ => panic!("{first}"),
            }
        }
        let read = read.expect("no reply to GET");
        if read != Some(value) {
            raced += 1;
            assert!(told_after, "an older value read after {i}, and not told");
        }
    }
    assert!(raced > 0, "the two commands never met");
    stop.store(true, Ordering::Relaxed);
    busy.join().unwrap();
}

#[test]
fn invalidations_follow_the_reply_on_tokio() {
    invalidations_follow_the_reply("tokio", 0, 4000);
    invalidations_follow_the_reply("tokio", 100_000, 1000);
}

#[cfg(target_os = "linux")]
#[test]
fn invalidations_follow_the_reply_on_io_uring() {
    invalidations_follow_the_reply("uring", 0, 4000);
    invalidations_follow_the_reply("uring", 100_000, 1000);
}

/// Pipelines cut at every kind of place, with keys and values of lengths that
/// take one to six digits, and replies that fill the socket of a client that
/// does not read: every reply comes, whole and in its place.
fn pipelines_are_answered_whole(io_model: &str) {
    let server = Server::start(io_model);
    let stop = Arc::new(AtomicBool::new(false));
    let busy = server.keep_busy(60, &stop);
    let clients: Vec<_> = (0..4usize)
        .map(|c| {
            let mut stream = server.connect();
            std::thread::spawn(move || {
                let lengths = [0, 1, 9, 10, 99, 100, 101, 999, 1000, 1001, 40_000, 200_000];
                let (mut requests, mut replies) = (Vec::new(), Vec::new());
                for round in 0..6 {
                    for (i, &len) in lengths.iter().enumerate() {
                        let key = format!("{c}:{i}:{}", "k".repeat(len.min(1200)));
                        let value = vec![b'a' + ((round + i) % 26) as u8; len];
                        for part in [b"SET".as_slice(), key.as_bytes(), &value] {
                            if part == b"SET" {
                                requests.extend_from_slice(b"*3\r\n");
                            }
                            requests.extend_from_slice(format!("${}\r\n", part.len()).as_bytes());
                            requests.extend_from_slice(part);
                            requests.extend_from_slice(b"\r\n");
                        }
                        replies.extend_from_slice(b"+OK\r\n");
                        requests.extend_from_slice(
                            format!("*2\r\n$3\r\nGET\r\n${}\r\n{key}\r\n", key.len()).as_bytes(),
                        );
                        replies.extend_from_slice(format!("${len}\r\n").as_bytes());
                        replies.extend_from_slice(&value);
                        replies.extend_from_slice(b"\r\n");
                    }
                }
                let mut sender = stream.try_clone().unwrap();
                let sending = std::thread::spawn(move || {
                    let (mut at, mut step) = (0, 1);
                    while at < requests.len() {
                        let to = requests.len().min(at + step);
                        sender.write_all(&requests[at..to]).unwrap();
                        at = to;
                        // 1 to 6,000 bytes at a time, in no pattern.
                        step = (step * 7919 + 13) % 6000 + 1;
                    }
                });
                std::thread::sleep(Duration::from_millis(300));
                let mut got = vec![0; replies.len()];
                stream.read_exact(&mut got).unwrap();
                sending.join().unwrap();
                assert!(got == replies, "client {c} was answered otherwise");
            })
        })
        .collect();
    for client in clients {
        client.join().unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    busy.join().unwrap();
}

#[test]
fn pipelines_are_answered_whole_on_tokio() {
    pipelines_are_answered_whole("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn pipelines_are_answered_whole_on_io_uring() {
    pipelines_are_answered_whole("uring");
}

/// A client that sends without a pause and reads what it is sent is closed
/// by `CLIENT KILL`, though there is always more of it to read.
fn a_client_that_never_stops_is_killed(io_model: &str) {
    let server = Server::start(io_model);
    let stop = Arc::new(AtomicBool::new(false));
    let busy = server.keep_busy(60, &stop);
    for _ in 0..5 {
        let client = server.connect();
        let id = {
            (&client).write_all(b"CLIENT ID\r\n").unwrap();
            line(&mut BufReader::new(client.try_clone().unwrap()))[1..].to_string()
        };
        let mut sender = client.try_clone().unwrap();
        let sending = std::thread::spawn(move || {
            let pings = b"PING\r\n".repeat(20);
            while sender.write_all(&pings).is_ok() {}
        });
        let socket = client.try_clone().unwrap();
        let mut reader = client;
        let reading = std::thread::spawn(move || {
            let mut buffer = [0u8; 65536];
            while matches!(reader.read(&mut buffer), Ok(n) if n > 0) {}
        });
        std::thread::sleep(Duration::from_millis(100));
        let mut other = BufReader::new(server.connect());
        other
            .get_mut()
            .write_all(format!("CLIENT KILL ID {id}\r\n").as_bytes())
            .unwrap();
        assert_eq!(line(&mut other), ":1");
        let deadline = Instant::now() + Duration::from_secs(20);
        // The end of what it reads tells that it is closed. Its sender may be
        // held in a write that nobody takes from: it is let go afterwards.
        while !reading.is_finished() {
            assert!(
                Instant::now() < deadline,
                "still served 20 s after the kill"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        reading.join().unwrap();
        let _ = socket.shutdown(std::net::Shutdown::Both);
        sending.join().unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    busy.join().unwrap();
}

#[test]
fn a_client_that_never_stops_is_killed_on_tokio() {
    a_client_that_never_stops_is_killed("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_client_that_never_stops_is_killed_on_io_uring() {
    a_client_that_never_stops_is_killed("uring");
}

/// A client that does not read is closed by `CLIENT KILL` while a large
/// reply to it is under way, and one whose small replies wait behind it.
fn a_client_with_a_large_reply_under_way_is_killed(io_model: &str) {
    let server = Server::start(io_model);
    let stop = Arc::new(AtomicBool::new(false));
    let busy = server.keep_busy(60, &stop);
    let mut other = BufReader::new(server.connect());
    let value = vec![b'v'; 30_000_000];
    other
        .get_mut()
        .write_all(format!("*3\r\n$3\r\nSET\r\n$1\r\nv\r\n${}\r\n", value.len()).as_bytes())
        .unwrap();
    other.get_mut().write_all(&value).unwrap();
    other.get_mut().write_all(b"\r\n").unwrap();
    assert_eq!(line(&mut other), "+OK");
    for requests in ["GET v\r\n", "PING\r\nGET v\r\nPING\r\nGET v\r\n"] {
        let mut client = server.connect();
        client.write_all(b"CLIENT ID\r\n").unwrap();
        let id = line(&mut BufReader::new(client.try_clone().unwrap()))[1..].to_string();
        client.write_all(requests.as_bytes()).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        other
            .get_mut()
            .write_all(format!("CLIENT KILL ID {id}\r\n").as_bytes())
            .unwrap();
        assert_eq!(line(&mut other), ":1");
        // What had reached this side is read, and then the end.
        let mut left = 0;
        let mut buffer = vec![0u8; 1 << 20];
        while let Ok(n) = client.read(&mut buffer) {
            if n == 0 {
                break;
            }
            left += n;
        }
        assert!(left < value.len(), "the whole reply came after the kill");
        other.get_mut().write_all(b"PING\r\n").unwrap();
        assert_eq!(line(&mut other), "+PONG");
    }
    stop.store(true, Ordering::Relaxed);
    busy.join().unwrap();
}

#[test]
fn a_client_with_a_large_reply_under_way_is_killed_on_tokio() {
    a_client_with_a_large_reply_under_way_is_killed("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_client_with_a_large_reply_under_way_is_killed_on_io_uring() {
    a_client_with_a_large_reply_under_way_is_killed("uring");
}

/// Whoever reads the answer to `CLIENT KILL` finds the killed connection
/// ended, as with Redis: a client looks at its socket before it uses it.
#[cfg(target_os = "linux")]
fn a_kill_is_answered_when_the_connection_has_ended(io_model: &str) {
    const KILLS: usize = 300;
    let server = Server::with_workers(io_model, 4);
    let mut killer = BufReader::new(server.connect());
    let mut open = 0;
    for turn in 0..KILLS {
        let mut victim = BufReader::new(server.connect());
        victim.get_mut().write_all(b"CLIENT ID\r\n").unwrap();
        let id = line(&mut victim)[1..].to_string();
        let (kill, answer) = if turn % 2 == 0 {
            (format!("CLIENT KILL ID {id}\r\n"), ":1")
        } else {
            let address = victim.get_ref().local_addr().unwrap();
            (format!("CLIENT KILL {address}\r\n"), "+OK")
        };
        victim.get_ref().set_nonblocking(true).unwrap();
        killer.get_mut().write_all(kill.as_bytes()).unwrap();
        assert_eq!(line(&mut killer), answer);
        match victim.get_mut().read(&mut [0u8; 16]) {
            Ok(0) => {}
            Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => open += 1,
            other => panic!("read from a killed connection: {other:?}"),
        }
    }
    // The kernel may put off handing the end over, on a busy machine.
    assert!(open <= KILLS / 50, "{open} of {KILLS} still open");
}

#[cfg(target_os = "linux")]
#[test]
fn a_kill_is_answered_when_the_connection_has_ended_on_tokio() {
    a_kill_is_answered_when_the_connection_has_ended("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_kill_is_answered_when_the_connection_has_ended_on_io_uring() {
    a_kill_is_answered_when_the_connection_has_ended("uring");
}

/// A kill of a client that is leaving does nothing to one that connects
/// meanwhile, and may be given the descriptor the first had.
fn a_kill_ends_no_other_connection(io_model: &str) {
    let server = Arc::new(Server::with_workers(io_model, 4));
    let stop = Arc::new(AtomicBool::new(false));
    let bystanders: Vec<_> = (0..3)
        .map(|_| {
            let (server, stop) = (Arc::clone(&server), Arc::clone(&stop));
            std::thread::spawn(move || {
                let mut served = 0;
                while !stop.load(Ordering::Relaxed) {
                    let mut client = BufReader::new(server.connect());
                    for _ in 0..3 {
                        client.get_mut().write_all(b"PING\r\n").unwrap();
                        assert_eq!(line(&mut client), "+PONG");
                    }
                    served += 1;
                }
                served
            })
        })
        .collect();
    let mut killer = BufReader::new(server.connect());
    for _ in 0..2_000 {
        let mut leaving = BufReader::new(server.connect());
        leaving.get_mut().write_all(b"CLIENT ID\r\n").unwrap();
        let id = line(&mut leaving)[1..].to_string();
        drop(leaving);
        killer
            .get_mut()
            .write_all(format!("CLIENT KILL ID {id}\r\n").as_bytes())
            .unwrap();
        // It may have left already.
        assert!([":0", ":1"].contains(&line(&mut killer).as_str()));
    }
    stop.store(true, Ordering::Relaxed);
    for bystander in bystanders {
        assert!(bystander.join().unwrap() > 0);
    }
}

#[test]
fn a_kill_ends_no_other_connection_on_tokio() {
    a_kill_ends_no_other_connection("tokio");
}

#[cfg(target_os = "linux")]
#[test]
fn a_kill_ends_no_other_connection_on_io_uring() {
    a_kill_ends_no_other_connection("uring");
}
