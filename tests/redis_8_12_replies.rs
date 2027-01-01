#![allow(clippy::disallowed_methods)]
// The answers and keyspace events of Redis 8.12.2, recorded from it
// (`tests/fixtures/redis_8_12/*.replies`), on both I/O models.
//
// A file is sections parted by empty lines, each starting from an empty
// keyspace on a connection of its own. `> ` is a command (words parted by
// spaces, or in double quotes; `\xNN` is a byte), `< ` its reply, as it is on
// the wire with each CRLF a space, and `~ ` an event it announced, as
// `channel payload`. `@ RESP3` changes the protocol. `:?` is any number, `?`
// anything, and `#` a comment.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};
use std::time::Duration;

struct Server(Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn servers() -> Vec<Server> {
    let models: &[&str] = if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    };
    let start = |model: &&str| {
        let (child, port) = common::start_verified(|port| {
            Command::new(env!("CARGO_BIN_EXE_kividb"))
                .current_dir(tempfile::tempdir().unwrap().keep())
                .args(["--port", &port.to_string(), "--io-model", model])
                .spawn()
                .unwrap()
        });
        Server(child, port)
    };
    models.iter().map(start).collect()
}

struct Conn(BufReader<TcpStream>);

impl Conn {
    fn new(port: u16) -> Self {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        Conn(BufReader::new(stream))
    }

    fn send(&mut self, words: &[Vec<u8>]) {
        let mut out = format!("*{}\r\n", words.len()).into_bytes();
        for word in words {
            write!(out, "${}\r\n", word.len()).unwrap();
            out.extend_from_slice(word);
            out.extend_from_slice(b"\r\n");
        }
        self.0.get_mut().write_all(&out).unwrap();
    }

    /// One reply as it is on the wire, appended to `out`.
    fn read(&mut self, out: &mut Vec<u8>) {
        let start = out.len();
        self.0.read_until(b'\n', out).unwrap();
        let line = String::from_utf8_lossy(&out[start..])
            .trim_end()
            .to_string();
        let count = || line[1..].parse::<i64>().unwrap();
        let children = match line.as_bytes()[0] {
            b'*' | b'~' | b'>' => count().max(0),
            b'%' => 2 * count(),
            b'|' => 2 * count() + 1,
            b'$' | b'=' | b'!' if count() >= 0 => {
                let mut body = vec![0; count() as usize + 2];
                self.0.read_exact(&mut body).unwrap();
                out.extend_from_slice(&body);
                0
            }
            _ => 0,
        };
        for _ in 0..children {
            self.read(out);
        }
    }

    /// The bulk strings of one message; none if none comes.
    fn message(&mut self) -> Vec<String> {
        let mut raw = Vec::new();
        if self.0.fill_buf().is_err() {
            return Vec::new();
        }
        self.read(&mut raw);
        let text = shown(&raw);
        let mut words = text.split(' ');
        words.next();
        let words: Vec<&str> = words.collect();
        words.chunks(2).map(|pair| pair[1].to_string()).collect()
    }
}

/// Bytes as a file has them: CRLF a space, what is not printable `\xNN`.
fn shown(raw: &[u8]) -> String {
    let mut text = String::new();
    let mut rest = raw;
    while let Some((byte, after)) = rest.split_first() {
        if rest.starts_with(b"\r\n") {
            text.push(' ');
            rest = &rest[2..];
            continue;
        }
        match byte {
            b' '..=b'~' if *byte != b'\\' => text.push(*byte as char),
            _ => text.push_str(&format!("\\x{byte:02x}")),
        }
        rest = after;
    }
    text.trim_end().to_string()
}

fn words(line: &str) -> Vec<Vec<u8>> {
    let (mut words, mut word, mut quoted, mut some) = (Vec::new(), Vec::new(), false, false);
    let mut rest = line.as_bytes();
    while let Some((byte, after)) = rest.split_first() {
        rest = after;
        match byte {
            b'"' => {
                quoted = !quoted;
                some = true;
            }
            b' ' if !quoted => {
                if some {
                    words.push(std::mem::take(&mut word));
                }
                some = false;
            }
            b'\\' => {
                let hex = std::str::from_utf8(&rest[1..3]).unwrap();
                word.push(u8::from_str_radix(hex, 16).unwrap());
                rest = &rest[3..];
                some = true;
            }
            _ => {
                word.push(*byte);
                some = true;
            }
        }
    }
    if some {
        words.push(word);
    }
    words
}

/// Whether the answer is the one recorded, where `?` is any word and `:?` any
/// number.
fn agrees(got: &str, recorded: &str) -> bool {
    let (got, recorded) = (got.split(' '), recorded.split(' '));
    got.clone().count() == recorded.clone().count()
        && got.zip(recorded).all(|(got, recorded)| {
            got == recorded
                || recorded == "?"
                || recorded == ":?" && got[1..].parse::<u64>().is_ok()
        })
}

/// Every section of the file is answered as in it. All that differ are said
/// at once.
fn replay(file: &str) {
    let path = format!(
        "{}/tests/fixtures/redis_8_12/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap().replace('\r', "");
    let mut different = String::new();
    for (model, Server(_, port)) in ["tokio", "uring"].iter().zip(&servers()) {
        for section in text.split("\n\n") {
            let mut conn = Conn::new(*port);
            conn.send(&words("FLUSHALL"));
            conn.read(&mut Vec::new());
            let mut subscriber = None;
            if section.contains("\n~ ") {
                let mut events = Conn::new(*port);
                events.send(&words("PSUBSCRIBE __*"));
                events.read(&mut Vec::new());
                subscriber = Some(events);
            }
            let (mut command, mut event) = (String::new(), 0);
            for line in section.lines() {
                let (kind, rest) = line.split_at(line.len().min(2));
                let got = match kind {
                    "> " => {
                        command = rest.to_string();
                        event = 0;
                        conn.send(&words(rest));
                        continue;
                    }
                    "@ " => {
                        conn.send(&words("HELLO 3"));
                        conn.read(&mut Vec::new());
                        continue;
                    }
                    "< " => {
                        let mut raw = Vec::new();
                        conn.read(&mut raw);
                        shown(&raw)
                    }
                    "~ " => {
                        event += 1;
                        let message = subscriber.as_mut().unwrap().message();
                        message.get(2..).map_or("none".into(), |m| m.join(" "))
                    }
                    _ => continue,
                };
                if !agrees(&got, rest) {
                    different.push_str(&format!(
                        "{model}: {command} ({event})\n    redis  {rest}\n    kividb {got}\n"
                    ));
                }
            }
        }
    }
    assert!(different.is_empty(), "{file}:\n{different}");
}

/// The events of sets whose members have TTLs, the members named in those of
/// the `S`, `T`, `I` and `V` flags; of an empty `*STORE` and of `SORT STORE`.
#[test]
fn set_events() {
    replay("set_events.replies");
}

/// `TS.INFO`, `TS.MGET`, and the buckets of an aggregation.
#[test]
fn time_series() {
    replay("time_series.replies");
}

/// `CMS.*`: `CELL_SIZE`, and increments below 0.
#[test]
fn count_min_sketches() {
    replay("cms.replies");
}

/// Values of any bytes and of JSON paths, in `FT.SEARCH`, `FT.AGGREGATE` and
/// `FT.HYBRID`.
#[test]
fn searches() {
    replay("searches.replies");
}

/// `V*` in RESP3, and their events there.
#[test]
fn vector_sets() {
    replay("vector_sets.replies");
}

/// One answer as `shown`, in RESP2 or RESP3.
fn answer(port: u16, resp3: bool, command: &str) -> String {
    let mut conn = Conn::new(port);
    if resp3 {
        conn.send(&words("HELLO 3"));
        conn.read(&mut Vec::new());
    }
    conn.send(&words(command));
    let mut raw = Vec::new();
    conn.read(&mut raw);
    shown(&raw)
}

/// `COMMAND INFO`: the flags, and where the keys are. Only the categories
/// are in another order than Redis's.
#[test]
fn command_info() {
    let range2 = "*6 $5 flags {} $12 begin_search *4 $4 type $5 index $4 spec *2 $5 index :1 \
                  $9 find_keys *4 $4 type $5 range $4 spec *6 $7 lastkey :0 $7 keystep :1 $5 limit :0";
    let range3 = "%3 $5 flags {} $12 begin_search %2 $4 type $5 index $4 spec %1 $5 index :1 \
                  $9 find_keys %2 $4 type $5 range $4 spec %3 $7 lastkey :0 $7 keystep :1 $5 limit :0";
    for Server(_, port) in &servers() {
        for (name, start, flags) in [
            (
                "SADDEX",
                "$6 saddex :-5 *3 +write +denyoom +fast :1 :1 :1",
                "2 +RW +update",
            ),
            (
                "CMS.INITBYDIM",
                "$13 cms.initbydim :-4 *3 +write +denyoom +module :1 :1 :1",
                "1 +RW",
            ),
            (
                "CMS.INCRBY",
                "$10 cms.incrby :-4 *3 +write +denyoom +module :1 :1 :1",
                "1 +RW",
            ),
            (
                "CMS.INFO",
                "$8 cms.info :2 *2 +readonly +module :1 :1 :1",
                "1 +RO",
            ),
            (
                "CMS.MERGE",
                "$9 cms.merge :-4 *4 +write +denyoom +module +movablekeys :1 :1 :1",
                "1 +RW",
            ),
        ] {
            let command = format!("COMMAND INFO {name}");
            let got = answer(*port, false, &command);
            assert!(got.starts_with(&format!("*1 *10 {start}")), "{got}");
            let keys = range2.replace("{}", &format!("*{flags}"));
            assert!(got.contains(&keys), "{got}");
            let got = answer(*port, true, &command);
            let start = start.replace('*', "~");
            assert!(got.starts_with(&format!("*1 *10 {start}")), "{got}");
            let keys = range3.replace("{}", &format!("~{flags}"));
            assert!(got.contains(&keys), "{got}");
        }
        let got = answer(*port, false, "COMMAND INFO CMS.MERGE");
        let sources = "$4 type $6 keynum $4 spec *6 $9 keynumidx :0 $8 firstkey :1 $7 keystep :1";
        assert!(got.contains(sources), "{got}");
    }
}

/// Redis's names in `MEMORY STATS`, with numbers as integers, and in `INFO`.
#[test]
fn memory_stats_and_info_have_redis_s_fields() {
    for Server(_, port) in &servers() {
        answer(*port, false, "MSET a 1 b 2 c 3");
        for (resp3, real) in [(false, "$"), (true, ",")] {
            let got = answer(*port, resp3, "MEMORY STATS");
            assert!(got.starts_with(if resp3 { "%" } else { "*" }), "{got}");
            assert!(got.contains(" $14 peak.allocated :"), "{got}");
            assert!(got.contains(" $10 keys.count :3 "), "{got}");
            assert!(got.contains(&format!(" $13 fragmentation {real}")), "{got}");
        }
        let got = answer(*port, false, "INFO");
        for field in [
            "pubsub_channels:0",
            "pubsub_patterns:0",
            "pubsubshard_channels:0",
            "number_of_functions:0",
            "number_of_libraries:0",
            "total_forks:0",
            "process_supervised:no",
            "allocator_frag_ratio:",
        ] {
            assert!(got.contains(&format!(" {field}")), "{field}: {got}");
        }
    }
}

/// Loops in a script, from strings.
#[cfg(feature = "lua")]
#[test]
fn scripts() {
    replay("scripts.replies");
}

/// What a script publishes on a master reaches a subscriber of its replica,
/// in order with what clients publish and with the script's writes.
#[cfg(feature = "lua")]
#[test]
fn a_script_publishes_to_the_replica_s_subscribers() {
    for (master, replica) in servers().iter().zip(&servers()) {
        let (master, replica) = (master.1, replica.1);
        answer(replica, false, &format!("REPLICAOF 127.0.0.1 {master}"));
        let up = |_: &u32| {
            std::thread::sleep(Duration::from_millis(50));
            answer(replica, false, "INFO replication").contains("master_link_status:up")
        };
        assert!((0..200).any(|n| up(&n)), "the replica did not sync");
        let mut subscriber = Conn::new(replica);
        subscriber.send(&words("SUBSCRIBE ch"));
        subscriber.read(&mut Vec::new());
        let mut shard = Conn::new(replica);
        shard.send(&words("SSUBSCRIBE ch"));
        shard.read(&mut Vec::new());
        for command in [
            "EVAL \"return redis.call('PUBLISH', 'ch', 'alone')\" 0",
            "EVAL \"redis.call('SET', KEYS[1], 1) return redis.call('PUBLISH', 'ch', 'after a write')\" 1 k",
            "EVAL \"redis.call('SET', KEYS[1], 1) redis.call('PUBLISH', 'ch', 'between') redis.call('INCR', KEYS[1]) return 0\" 1 k",
            "PUBLISH ch plain",
            "EVAL \"return redis.call('SPUBLISH', 'ch', 'shard')\" 0",
        ] {
            assert_eq!(answer(master, false, command), ":0", "{command}");
        }
        for text in ["alone", "after a write", "between", "plain"] {
            let mut raw = Vec::new();
            subscriber.read(&mut raw);
            let want = format!("*3 $7 message $2 ch ${} {text}", text.len());
            assert_eq!(shown(&raw), want);
        }
        let mut raw = Vec::new();
        shard.read(&mut raw);
        assert_eq!(shown(&raw), "*3 $8 smessage $2 ch $5 shard");
        assert_eq!(answer(replica, false, "GET k"), "$1 2");
    }
}

/// The flags of a function.
#[cfg(feature = "lua")]
#[test]
fn function_list() {
    replay("functions.replies");
}
