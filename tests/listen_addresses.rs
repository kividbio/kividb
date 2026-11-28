// tests/listen_addresses.rs
//
// `bind` as a list of addresses, as in Redis (#1085): the default listens on
// every IPv4 address and, where the host has IPv6, every IPv6 address; an
// address written with a `-` is passed over where the host does not have it.
// Protected mode decides over IPv6 as over IPv4. Each test runs a real
// `kividb` on both I/O models where the host has io_uring.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, SocketAddrV6, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;

/// The I/O models to run each test on.
fn io_models() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["tokio", "uring"]
    } else {
        &["tokio"]
    }
}

/// Whether this host has IPv6 loopback: a test of `::1` is skipped without
/// it, as a host without IPv6 is one the default must start on.
fn has_ipv6() -> bool {
    std::net::TcpListener::bind("[::1]:0").is_ok()
}

fn v4(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

fn v6(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv6Addr::LOCALHOST, port))
}

struct Server {
    child: Child,
    port: u16,
    log: PathBuf,
    _dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

/// Start `kividb` with `args` on a free port.
fn spawn(io: &str, args: &[&str]) -> Server {
    let port = common::free_port();
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("server.log");
    let child = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir.path())
        .args([
            "--port",
            &port.to_string(),
            "--io-model",
            io,
            "--threads",
            "2",
        ])
        .args(["--configfile", "kividb.conf"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .expect("could not start kividb");
    Server {
        child,
        port,
        log,
        _dir: dir,
    }
}

/// Start `kividb` and wait until it answers at `on(port)`.
fn start(io: &str, args: &[&str], on: fn(u16) -> SocketAddr) -> Server {
    let mut server = spawn(io, args);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            panic!("kividb exited ({status}):\n{}", server.log());
        }
        if let Ok(mut c) = Client::connect(on(server.port))
            && c.cmd(&["PING"]) == "+PONG"
        {
            return server;
        }
        assert!(
            Instant::now() < deadline,
            "no answer at {}:\n{}",
            on(server.port),
            server.log()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Start `kividb` and wait for it to exit; its exit code and log.
fn start_and_exit(io: &str, args: &[&str]) -> (Option<i32>, String) {
    let mut server = spawn(io, args);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            return (status.code(), server.log());
        }
        assert!(
            Instant::now() < deadline,
            "kividb did not exit:\n{}",
            server.log()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

struct Client {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Client {
    fn connect(addr: SocketAddr) -> std::io::Result<Self> {
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        let writer = stream.try_clone()?;
        Ok(Client {
            reader: BufReader::new(stream),
            writer,
        })
    }

    /// The reply to `args`: a simple string, error or integer as its line
    /// (`+PONG`, `-ERR ...`, `:1`), a bulk string as its text, an array as
    /// its elements' texts joined by newlines.
    fn cmd(&mut self, args: &[&str]) -> String {
        let mut buf = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            buf.extend_from_slice(format!("${}\r\n{a}\r\n", a.len()).as_bytes());
        }
        if self.writer.write_all(&buf).is_err() {
            return String::new();
        }
        self.reply()
    }

    fn reply(&mut self) -> String {
        let mut line = String::new();
        if self.reader.read_line(&mut line).unwrap_or(0) == 0 {
            return String::new();
        }
        let line = line.trim_end().to_string();
        match line.as_bytes().first() {
            Some(b'$') => {
                let Ok(len) = line[1..].parse::<i64>() else {
                    return line;
                };
                if len < 0 {
                    return "(nil)".into();
                }
                let mut body = vec![0u8; len as usize + 2];
                self.reader.read_exact(&mut body).unwrap();
                body.truncate(len as usize);
                String::from_utf8_lossy(&body).into_owned()
            }
            Some(b'*') => {
                let n: usize = line[1..].parse().unwrap_or(0);
                (0..n).map(|_| self.reply()).collect::<Vec<_>>().join("\n")
            }
            _ => line,
        }
    }
}

/// Whether nothing takes connections at `addr`.
fn refused(addr: SocketAddr) -> bool {
    TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_err()
}

#[test]
fn the_default_listens_on_ipv4_and_ipv6() {
    for io in io_models() {
        let server = start(io, &[], v4);
        let mut c = Client::connect(v4(server.port)).unwrap();
        assert_eq!(c.cmd(&["CONFIG", "GET", "bind"]), "bind\n* -::*", "{io}");
        if !has_ipv6() {
            continue;
        }
        let mut c6 = Client::connect(v6(server.port)).unwrap();
        assert_eq!(c6.cmd(&["PING"]), "+PONG", "{io}");
        // As Redis writes an IPv6 address: in brackets.
        let me = c6.cmd(&["CLIENT", "INFO"]);
        assert!(me.contains(" addr=[::1]:"), "{io}: {me}");
        assert!(
            me.contains(&format!(" laddr=[::1]:{} ", server.port)),
            "{io}: {me}"
        );
        let list = c.cmd(&["CLIENT", "LIST"]);
        assert!(list.contains(" addr=[::1]:"), "{io}: {list}");
        assert!(list.contains(" addr=127.0.0.1:"), "{io}: {list}");
        // Found by the address it is listed with.
        let addr = me
            .split(' ')
            .find_map(|field| field.strip_prefix("addr="))
            .unwrap()
            .to_string();
        assert_eq!(c.cmd(&["CLIENT", "KILL", "ADDR", &addr]), ":1", "{io}");
        let log = server.log();
        assert!(
            log.contains(&format!(
                "Ready to accept connections on 0.0.0.0:{}",
                server.port
            )),
            "{io}: {log}"
        );
        assert!(
            log.contains(&format!(
                "Ready to accept connections on [::]:{}",
                server.port
            )),
            "{io}: {log}"
        );
    }
}

#[test]
fn an_ipv4_bind_address_listens_on_ipv4_only() {
    for io in io_models() {
        let server = start(io, &["--bind", "127.0.0.1"], v4);
        let mut c = Client::connect(v4(server.port)).unwrap();
        assert_eq!(c.cmd(&["CONFIG", "GET", "bind"]), "bind\n127.0.0.1", "{io}");
        if has_ipv6() {
            assert!(refused(v6(server.port)), "{io}");
        }
    }
}

#[test]
fn an_ipv6_bind_address_listens_on_ipv6_only() {
    if !has_ipv6() {
        return;
    }
    for io in io_models() {
        let server = start(io, &["--bind", "::1"], v6);
        let mut c = Client::connect(v6(server.port)).unwrap();
        assert_eq!(c.cmd(&["CONFIG", "GET", "bind"]), "bind\n::1", "{io}");
        assert!(refused(v4(server.port)), "{io}");
    }
}

#[test]
fn bind_lists_several_addresses() {
    for io in io_models() {
        let server = start(io, &["--bind", "127.0.0.1", "-::1"], v4);
        let mut c = Client::connect(v4(server.port)).unwrap();
        assert_eq!(
            c.cmd(&["CONFIG", "GET", "bind"]),
            "bind\n127.0.0.1 -::1",
            "{io}"
        );
        if has_ipv6() {
            let mut c6 = Client::connect(v6(server.port)).unwrap();
            assert_eq!(c6.cmd(&["PING"]), "+PONG", "{io}");
        }
        // `CONFIG SET port` moves every address.
        let moved = common::free_port();
        assert_eq!(
            c.cmd(&["CONFIG", "SET", "port", &moved.to_string()]),
            "+OK",
            "{io}"
        );
        assert_eq!(c.cmd(&["CONFIG", "GET", "port"]), format!("port\n{moved}"));
        let mut c4 = Client::connect(v4(moved)).unwrap();
        assert_eq!(c4.cmd(&["PING"]), "+PONG", "{io}");
        if has_ipv6() {
            let mut c6 = Client::connect(v6(moved)).unwrap();
            assert_eq!(c6.cmd(&["PING"]), "+PONG", "{io}");
            assert!(refused(v6(server.port)), "{io}");
        }
        assert!(refused(v4(server.port)), "{io}");
    }
}

/// 192.0.2.0/24 is for documentation: no host has it.
#[test]
fn an_optional_address_the_host_does_not_have_is_passed_over() {
    for io in io_models() {
        let server = start(io, &["--bind", "127.0.0.1", "-192.0.2.1"], v4);
        let log = server.log();
        let said = format!("Not listening on 192.0.2.1:{}", server.port);
        assert_eq!(log.matches(&said).count(), 1, "{io}: {log}");
        assert!(!log.contains("[FATAL]"), "{io}: {log}");
    }
}

#[test]
fn an_address_the_host_does_not_have_stops_the_server() {
    for io in io_models() {
        let (code, log) = start_and_exit(io, &["--bind", "127.0.0.1", "192.0.2.1"]);
        assert_eq!(code, Some(1), "{io}: {log}");
        assert!(
            log.contains("[FATAL] Can't listen on 192.0.2.1:"),
            "{io}: {log}"
        );
        assert!(log.contains("write it with a '-' in front"), "{io}: {log}");
        let (code, log) = start_and_exit(io, &["--bind", "no.such.address"]);
        assert_eq!(code, Some(1), "{io}: {log}");
        assert!(log.contains("is not an IP address"), "{io}: {log}");
    }
}

/// An address of this host that is not loopback: a global IPv6 one if it
/// has one, else a link-local one (with its interface), from
/// /proc/net/if_inet6.
fn non_loopback_ipv6() -> Option<SocketAddrV6> {
    let table = std::fs::read_to_string("/proc/net/if_inet6").ok()?;
    let mut link_local = None;
    for line in table.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [hex, index, _, scope, ..] = fields.as_slice() else {
            continue;
        };
        let Ok(bits) = u128::from_str_radix(hex, 16) else {
            continue;
        };
        let ip = Ipv6Addr::from(bits);
        let index = u32::from_str_radix(index, 16).unwrap_or(0);
        match *scope {
            "00" => return Some(SocketAddrV6::new(ip, 0, 0, 0)),
            "20" if link_local.is_none() => link_local = Some(SocketAddrV6::new(ip, 0, 0, index)),
            _ => {}
        }
    }
    link_local
}

/// An IPv4 address of this host that is not loopback: the one it reaches
/// the network from.
fn non_loopback_ipv4() -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// With no password and no bind address set, a client on loopback is served
/// over IPv4 and IPv6, and one at any other address of the host is refused
/// over either.
#[test]
fn protected_mode_serves_loopback_only_over_ipv4_and_ipv6() {
    for io in io_models() {
        let server = start(io, &[], v4);
        if has_ipv6() {
            let mut c6 = Client::connect(v6(server.port)).unwrap();
            assert_eq!(c6.cmd(&["PING"]), "+PONG", "{io}");
        }
        if let Some(mut addr) = non_loopback_ipv6() {
            addr.set_port(server.port);
            let mut c = Client::connect(SocketAddr::V6(addr)).unwrap();
            let reply = c.cmd(&["PING"]);
            assert!(reply.starts_with("-DENIED"), "{io} {addr}: {reply}");
        } else {
            eprintln!("no IPv6 address but loopback here: not checked over IPv6");
        }
        if let Some(ip) = non_loopback_ipv4() {
            let mut c = Client::connect(SocketAddr::new(ip, server.port)).unwrap();
            let reply = c.cmd(&["PING"]);
            assert!(reply.starts_with("-DENIED"), "{io} {ip}: {reply}");
        }
    }
}
