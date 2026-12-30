// tests/on_disk_waits.rs
//
// A command that needs a value from disk waits for it off its thread: the
// connections it shares the thread with are served meanwhile, its own replies
// keep their order, and clients that need the same value share one read.
//
// `DEBUG TIER` (debug builds only) puts values on disk and says how long a read
// takes. One thread, so that a command that held it would hold everybody.
#![cfg(debug_assertions)]
#![allow(clippy::disallowed_methods)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a read takes here, and by when another client has its answer.
const SLOW: Duration = Duration::from_millis(1200);
const SOON: Duration = Duration::from_millis(600);

struct Server {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Conn(BufReader<TcpStream>);

impl Conn {
    fn send(&mut self, line: &str) {
        let args: Vec<&str> = line.split_whitespace().collect();
        let mut out = format!("*{}\r\n", args.len());
        for arg in args {
            out += &format!("${}\r\n{arg}\r\n", arg.len());
        }
        self.0.get_mut().write_all(out.as_bytes()).unwrap();
    }

    /// The next reply, on one line: a list as `[a b]`.
    fn read(&mut self) -> String {
        let mut line = String::new();
        assert!(self.0.read_line(&mut line).unwrap() > 0, "closed");
        let (kind, rest) = line.trim_end().split_at(1);
        match kind {
            "$" if rest == "-1" => "(nil)".into(),
            "$" => {
                let mut bytes = vec![0; rest.parse::<usize>().unwrap() + 2];
                self.0.read_exact(&mut bytes).unwrap();
                bytes.truncate(bytes.len() - 2);
                String::from_utf8(bytes).unwrap()
            }
            "*" if rest == "-1" => "(nil)".into(),
            "*" => {
                let n = rest.parse::<usize>().unwrap();
                let items: Vec<String> = (0..n).map(|_| self.read()).collect();
                format!("[{}]", items.join(" "))
            }
            _ => line.trim_end().trim_start_matches(['+', ':']).into(),
        }
    }

    fn cmd(&mut self, line: &str) -> String {
        self.send(line);
        self.read()
    }
}

impl Server {
    fn start(io: &str) -> Server {
        let dir = tempfile::tempdir().unwrap();
        let (child, port) = common::start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--enable-debug-command", "yes", "--threads", "1"])
                .args(["--io-model", io])
                .current_dir(dir.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        });
        Server {
            child,
            port,
            _dir: dir,
        }
    }

    fn conn(&self) -> Conn {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        Conn(BufReader::new(stream))
    }

    /// A server with these keys, of which `on_disk` are, and slow reads.
    fn with(io: &str, setup: &[&str], on_disk: &str) -> (Server, Conn) {
        let server = Server::start(io);
        let mut conn = server.conn();
        for line in setup {
            let reply = conn.cmd(line);
            assert!(!reply.starts_with('-'), "{line}: {reply}");
        }
        let n = on_disk.split_whitespace().count();
        let went = conn.cmd(&format!("DEBUG TIER DEMOTE {on_disk}"));
        assert_eq!(went, n.to_string());
        conn.cmd(&format!("DEBUG TIER SLOW {}", SLOW.as_millis()));
        (server, conn)
    }
}

fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["uring", "tokio"]
    } else {
        &["tokio"]
    }
}

#[test]
fn others_are_served_while_a_command_waits() {
    let commands: &[(&str, &str)] = &[
        ("GET a", "hello"),
        ("APPEND a !", "6"),
        ("MGET a b", "[hello here]"),
        #[cfg(feature = "lua")]
        ("EVAL return(redis.call('GET',KEYS[1])) 1 a", "hello"),
        // Known to be quick by now, so it runs on the connection's thread.
        #[cfg(feature = "lua")]
        ("EVAL return(redis.call('GET',KEYS[1])) 1 {t}a", "hello"),
    ];
    for io in io_models() {
        for (command, answer) in commands {
            let setup = ["SET a hello", "SET b here", "SET {t}a hello"];
            let (server, mut other) = Server::with(io, &setup, "a");
            let mut waiting = server.conn();
            if command.ends_with("{t}a") {
                for _ in 0..50 {
                    waiting.cmd(command);
                }
                assert_eq!(other.cmd("DEBUG TIER DEMOTE {t}a"), "1");
            }
            waiting.cmd("PING");
            let began = Instant::now();
            waiting.send(command);
            std::thread::sleep(Duration::from_millis(50));
            for _ in 0..20 {
                assert_eq!(other.cmd("GET b"), "here");
            }
            assert_eq!(other.cmd("SET c 1"), "OK");
            let took = began.elapsed();
            assert!(took < SOON, "{io}, {command}: others waited {took:?}");
            assert_eq!(waiting.read(), *answer, "{io}, {command}");
            assert!(began.elapsed() >= SLOW, "{io}, {command}: no wait");
        }
    }
}

#[test]
fn replies_keep_their_order() {
    for io in io_models() {
        let (server, _) = Server::with(io, &["SET a hello", "SET b here"], "a");
        let mut conn = server.conn();
        for line in ["GET b", "GET a", "SET a new", "GET a", "GET b", "ECHO end"] {
            conn.send(line);
        }
        let replies: Vec<String> = (0..6).map(|_| conn.read()).collect();
        assert_eq!(
            replies,
            ["here", "hello", "OK", "new", "here", "end"],
            "{io}"
        );
    }
}

#[test]
fn clients_that_need_one_value_share_its_read() {
    for io in io_models() {
        let (server, mut conn) = Server::with(io, &["SET a hello"], "a");
        let mut clients: Vec<Conn> = (0..10).map(|_| server.conn()).collect();
        let began = Instant::now();
        for client in &mut clients {
            client.send("GET a");
        }
        for client in &mut clients {
            assert_eq!(client.read(), "hello", "{io}");
        }
        assert!(began.elapsed() < SLOW * 2, "{io}: one after another");
        assert_eq!(conn.cmd("DEBUG TIER READS"), "1", "{io}");
        assert_eq!(conn.cmd("DEBUG TIER RECORDS"), "0", "{io}");
    }
}

#[test]
fn a_key_written_meanwhile_has_the_value_written() {
    for io in io_models() {
        for (write, then) in [
            ("SET a new", "new"),
            ("DEL a", "(nil)"),
            ("RENAME a b", "(nil)"),
        ] {
            let (server, mut other) = Server::with(io, &["SET a hello"], "a");
            let mut waiting = server.conn();
            waiting.send("GET a");
            std::thread::sleep(Duration::from_millis(100));
            let reply = other.cmd(write);
            assert!(!reply.starts_with('-'), "{io}, {write}: {reply}");
            assert_eq!(waiting.read(), then, "{io}, {write}");
            if write.starts_with("RENAME") {
                assert_eq!(other.cmd("GET b"), "hello", "{io}");
            }
            assert_eq!(other.cmd("DEBUG TIER RECORDS"), "0", "{io}, {write}");
        }
    }
}

/// The one that reads for the others goes: they still get the value.
#[test]
fn a_client_that_goes_leaves_nobody_waiting() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello"], "a");
        let mut first = server.conn();
        first.send("GET a");
        std::thread::sleep(Duration::from_millis(100));
        let mut second = server.conn();
        second.send("GET a");
        std::thread::sleep(Duration::from_millis(100));
        drop(first);
        assert_eq!(second.read(), "hello", "{io}");
        assert_eq!(other.cmd("GET a"), "hello", "{io}");
        assert_eq!(other.cmd("DEBUG TIER RECORDS"), "0", "{io}");
    }
}

/// A command that waits is one call, shown once, and blocks no one as a
/// blocking command does.
#[test]
fn a_command_that_waited_is_counted_once() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello", "CONFIG RESETSTAT"], "a");
        let mut watching = server.conn();
        watching.cmd("MONITOR");
        let mut waiting = server.conn();
        assert_eq!(waiting.cmd("GET a"), "hello", "{io}");
        // The next one is shown too.
        waiting.cmd("GET a");
        waiting.cmd("ECHO end");
        let mut shown = 0;
        loop {
            let line = watching.read();
            shown += line.contains("\"GET\"") as i32;
            if line.contains("\"ECHO\"") {
                break;
            }
        }
        assert_eq!(shown, 2, "{io}");
        let stats = other.cmd("INFO all");
        let of = |name: &str| {
            let line = stats.lines().find_map(|line| line.strip_prefix(name));
            line.unwrap_or("none").trim().to_string()
        };
        assert!(of("cmdstat_get:").starts_with("calls=2,"), "{io}: {stats}");
        assert_eq!(of("keyspace_hits:"), "2", "{io}");
        assert_eq!(of("total_error_replies:"), "0", "{io}");
        assert_eq!(of("blocked_clients:"), "0", "{io}");
    }
}

/// A blocking command served by a value from disk, and one that waits in line
/// behind it.
#[test]
fn blocking_commands_wait_for_the_disk_too() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["RPUSH a 1 2 3"], "a");
        let mut first = server.conn();
        first.send("BLPOP a 0");
        std::thread::sleep(Duration::from_millis(100));
        let mut second = server.conn();
        second.send("BLPOP a 0");
        // Both wait for one read, and one element each is theirs.
        let mut took = [first.read(), second.read()];
        took.sort();
        assert_eq!(took, ["[a 1]", "[a 2]"], "{io}");
        // Woken for a key whose value is on disk by the time it looks.
        let mut third = server.conn();
        third.send("BLPOP b 0");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(other.cmd("DEBUG TIER DEMOTE a"), "1", "{io}");
        assert_eq!(other.cmd("RENAME a b"), "OK", "{io}");
        assert_eq!(third.read(), "[b 3]", "{io}");
        assert_eq!(other.cmd("EXISTS a b"), "0", "{io}");
        assert_eq!(other.cmd("DEBUG TIER RECORDS"), "0", "{io}");
    }
}

/// A transaction runs alone: what its commands need is read back before it
/// starts, while everybody else is served, and it then runs whole.
#[test]
fn a_transaction_waits_before_it_starts() {
    for io in io_models() {
        let setup = ["SET a hello", "SET b here", "RPUSH l 1 2", "SET n 5"];
        let (server, mut other) = Server::with(io, &setup, "a l n");
        let mut conn = server.conn();
        for line in ["MULTI", "GET a", "INCR n", "LPOP l", "SET b new", "GET b"] {
            conn.cmd(line);
        }
        let began = Instant::now();
        conn.send("EXEC");
        conn.send("GET b");
        std::thread::sleep(Duration::from_millis(50));
        for _ in 0..20 {
            assert_eq!(other.cmd("GET b"), "here", "{io}: begun already");
        }
        let took = began.elapsed();
        assert!(took < SOON, "{io}: others waited {took:?}");
        assert_eq!(conn.read(), "[hello 6 1 OK new]", "{io}");
        assert_eq!(conn.read(), "new", "{io}");
        // All three at once.
        let took = began.elapsed();
        assert!(took >= SLOW && took < SLOW * 2, "{io}: {took:?}");
        assert_eq!(other.cmd("DEBUG TIER READS"), "3", "{io}");
    }
}

/// A watched key written while the transaction waits: none of it runs.
#[test]
fn a_transaction_that_waits_still_watches() {
    for io in io_models() {
        for (key, ran) in [("a", false), ("c", true)] {
            let (server, mut other) = Server::with(io, &["SET a hello", "SET b here"], "a");
            let mut conn = server.conn();
            for line in ["WATCH a", "MULTI", "APPEND a !", "SET b new"] {
                conn.cmd(line);
            }
            conn.send("EXEC");
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(other.cmd(&format!("SET {key} other")), "OK", "{io}");
            let (reply, a, b) = match ran {
                true => ("[6 OK]", "hello!", "new"),
                false => ("(nil)", "other", "here"),
            };
            assert_eq!(conn.read(), reply, "{io}, {key}");
            assert_eq!(other.cmd("GET a"), a, "{io}, {key}");
            assert_eq!(other.cmd("GET b"), b, "{io}, {key}");
        }
    }
}

/// What a transaction overwrites or deletes is not read, and a key is looked
/// for in the database selected by then.
#[test]
fn a_transaction_reads_only_what_it_needs() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello", "SET b here"], "a b");
        let mut conn = server.conn();
        let lines = [
            "MULTI",
            "SET a new EX 100",
            "DEL b",
            "SELECT 1",
            "GET b",
            "EXEC",
        ];
        let replies: Vec<String> = lines.iter().map(|line| conn.cmd(line)).collect();
        assert_eq!(replies[5], "[OK 1 OK (nil)]", "{io}");
        assert_eq!(conn.cmd("SELECT 0"), "OK");
        // Nor one that an earlier command of it replaces, nor any if a key it
        // watched has been written.
        assert_eq!(other.cmd("SET b here"), "OK");
        assert_eq!(other.cmd("DEBUG TIER DEMOTE a b"), "2");
        for line in ["MULTI", "SET a newer", "GET a", "MSET b 1", "GET b"] {
            conn.cmd(line);
        }
        assert_eq!(conn.cmd("EXEC"), "[OK newer OK 1]", "{io}");
        assert_eq!(other.cmd("DEBUG TIER DEMOTE a"), "1");
        for line in ["WATCH b", "MULTI", "GET a"] {
            conn.cmd(line);
        }
        assert_eq!(other.cmd("SET b 2"), "OK");
        assert_eq!(conn.cmd("EXEC"), "(nil)", "{io}");
        assert_eq!(other.cmd("DEL a"), "1");
        assert_eq!(other.cmd("DEBUG TIER READS"), "0", "{io}");
        assert_eq!(other.cmd("DEBUG TIER RECORDS"), "0", "{io}");
    }
}

/// The client closes its connection behind a transaction it has sent: it runs,
/// as it does when nothing it needs is on disk.
#[test]
fn a_transaction_sent_before_the_client_left_runs() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello", "SET b here"], "a");
        let mut conn = server.conn();
        for line in ["MULTI", "GET a", "SET b new"] {
            conn.cmd(line);
        }
        conn.send("EXEC");
        std::thread::sleep(Duration::from_millis(100));
        drop(conn);
        std::thread::sleep(SLOW + Duration::from_millis(300));
        assert_eq!(other.cmd("GET b"), "new", "{io}");
        assert_eq!(other.cmd("GET a"), "hello", "{io}");
    }
}

/// Whether the server answers, using no more of the CPU than it should while
/// nothing goes on, and how many reads it has begun.
fn at_rest(server: &Server, io: &str) -> i64 {
    let mut conn = server.conn();
    let reads = |conn: &mut Conn| conn.cmd("DEBUG TIER READS").parse::<i64>().unwrap();
    let before = reads(&mut conn);
    std::thread::sleep(Duration::from_millis(300));
    let after = reads(&mut conn);
    assert_eq!(after, before, "{io}: it goes on reading");
    after
}

/// A client woken for a value that is on disk goes, or is killed, while it is
/// read: the element is the next client's.
#[test]
fn a_woken_client_that_goes_leaves_the_element() {
    for io in io_models() {
        for killed in [false, true] {
            let (server, mut other) = Server::with(io, &["RPUSH a 1 2"], "a");
            let mut first = server.conn();
            let id = first.cmd("CLIENT ID");
            first.send("BLPOP b 0");
            std::thread::sleep(Duration::from_millis(100));
            let mut second = server.conn();
            second.send("BLPOP b 0");
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(other.cmd("RENAME a b"), "OK", "{io}");
            std::thread::sleep(Duration::from_millis(100));
            if killed {
                assert_eq!(other.cmd(&format!("CLIENT KILL ID {id}")), "1", "{io}");
            } else {
                drop(first);
            }
            assert_eq!(second.read(), "[b 1]", "{io}, killed: {killed}");
            assert_eq!(other.cmd("LRANGE b 0 -1"), "[2]", "{io}, killed: {killed}");
            assert!(at_rest(&server, io) <= 3, "{io}, killed: {killed}");
            assert!(other.cmd("INFO clients").contains("blocked_clients:0"));
        }
    }
}

/// The client that asked first does not read its replies, and is held up with a
/// read of its own under way: the value is there for the others all the same.
#[test]
fn a_client_that_does_not_read_holds_up_nobody() {
    const KEYS: usize = 1500;
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello"], "a");
        assert_eq!(other.cmd("DEBUG TIER SLOW 0"), "OK");
        assert_eq!(other.cmd(&format!("SET big {}", "x".repeat(15_000))), "OK");
        let mut demote = "DEBUG TIER DEMOTE".to_string();
        for i in 0..KEYS {
            assert_eq!(other.cmd(&format!("SET k{i} v")), "OK");
            demote += &format!(" k{i}");
        }
        assert_eq!(other.cmd(&demote), KEYS.to_string());
        // More than the sockets between them hold.
        let mut stuck = server.conn();
        for i in 0..KEYS {
            stuck.send("GET big");
            stuck.send(&format!("GET k{i}"));
        }
        std::thread::sleep(Duration::from_millis(500));
        let promoted: usize = other.cmd("DEBUG TIER PROMOTED").parse().unwrap();
        assert!(promoted > 0 && promoted < KEYS, "{io}: {promoted}");
        for i in promoted.saturating_sub(3)..(promoted + 3).min(KEYS) {
            assert_eq!(other.cmd(&format!("GET k{i}")), "v", "{io}: k{i}");
        }
    }
}

/// A blocking command takes nothing for a client that leaves while its value
/// is read.
#[test]
fn a_blocking_command_takes_nothing_for_a_client_that_left() {
    for io in io_models() {
        for command in ["BLPOP a 0", "BLMPOP 0 1 a LEFT", "BLMOVE a b LEFT RIGHT 0"] {
            let (server, mut other) = Server::with(io, &["RPUSH a 1 2"], "a");
            let mut conn = server.conn();
            conn.send(command);
            std::thread::sleep(Duration::from_millis(100));
            drop(conn);
            std::thread::sleep(SLOW);
            let left = other.cmd("LRANGE a 0 -1");
            assert_eq!(left, "[1 2]", "{io}: {command}");
            assert_eq!(other.cmd("EXISTS b"), "0", "{io}: {command}");
        }
    }
}

/// The read fails, but the key was written meanwhile: the answer is the value
/// written.
#[test]
fn a_read_that_fails_for_a_key_written_meanwhile_is_no_error() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello"], "a");
        assert_eq!(other.cmd("DEBUG TIER FAIL 1"), "OK");
        let mut waiting = server.conn();
        waiting.send("GET a");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(other.cmd("SET a new"), "OK");
        assert_eq!(waiting.read(), "new", "{io}");
    }
}

/// A client that has shut its sending side has its replies all the same, and
/// what it sent behind the command is run.
#[test]
fn a_client_that_has_sent_all_it_had_is_answered() {
    for io in io_models() {
        for transaction in [false, true] {
            let (server, mut other) = Server::with(io, &["SET a hello"], "a");
            let mut conn = server.conn();
            let lines: &[&str] = match transaction {
                false => &["GET a", "SET b 1"],
                true => &["MULTI", "GET a", "EXEC", "SET b 1"],
            };
            for line in lines {
                conn.send(line);
            }
            let stream = conn.0.get_mut();
            stream.shutdown(std::net::Shutdown::Write).unwrap();
            let replies: Vec<String> = lines.iter().map(|_| conn.read()).collect();
            let wanted: &[&str] = match transaction {
                false => &["hello", "OK"],
                true => &["OK", "QUEUED", "[hello]", "OK"],
            };
            assert_eq!(replies, wanted, "{io}");
            assert_eq!(other.cmd("GET b"), "1", "{io}");
        }
    }
}

/// A read that fails is an error for each client that waited for it, and one
/// read; a transaction does not run. The value is there for the next.
#[test]
fn a_read_that_fails_is_everybodys_error() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello", "SET b here"], "a");
        assert_eq!(other.cmd("DEBUG TIER FAIL 1"), "OK");
        let mut clients: Vec<Conn> = (0..5).map(|_| server.conn()).collect();
        for client in &mut clients {
            client.send("GET a");
        }
        for client in &mut clients {
            let reply = client.read();
            assert!(reply.starts_with("-IOERR"), "{io}: {reply}");
            assert_eq!(client.cmd("GET b"), "here", "{io}");
        }
        assert_eq!(other.cmd("DEBUG TIER READS"), "1", "{io}");
        let stats = other.cmd("INFO commandstats");
        let get = stats
            .lines()
            .find(|l| l.starts_with("cmdstat_get:"))
            .unwrap();
        assert!(get.starts_with("cmdstat_get:calls=10,"), "{io}: {get}");
        assert!(get.contains("failed_calls=5"), "{io}: {get}");
        assert_eq!(other.cmd("GET a"), "hello", "{io}");

        assert_eq!(other.cmd("DEBUG TIER DEMOTE a"), "1");
        assert_eq!(other.cmd("DEBUG TIER FAIL 1"), "OK");
        for line in ["MULTI", "SET b new", "APPEND a !"] {
            other.cmd(line);
        }
        let reply = other.cmd("EXEC");
        assert!(reply.starts_with("-IOERR"), "{io}: {reply}");
        assert_eq!(other.cmd("GET b"), "here", "{io}");
        assert_eq!(other.cmd("GET a"), "hello", "{io}");
        #[cfg(feature = "lua")]
        {
            assert_eq!(other.cmd("DEBUG TIER DEMOTE a"), "1");
            assert_eq!(other.cmd("DEBUG TIER FAIL 1"), "OK");
            let script = "EVAL return(redis.call('APPEND',KEYS[1],'!')) 1 a";
            let reply = other.cmd(script);
            assert!(reply.starts_with("-IOERR"), "{io}: {reply}");
            assert_eq!(other.cmd(script), "6", "{io}");
        }
    }
}

/// A key renamed by the transaction before it is asked for is read back under
/// the name it had.
#[test]
fn a_transaction_that_renames_waits_before_it_starts() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello", "SET w here"], "a");
        let mut conn = server.conn();
        for line in [
            "MULTI",
            "RENAME a b",
            "RENAMENX b c",
            "SWAPDB 0 1",
            "SELECT 1",
        ] {
            conn.cmd(line);
        }
        conn.cmd("GET c");
        let began = Instant::now();
        conn.send("EXEC");
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(other.cmd("GET w"), "here", "{io}");
        let took = began.elapsed();
        assert!(took < SOON, "{io}: {took:?}");
        assert_eq!(conn.read(), "[OK 1 OK OK hello]", "{io}");
    }
}

/// However often a transaction may rename its keys, and however many it names,
/// what it needs from disk is found at once.
#[test]
fn a_long_transaction_is_looked_through_quickly() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello"], "a");
        let mut conn = server.conn();
        conn.cmd("MULTI");
        for i in 0..200 {
            conn.cmd(["RENAMENX x y", "RENAMENX y x"][i % 2]);
        }
        for i in 0..5000 {
            conn.send(&format!("SET k{i} v"));
        }
        for i in 0..5000 {
            conn.send(&format!("GET n{i}"));
        }
        for _ in 0..10_000 {
            conn.read();
        }
        let began = Instant::now();
        assert!(conn.cmd("EXEC").starts_with("[-ERR no such key"), "{io}");
        let took = began.elapsed();
        assert!(took < Duration::from_secs(3), "{io}: {took:?}");
        assert_eq!(other.cmd("DEBUG TIER READS"), "0", "{io}");
    }
}

/// A group may have any name: a client that left has nothing delivered.
#[test]
fn a_group_read_that_blocks_delivers_nothing_to_a_client_that_left() {
    for io in io_models() {
        let setup = ["XADD a 1-1 f v", "XGROUP CREATE a streams 0"];
        let (server, mut other) = Server::with(io, &setup, "a");
        let mut conn = server.conn();
        conn.send("XREADGROUP GROUP streams w BLOCK 0 STREAMS a >");
        std::thread::sleep(Duration::from_millis(100));
        drop(conn);
        std::thread::sleep(SLOW);
        assert!(other.cmd("XPENDING a streams").starts_with("[0 "), "{io}");
    }
}

/// The transaction of a client killed while it waits does not run.
#[test]
fn a_transaction_whose_client_is_killed_does_not_run() {
    for io in io_models() {
        let (server, mut other) = Server::with(io, &["SET a hello", "SET b here"], "a");
        let mut conn = server.conn();
        let id = conn.cmd("CLIENT ID");
        for line in ["MULTI", "GET a", "SET b new"] {
            conn.cmd(line);
        }
        conn.send("EXEC");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(other.cmd(&format!("CLIENT KILL ID {id}")), "1", "{io}");
        std::thread::sleep(SLOW);
        assert_eq!(other.cmd("GET b"), "here", "{io}");
        assert_eq!(other.cmd("GET a"), "hello", "{io}");
    }
}

/// A command that names one key millions of times holds its value once.
#[test]
fn a_key_named_millions_of_times_is_held_once() {
    const TIMES: usize = 2_100_000;
    for io in io_models() {
        let setup = ["SET a v", "SET b w", "SET c x"];
        let (server, mut other) = Server::with(io, &setup, "b c");
        assert_eq!(other.cmd("DEBUG TIER SLOW 0"), "OK");
        // In memory, and on disk.
        for (key, value) in [("a", "v"), ("c", "x")] {
            let mut conn = server.conn();
            conn.send(&format!("MGET b {}", format!("{key} ").repeat(TIMES)));
            let reply = conn.read();
            assert_eq!(reply.len(), 3 + 2 * TIMES, "{io}: {key}");
            assert!(reply.starts_with(&format!("[w {value} {value}")), "{io}");
        }
        assert_eq!(other.cmd("GET a"), "v", "{io}");
    }
}

/// A command that names a great many keys has 256 reads under way at once and no
/// more, gets every value, and begins no others once its client is killed.
#[test]
fn a_command_of_many_keys_reads_a_part_at_a_time() {
    const KEYS: usize = 1500;
    for io in io_models() {
        let server = Server::start(io);
        let (mut conn, mut other) = (server.conn(), server.conn());
        let keys: Vec<String> = (0..KEYS).map(|i| format!("key:{i}")).collect();
        let keys = keys.join(" ");
        for i in 0..KEYS {
            conn.send(&format!("SET key:{i} value:{i}"));
        }
        for _ in 0..KEYS {
            assert_eq!(conn.read(), "OK");
        }
        let values: Vec<String> = (0..KEYS).map(|i| format!("value:{i}")).collect();
        let values = format!("[{}]", values.join(" "));

        let went = conn.cmd(&format!("DEBUG TIER DEMOTE {keys}"));
        assert_eq!(went, KEYS.to_string(), "{io}");
        assert_eq!(conn.cmd("DEBUG TIER SLOW 300"), "OK");
        conn.send(&format!("MGET {keys}"));
        std::thread::sleep(Duration::from_millis(50));
        // Another's, beside them.
        let began = Instant::now();
        assert_eq!(other.cmd("GET key:1499"), "value:1499", "{io}");
        // The six parts take 1.8 s.
        let took = began.elapsed();
        assert!(took < Duration::from_millis(1200), "{io}: {took:?}");
        assert_eq!(conn.read(), values, "{io}");
        let most: usize = conn.cmd("DEBUG TIER MOST").parse().unwrap();
        assert!((250..=257).contains(&most), "{io}: {most}");
        let read: usize = conn.cmd("DEBUG TIER READS").parse().unwrap();
        assert_eq!(read, KEYS, "{io}: each once");

        assert_eq!(conn.cmd("DEBUG TIER SLOW 0"), "OK");
        let went = conn.cmd(&format!("DEBUG TIER DEMOTE {keys}"));
        assert_eq!(went, KEYS.to_string(), "{io}");
        assert_eq!(conn.cmd("DEBUG TIER SLOW 300"), "OK");
        let id = conn.cmd("CLIENT ID");
        conn.send(&format!("MGET {keys}"));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(other.cmd(&format!("CLIENT KILL ID {id}")), "1", "{io}");
        std::thread::sleep(Duration::from_millis(1500));
        let read: usize = other.cmd("DEBUG TIER READS").parse().unwrap();
        assert!((KEYS + 250..=KEYS + 512).contains(&read), "{io}: {read}");
        assert_eq!(other.cmd("DEBUG TIER SLOW 0"), "OK");
        assert_eq!(other.cmd(&format!("MGET {keys}")), values, "{io}");
    }
}

/// One of the reads of such a command that is refused is the command's error, and
/// the next has them all.
#[test]
fn a_command_of_many_keys_says_that_the_disk_is_busy() {
    for io in io_models() {
        let server = Server::start(io);
        let mut conn = server.conn();
        let keys: Vec<String> = (0..600).map(|i| format!("key:{i}")).collect();
        let keys = keys.join(" ");
        for i in 0..600 {
            assert_eq!(conn.cmd(&format!("SET key:{i} v")), "OK");
        }
        assert_eq!(conn.cmd(&format!("DEBUG TIER DEMOTE {keys}")), "600");
        assert_eq!(conn.cmd("DEBUG TIER REFUSE 1"), "OK");
        let busy = conn.cmd(&format!("MGET {keys}"));
        assert!(busy.starts_with("-TIERBUSY"), "{io}: {busy}");
        assert_eq!(conn.cmd(&format!("MGET {keys}")).len(), 1201, "{io}");
        assert_eq!(conn.cmd("DEBUG TIER RECORDS"), "0", "{io}");
    }
}

/// A command that waits for the reads another one began has its own share of
/// them only, and begins no more once one of them has failed.
#[test]
fn a_shared_read_that_fails_is_the_last_of_each_command() {
    for io in io_models() {
        let keys: Vec<String> = (0..1000).map(|i| format!("k{i}")).collect();
        let keys = keys.join(" ");
        let server = Server::start(io);
        let mut conn = server.conn();
        for key in keys.split(' ') {
            assert_eq!(conn.cmd(&format!("SET {key} {key}")), "OK");
        }
        assert_eq!(conn.cmd(&format!("DEBUG TIER DEMOTE {keys}")), "1000");
        conn.cmd("DEBUG TIER SLOW 3000");
        assert_eq!(conn.cmd("DEBUG TIER FAIL 100000"), "OK");
        let mut clients = [server.conn(), server.conn()];
        for client in &mut clients {
            client.send(&format!("MGET {keys}"));
        }
        for client in &mut clients {
            let reply = client.read();
            assert!(reply.contains("ERR"), "{io}: {reply}");
        }
        assert_eq!(conn.cmd("DEBUG TIER READS"), "256", "{io}");
        assert_eq!(conn.cmd("DEBUG TIER FAIL 0"), "OK");
        conn.cmd("DEBUG TIER SLOW 0");
        // Its failed read may be on its way still.
        let until = Instant::now() + Duration::from_secs(10);
        while conn.cmd("GET k999") != "k999" {
            assert!(Instant::now() < until, "{io}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
