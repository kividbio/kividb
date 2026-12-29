#![allow(clippy::disallowed_methods)]
// tests/aof_flush.rs
//
// A log with flushes in it, replayed after a crash: what a flush did not delete is
// there, wherever it was when it was written.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

fn start(dir: &std::path::Path) -> (Child, u16) {
    common::start_verified(|port| {
        Command::new(env!("CARGO_BIN_EXE_kividb"))
            .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
            .args(["--appendonly", "yes", "--appendfsync", "always"])
            .current_dir(dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    })
}

fn read(conn: &mut BufReader<TcpStream>) -> String {
    let mut line = String::new();
    assert!(conn.read_line(&mut line).unwrap() > 0, "closed");
    let (kind, rest) = line.trim_end().split_at(1);
    match kind {
        "$" | "*" if rest == "-1" => "(nil)".into(),
        "$" => {
            let mut bytes = vec![0; rest.parse::<usize>().unwrap() + 2];
            conn.read_exact(&mut bytes).unwrap();
            String::from_utf8_lossy(&bytes[..bytes.len() - 2]).into()
        }
        "*" => {
            let mut items: Vec<String> = (0..rest.parse().unwrap()).map(|_| read(conn)).collect();
            items.sort();
            format!("[{}]", items.join(" "))
        }
        _ => line.trim_end().into(),
    }
}

fn cmd(conn: &mut BufReader<TcpStream>, args: &[&str]) -> String {
    let mut out = format!("*{}\r\n", args.len());
    for arg in args {
        out += &format!("${}\r\n{arg}\r\n", arg.len());
    }
    conn.get_mut().write_all(out.as_bytes()).unwrap();
    read(conn)
}

/// The keys of three databases with their values, and the function libraries.
fn dataset(port: u16) -> Vec<String> {
    let conn = TcpStream::connect(("127.0.0.1", port)).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut conn = BufReader::new(conn);
    let mut all = Vec::new();
    for db in ["0", "1", "2"] {
        assert_eq!(cmd(&mut conn, &["SELECT", db]), "+OK");
        for key in ["a", "b", "c", "new", "old", "moved", "copied"] {
            all.push(format!("{db} {key} {}", cmd(&mut conn, &["GET", key])));
        }
    }
    for db in ["0", "1"] {
        assert_eq!(cmd(&mut conn, &["SELECT", db]), "+OK");
        all.push(format!("{db} {}", cmd(&mut conn, &["FT._LIST"])));
    }
    all.push(cmd(&mut conn, &["FT.DICTDUMP", "d"]));
    #[cfg(feature = "lua")]
    all.push(cmd(&mut conn, &["FUNCTION", "LIST"]));
    all
}

#[test]
fn what_no_flush_deleted_is_there_after_a_crash() {
    let cases: &[&str] = &[
        // A database filled beside the one in use, put in its place, and the old
        // one flushed.
        "SELECT 1;SET new 1;SELECT 0;SET old 1;SWAPDB 0 1;SELECT 1;FLUSHDB",
        "SET a 1;SWAPDB 0 1;FLUSHDB;SET b 2",
        "SET a 1;SWAPDB 0 1;SET b 2;SWAPDB 1 2;FLUSHDB;SET c 3",
        "SET moved 1;MOVE moved 1;SET a 1;FLUSHDB",
        "SET copied 1;COPY copied copied DB 1;FLUSHDB",
        "SET a 1;COPY a b;FLUSHDB;SET c 1",
        "MULTI;SET a 1;SWAPDB 0 1;EXEC;FLUSHDB",
        "SELECT 1;SET a 1;SELECT 0;SET b 1;FLUSHALL;SET c 1",
        // In the dump that the log goes on from: of every database.
        "SELECT 1;SET a 1;SELECT 0;SET b 1;RESTART;FLUSHALL;FLUSHDB;SET c 1",
        "SELECT 1;SET a 1;RESTART;SWAPDB 0 1;SELECT 1;SET b 1;FLUSHDB",
        "SELECT 1;SET a 1;SELECT 0;FLUSHALL;FLUSHDB;SET c 1",
        // An index goes with its database's keys, and its name can be another's.
        "FT.CREATE i SCHEMA n NUMERIC;FLUSHDB;SELECT 1;FT.CREATE i SCHEMA n NUMERIC;SELECT 0;FLUSHDB",
        "FT.CREATE i SCHEMA n NUMERIC;SET a 1;FT.DROPINDEX i;FT.CREATE i SCHEMA t TAG;SELECT 1;SET a 1;FLUSHDB",
        "FT.DICTADD d word;SET a 1;FLUSHDB;SET b 1",
        #[cfg(feature = "lua")]
        "EVAL redis.call('SET','a','1');redis.call('SWAPDB',0,1) 0;FLUSHDB",
        #[cfg(feature = "lua")]
        "FUNCTION LOAD LIBRARY;SET a 1;FLUSHALL;SET b 1",
        #[cfg(feature = "lua")]
        "FUNCTION LOAD LIBRARY;SET a 1;FLUSHDB;SET b 1",
    ];
    const LIBRARY: &str =
        "#!lua name=lib\nredis.register_function('f', function(keys, args) return 1 end)";
    for case in cases {
        let dir = tempfile::tempdir().unwrap();
        let (mut server, mut port) = start(dir.path());
        let mut conn = BufReader::new(TcpStream::connect(("127.0.0.1", port)).unwrap());
        // Commands are apart by `;` before a word in capitals.
        let mut commands: Vec<String> = Vec::new();
        for part in case.split(';') {
            match commands.last_mut() {
                Some(last) if !part.starts_with(char::is_uppercase) => {
                    last.push(';');
                    last.push_str(part);
                }
                _ => commands.push(part.into()),
            }
        }
        for line in &commands {
            if line == "RESTART" {
                // It saves the dataset, and the log begins anew.
                let _ = conn.get_mut().write_all(b"*1\r\n$8\r\nSHUTDOWN\r\n");
                assert!(server.wait().unwrap().success());
                (server, port) = start(dir.path());
                conn = BufReader::new(TcpStream::connect(("127.0.0.1", port)).unwrap());
                continue;
            }
            let args: Vec<&str> = line
                .split(' ')
                .map(|arg| if arg == "LIBRARY" { LIBRARY } else { arg })
                .collect();
            let reply = cmd(&mut conn, &args);
            assert!(!reply.starts_with('-'), "{line}: {reply}");
        }
        let before = dataset(port);
        server.kill().unwrap();
        server.wait().unwrap();
        let (mut server, port) = start(dir.path());
        let after = dataset(port);
        server.kill().unwrap();
        server.wait().unwrap();
        assert_eq!(after, before, "{case}");
    }
}
