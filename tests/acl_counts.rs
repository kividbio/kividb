#![allow(clippy::disallowed_methods)]
// tests/acl_counts.rs
//
// A connection whose user is held to some keys or commands is counted
// (`acl::RESTRICTED_KEY_CLIENTS`, `RESTRICTED_CMD_CLIENTS`) while it is
// there, and commands ask the ACL more while anyone is counted. However the
// connection ends, it is counted no more: here it is reset, which a read
// answers with an error and not with an end. A file of its own: the counts
// are the process's.

mod common;

use common::free_port;
use kividb::acl::{RESTRICTED_CMD_CLIENTS, RESTRICTED_KEY_CLIENTS};
use kividb::config::IoModel;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

fn start_server(port: u16, io_model: IoModel, dir: &std::path::Path) {
    let config = kividb::config::Config {
        port,
        bind: "127.0.0.1".to_string(),
        threads: 2,
        aof: false,
        databases: 16,
        loglevel: "error".to_string(),
        io_model,
        dir: dir.to_string_lossy().into_owned(),
        ..Default::default()
    };
    thread::spawn(move || kividb::run_for_test(config));
}

fn connect(port: u16) -> TcpStream {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
            stream
                .set_read_timeout(Some(Duration::from_secs(15)))
                .unwrap();
            return stream;
        }
        assert!(Instant::now() < until, "no server on port {port}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn ok(stream: &mut TcpStream, line: &str) {
    stream.write_all(format!("{line}\r\n").as_bytes()).unwrap();
    let mut reply = [0; 5];
    stream.read_exact(&mut reply).unwrap();
    assert_eq!(&reply, b"+OK\r\n", "{line}");
}

fn counts() -> (usize, usize) {
    (
        RESTRICTED_KEY_CLIENTS.load(Ordering::SeqCst),
        RESTRICTED_CMD_CLIENTS.load(Ordering::SeqCst),
    )
}

#[test]
fn a_restricted_client_that_is_reset_is_counted_no_more() {
    let models = if cfg!(target_os = "linux") {
        vec![IoModel::Tokio, IoModel::Uring]
    } else {
        vec![IoModel::Tokio]
    };
    for io_model in models {
        let dir = tempfile::tempdir().unwrap();
        let port = free_port();
        let named = format!("{io_model:?}");
        start_server(port, io_model, dir.path());
        let mut admin = connect(port);
        ok(&mut admin, "ACL SETUSER few on >pw ~app:* +@read +auth");
        let before = counts();
        let mut client = connect(port);
        ok(&mut client, "AUTH few pw");
        assert_eq!(counts(), (before.0 + 1, before.1 + 1), "{named}");
        // Closed with a reset.
        socket2::SockRef::from(&client)
            .set_linger(Some(Duration::ZERO))
            .unwrap();
        drop(client);
        let until = Instant::now() + Duration::from_secs(10);
        while counts() != before {
            assert!(
                Instant::now() < until,
                "{named}: still counted: {:?}, {before:?} before",
                counts()
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}
