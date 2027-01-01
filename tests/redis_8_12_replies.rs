#![allow(clippy::disallowed_methods)]
// The answers and keyspace events of Redis 8.12.2, recorded from it
// (`tests/fixtures/redis_8_12/*.replies`), on both I/O models.
//
// A file is sections parted by empty lines, each starting from an empty
// keyspace on a connection of its own. `> ` is a command (words parted by
// spaces, or in double quotes; `\xNN` is a byte), `< ` its reply, as it is on
// the wire with each CRLF a space, and `~ ` an event it announced, as
// `channel payload`. `#` is a comment.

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
                if got != rest {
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

/// Loops in a script, from strings.
#[cfg(feature = "lua")]
#[test]
fn scripts() {
    replay("scripts.replies");
}
