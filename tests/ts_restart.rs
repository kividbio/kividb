#![allow(clippy::disallowed_methods)]
// tests/ts_restart.rs
//
// Time series across a restart: those of the snapshot are found by their labels
// beside those made since.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

fn start(dir: &std::path::Path, aof: &str) -> (Child, BufReader<TcpStream>) {
    let (child, port) = common::start_verified(|port| {
        Command::new(env!("CARGO_BIN_EXE_kividb"))
            .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
            .args(["--appendonly", aof])
            .current_dir(dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    });
    let conn = TcpStream::connect(("127.0.0.1", port)).unwrap();
    (child, BufReader::new(conn))
}

fn read(conn: &mut BufReader<TcpStream>) -> String {
    let mut line = String::new();
    assert!(conn.read_line(&mut line).unwrap() > 0, "closed");
    let (kind, rest) = line.trim_end().split_at(1);
    match kind {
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

fn cmd(conn: &mut BufReader<TcpStream>, line: &str) -> String {
    let args: Vec<&str> = line.split(' ').collect();
    let mut out = format!("*{}\r\n", args.len());
    for arg in args {
        out += &format!("${}\r\n{arg}\r\n", arg.len());
    }
    conn.get_mut().write_all(out.as_bytes()).unwrap();
    read(conn)
}

#[test]
fn series_of_the_snapshot_are_found_by_their_labels_beside_new_ones() {
    for aof in ["no", "yes"] {
        let dir = tempfile::tempdir().unwrap();
        let (mut server, mut conn) = start(dir.path(), aof);
        assert_eq!(cmd(&mut conn, "TS.CREATE old LABELS kind a"), "+OK");
        assert_eq!(cmd(&mut conn, "TS.CREATE other LABELS kind b"), "+OK");
        let _ = conn
            .get_mut()
            .write_all(b"*2\r\n$8\r\nSHUTDOWN\r\n$4\r\nSAVE\r\n");
        assert!(server.wait().unwrap().success());

        let (mut server, mut conn) = start(dir.path(), aof);
        assert_eq!(cmd(&mut conn, "TS.CREATE new LABELS kind a"), "+OK");
        let found = cmd(&mut conn, "TS.QUERYINDEX kind=a");
        let other = cmd(&mut conn, "TS.QUERYINDEX kind=b");
        server.kill().unwrap();
        server.wait().unwrap();
        assert_eq!((&*found, &*other), ("[new old]", "[other]"), "aof {aof}");
    }
}
