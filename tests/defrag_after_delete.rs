#![allow(clippy::disallowed_methods)]
// tests/defrag_after_delete.rs
//
// Active defrag after a delete (src/compaction.rs, `Streak::deleted`): while
// a client keeps writing, no pass starts and no value moves; once the
// server is quiet, a pass starts without waiting for five calm seconds, and
// the slabs the delete left sparse go back to the system. A binary of its
// own: the slabs and active defrag's settings are the process's.
// Run with: cargo test --test defrag_after_delete

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

#[derive(Debug)]
enum Reply {
    Simple(String),
    // Read in assertions' messages only.
    #[allow(dead_code)]
    Error(String),
    Integer(i64),
    Bulk(Vec<u8>),
    Nil,
}

impl Conn {
    fn connect(port: u16) -> Self {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(s) => {
                    let writer = s.try_clone().unwrap();
                    return Self {
                        reader: BufReader::new(s),
                        writer,
                    };
                }
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
                Err(e) => panic!("connect failed: {e}"),
            }
        }
    }

    fn send(&mut self, args: &[&str]) {
        let mut buf = format!("*{}\r\n", args.len());
        for a in args {
            buf.push_str(&format!("${}\r\n{}\r\n", a.len(), a));
        }
        self.writer.write_all(buf.as_bytes()).unwrap();
    }

    fn cmd(&mut self, args: &[&str]) -> Reply {
        self.send(args);
        self.read()
    }

    fn read(&mut self) -> Reply {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        let line = line.trim_end_matches("\r\n");
        match line.as_bytes().first() {
            Some(b'+') => Reply::Simple(line[1..].to_string()),
            Some(b'-') => Reply::Error(line[1..].to_string()),
            Some(b':') => Reply::Integer(line[1..].parse().unwrap()),
            Some(b'$') => {
                let len: i64 = line[1..].parse().unwrap();
                if len < 0 {
                    return Reply::Nil;
                }
                let mut data = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut data).unwrap();
                data.truncate(len as usize);
                Reply::Bulk(data)
            }
            _ => panic!("unexpected reply: {line:?}"),
        }
    }

    /// One command per chunk of 500 of `keys`: `cmd` and the keys, each
    /// followed by `value(i)` if given (`MSET`), pipelined.
    fn many(&mut self, cmd: &str, keys: &[usize], value: Option<fn(usize) -> String>) {
        let chunks: Vec<&[usize]> = keys.chunks(500).collect();
        for group in chunks.chunks(20) {
            for chunk in group {
                let mut args: Vec<String> = vec![cmd.to_string()];
                for &i in *chunk {
                    args.push(format!("k:{i}"));
                    if let Some(value) = value {
                        args.push(value(i));
                    }
                }
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                self.send(&args);
            }
            for _ in group {
                let reply = self.read();
                assert!(!matches!(reply, Reply::Error(_)), "{reply:?}");
            }
        }
    }

    fn info(&mut self, field: &str) -> u64 {
        let Reply::Bulk(text) = self.cmd(&["INFO", "memory"]) else {
            panic!("INFO memory");
        };
        String::from_utf8(text)
            .unwrap()
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{field}:")).map(str::to_string))
            .unwrap_or_else(|| panic!("no {field} in INFO memory"))
            .trim()
            .parse()
            .unwrap()
    }

    fn ok(&mut self, args: &[&str]) {
        let reply = self.cmd(args);
        assert!(
            matches!(&reply, Reply::Simple(s) if s == "OK"),
            "{args:?}: {reply:?}"
        );
    }
}

/// Whether nothing has `port`, asked with a socket that is bound and never
/// listens (see `tests/array.rs`).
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

/// A free port outside the range the system hands out to outgoing
/// connections: other test binaries run beside this one.
fn free_port() -> u16 {
    use std::sync::atomic::AtomicU16;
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

fn start_server(port: u16) {
    thread::spawn(move || {
        kividb::run_for_test(kividb::config::Config {
            port,
            bind: "127.0.0.1".to_string(),
            threads: 2,
            aof: false,
            loglevel: "error".to_string(),
            io_model: kividb::config::IoModel::Tokio,
            configfile: "./kividb.conf".to_string(),
            ..Default::default()
        });
    });
}

/// The longest the writer may wait for the answers to a round of commands, in
/// a run whose writes the defrag thread is to find busy. The defrag thread
/// (`src/compaction.rs`) looks every 100 ms while a delete waits
/// (`QUICK_LOOK`) and finds the server quiet at a look when fewer than ten
/// commands, from all clients, were served since the previous one
/// (`QUIET_COMMANDS`); a pass starts at the second quiet look in a row, with
/// what is in the slabs all but still. The commands are counted as they are
/// served, so a server that serves none for two looks (a loaded machine, a
/// `DEL` of many keys holding the shards the writer waits for) is quiet
/// however many commands the writer has sent, and a pass starts by design.
/// A round of the writer's that took this long (three looks: two whole ones
/// fall in that wherever they begin) was a time in which the server could
/// have been quiet.
const QUIET_FOR: Duration = Duration::from_millis(300);

/// The longest time between two of `marks` (sorted), the first of them the
/// start of the first round, and `end`.
fn longest_round(marks: &[Instant], end: Instant) -> Duration {
    let mut all = marks.to_vec();
    all.push(end);
    all.windows(2)
        .map(|pair| pair[1] - pair[0])
        .max()
        .unwrap_or(Duration::MAX)
}

fn value(i: usize) -> String {
    format!("{i:0>100}")
}

/// Half the keys, in a pattern that looks random: every slab loses about
/// half, and none empties.
fn deleted(i: usize) -> bool {
    (i.wrapping_mul(2654435761) >> 7).is_multiple_of(2)
}

#[test]
fn after_a_delete_a_pass_waits_for_the_writes_to_stop_not_for_five_seconds() {
    let port = free_port();
    start_server(port);
    let mut c = Conn::connect(port);
    // The default triggers (the slab-waste one starts this pass), and a pass
    // at nearly a full core, so that it ends soon in a debug build: when a pass
    // starts does not depend on it.
    c.ok(&["CONFIG", "SET", "active-defrag-cycle-max", "99"]);

    let n = 500_000;
    let all: Vec<usize> = (0..n).collect();
    c.many("MSET", &all, Some(value));
    let gone: Vec<usize> = all.iter().copied().filter(|&i| deleted(i)).collect();
    let kept: Vec<usize> = all.iter().copied().filter(|&i| !deleted(i)).collect();
    // Calm before the delete: a pass on what the load left is not this test's.
    thread::sleep(Duration::from_secs(2));
    let passes_before = c.info("active_defrag_passes");
    let hits_before = c.info("active_defrag_hits");

    // A writer from before the delete to well after it: the kept keys
    // overwritten at their own length, one `SET` each, which moves nothing
    // in the slabs' fill. Thousands of commands between two of the defrag
    // thread's looks however long each `DEL` takes: the server is busy
    // throughout, and no pass starts for the delete.
    let stop = Arc::new(AtomicBool::new(false));
    let writes = Arc::new(AtomicU64::new(0));
    // When each round of the writer's commands was answered, from the first
    // being sent.
    let rounds = Arc::new(Mutex::new(Vec::<Instant>::new()));
    let writer = {
        let (stop, writes, kept) = (Arc::clone(&stop), Arc::clone(&writes), kept.clone());
        let rounds = Arc::clone(&rounds);
        thread::spawn(move || {
            let mut w = Conn::connect(port);
            rounds.lock().unwrap().push(Instant::now());
            while !stop.load(Ordering::Relaxed) {
                // A command a key: thousands between two of the thread's
                // looks, far past what counts as quiet.
                for chunk in kept.chunks(500) {
                    for &i in chunk {
                        w.send(&["SET", &format!("k:{i}"), &value(i)]);
                    }
                    for _ in chunk {
                        let reply = w.read();
                        assert!(matches!(&reply, Reply::Simple(s) if s == "OK"), "{reply:?}");
                    }
                    writes.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                    rounds.lock().unwrap().push(Instant::now());
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                }
            }
        })
    };
    while writes.load(Ordering::Relaxed) < 10_000 {
        thread::sleep(Duration::from_millis(10));
    }

    // The delete. A tick of the defrag thread sees what is in the slabs fall
    // no earlier than this; with five calm ticks to wait, no pass would start
    // before about five seconds from here.
    let delete_began = Instant::now();
    c.many("DEL", &gone, None);
    let delete_took = delete_began.elapsed();
    let slabs = c.info("value_slab_bytes");
    let live = c.info("value_slab_live_bytes");
    assert!(
        slabs > live * 3 / 2,
        "the delete left {slabs} bytes of slabs for {live} in them"
    );
    thread::sleep(Duration::from_millis(1_500));
    // The calm ticks come no sooner than five seconds after the first tick
    // that saw the delete: before then any pass would be the delete's, which
    // the writes keep from starting. A delete that took 3 s or more (a slow
    // debug runner) may have let the calm ticks pass meanwhile, and then a
    // pass under the writes is the ordinary one.
    //
    // Nor do the writes keep the server busy as the defrag thread counts it
    // when the writer waited for the answers to a round for [`QUIET_FOR`] or
    // more since it began: a pass may then start by design, and the check is
    // for the runs in which none did.
    let longest = longest_round(&rounds.lock().unwrap(), Instant::now());
    if delete_took >= Duration::from_secs(3) {
        eprintln!("the delete took {delete_took:?}: passes under the writes not checked");
    } else if longest >= QUIET_FOR {
        eprintln!("a round of writes took {longest:?}: passes under the writes not checked");
    } else {
        assert_eq!(
            c.info("active_defrag_passes"),
            passes_before,
            "a pass started while the writes kept coming"
        );
        assert_eq!(
            c.info("active_defrag_hits"),
            hits_before,
            "values moved while the writes kept coming"
        );
    }
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    assert!(writes.load(Ordering::Relaxed) > 0);
    let quiet_from = Instant::now();

    // Quiet: a pass starts at the second quiet look, sooner than five calm
    // ticks after the delete would allow (when the delete itself ran long,
    // as a debug build may, the two cannot be told apart, and only the
    // memory is checked).
    let deadline = quiet_from + Duration::from_secs(20);
    let started = loop {
        if c.info("active_defrag_passes") > passes_before || c.info("active_defrag_running") == 1 {
            break Instant::now();
        }
        assert!(
            Instant::now() < deadline,
            "no pass 20 s after the writes stopped"
        );
        thread::sleep(Duration::from_millis(100));
    };
    let calm_ticks_at = delete_began + Duration::from_millis(4_800);
    if quiet_from + Duration::from_millis(1_500) < calm_ticks_at {
        assert!(
            started < calm_ticks_at,
            "the pass started {:?} after the writes stopped, {:?} after the delete began",
            started - quiet_from,
            started - delete_began
        );
    } else {
        eprintln!(
            "the delete ran {:?}: the start of the pass not checked against the calm ticks",
            quiet_from - delete_began
        );
    }

    // The slabs the delete left sparse go back.
    let room = slabs - live;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let (now, live_now) = (c.info("value_slab_bytes"), c.info("value_slab_live_bytes"));
        if now - live_now.min(now) <= room / 3 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "slabs {now} for {live_now} in them, {room} free after the delete"
        );
        thread::sleep(Duration::from_millis(250));
    }
    assert!(c.info("active_defrag_hits") > hits_before);

    // Every value that stayed reads back, and none that went does.
    for i in (0..n).step_by(7) {
        let key = format!("k:{i}");
        match c.cmd(&["GET", &key]) {
            Reply::Bulk(got) if !deleted(i) => assert_eq!(got, value(i).as_bytes(), "{key}"),
            Reply::Nil if deleted(i) => {}
            other => panic!("{key}: {other:?}"),
        }
    }
    assert!(matches!(c.cmd(&["DBSIZE"]), Reply::Integer(k) if k as usize == kept.len()));
}
