// tests/listen_addresses.rs
//
// `bind` as a list of addresses, as in Redis (#1085): the default listens on
// every IPv4 address and, where the host has IPv6, every IPv6 address; an
// address written with a `-` is passed over where the host does not have it.
// Protected mode decides over IPv6 as over IPv4. Each test runs a real
// `kividb` on both I/O models where the host has io_uring.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, SocketAddrV6, TcpStream};
use std::path::{Path, PathBuf};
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
    _dir: Option<tempfile::TempDir>,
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

    /// Whether it listens on IPv6 loopback: the host has it, and the server
    /// did not pass its IPv6 address over (a host can list IPv6 addresses
    /// and still be unable to listen on one).
    fn listens_on_v6(&self) -> bool {
        has_ipv6() && !self.log().contains("Not listening on [")
    }
}

/// Start `kividb` with `args` on a free port.
fn spawn(io: &str, args: &[&str]) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let mut server = spawn_in(io, args, dir.path().to_path_buf(), common::free_port());
    server._dir = Some(dir);
    server
}

/// Start `kividb` with `args` on `port`, in `dir`, where `kividb.conf` is
/// its config file if there is one.
fn spawn_in(io: &str, args: &[&str], dir: PathBuf, port: u16) -> Server {
    Server {
        child: spawn_child(io, args, &dir, port),
        port,
        log: dir.join("server.log"),
        _dir: None,
    }
}

fn spawn_child(io: &str, args: &[&str], dir: &Path, port: u16) -> Child {
    Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir)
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
        .stderr(std::fs::File::create(dir.join("server.log")).unwrap())
        .spawn()
        .expect("could not start kividb")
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
        if !server.listens_on_v6() {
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
        if server.listens_on_v6() {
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
        if server.listens_on_v6() {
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
        if server.listens_on_v6() {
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
        if server.listens_on_v6() {
            let mut c6 = Client::connect(v6(server.port)).unwrap();
            assert_eq!(c6.cmd(&["PING"]), "+PONG", "{io}");
        }
        if let Some(mut addr) = non_loopback_ipv6().filter(|_| server.listens_on_v6()) {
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

/// Wait until the server answers at `on(port)`.
fn wait_for(server: &mut Server, on: fn(u16) -> SocketAddr) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            panic!("kividb exited ({status}):\n{}", server.log());
        }
        if let Ok(mut c) = Client::connect(on(server.port))
            && c.cmd(&["PING"]) == "+PONG"
        {
            return;
        }
        assert!(Instant::now() < deadline, "no answer:\n{}", server.log());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// `CONFIG REWRITE` writes `bind` when one was set: a server started with
/// none starts again from the rewritten file with the default list, in
/// protected mode; one started with a list keeps it.
#[test]
fn config_rewrite_writes_bind_when_one_was_set() {
    for (args, bind) in [
        (&[][..], "* -::*"),
        (&["--bind", "127.0.0.1", "-::1"][..], "127.0.0.1 -::1"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let keep = dir.path().to_path_buf();
        std::fs::write(keep.join("kividb.conf"), "").unwrap();
        let port = common::free_port();
        let mut server = spawn_in("tokio", args, keep.clone(), port);
        wait_for(&mut server, v4);
        let mut c = Client::connect(v4(port)).unwrap();
        assert_eq!(c.cmd(&["CONFIG", "REWRITE"]), "+OK");
        let text = std::fs::read_to_string(keep.join("kividb.conf")).unwrap();
        assert_eq!(
            text.lines().any(|l| l.starts_with("bind ")),
            !args.is_empty(),
            "{text}"
        );
        // Started again from the file alone.
        drop(server);
        let mut again = spawn_in("tokio", &[], keep.clone(), port);
        wait_for(&mut again, v4);
        let mut c = Client::connect(v4(port)).unwrap();
        assert_eq!(c.cmd(&["CONFIG", "GET", "bind"]), format!("bind\n{bind}"));
        if args.is_empty()
            && let Some(ip) = non_loopback_ipv4()
        {
            let mut c = Client::connect(SocketAddr::new(ip, port)).unwrap();
            let reply = c.cmd(&["PING"]);
            assert!(reply.starts_with("-DENIED"), "{ip}: {reply}");
        }
    }
}

/// `MIGRATE` to a server written as an IPv6 address.
#[test]
fn migrate_takes_an_ipv6_address() {
    if !has_ipv6() {
        return;
    }
    let source = start("tokio", &["--bind", "127.0.0.1 ::1"], v4);
    let target = start("tokio", &["--bind", "::1"], v6);
    let mut s = Client::connect(v4(source.port)).unwrap();
    assert_eq!(s.cmd(&["SET", "moving", "v"]), "+OK");
    let reply = s.cmd(&[
        "MIGRATE",
        "::1",
        &target.port.to_string(),
        "moving",
        "0",
        "5000",
    ]);
    assert_eq!(reply, "+OK");
    let mut t = Client::connect(v6(target.port)).unwrap();
    assert_eq!(t.cmd(&["GET", "moving"]), "v");
    assert_eq!(s.cmd(&["EXISTS", "moving"]), ":0");
}

/// A replica of a master at an IPv6 address: `INFO replication` writes the
/// replica's address bare, as Redis does.
#[test]
fn a_replica_of_an_ipv6_master_is_listed_by_its_bare_address() {
    if !has_ipv6() {
        return;
    }
    for io in io_models() {
        let master = start(io, &["--bind", "127.0.0.1 ::1"], v4);
        let replica = start(io, &["--bind", "127.0.0.1 ::1"], v4);
        let mut r = Client::connect(v4(replica.port)).unwrap();
        assert_eq!(
            r.cmd(&["REPLICAOF", "::1", &master.port.to_string()]),
            "+OK"
        );
        let mut m = Client::connect(v4(master.port)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let info = loop {
            let info = m.cmd(&["INFO", "replication"]);
            if info.contains("slave0:") {
                break info;
            }
            assert!(Instant::now() < deadline, "{io}: no replica:\n{info}");
            std::thread::sleep(Duration::from_millis(100));
        };
        assert!(info.contains("slave0:ip=::1,"), "{io}: {info}");
    }
}

/// The master's `INFO replication` once `listed` is true of it.
fn replication_info(m: &mut Client, io: &str, listed: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let info = m.cmd(&["INFO", "replication"]);
        if listed(&info) {
            return info;
        }
        assert!(Instant::now() < deadline, "{io}: not listed:\n{info}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A replica started with `replica-announce-ip` is listed by that address in
/// its master's `INFO replication` and `ROLE`, as in Redis; one without it,
/// by the address it connects from. So is one whose address the master
/// refuses, as too long or for a comma or a line break in it: the replica
/// syncs and is sent writes all the same, and its line reads as any other.
/// `CLIENT LIST` still shows each connection's own address.
#[test]
fn replica_announce_ip_is_reported_by_master() {
    let too_long = "a".repeat(256);
    for io in io_models() {
        let master = start(io, &[], v4);
        let announcing = start(io, &["--replica-announce-ip", "10.9.8.7"], v4);
        let plain = start(io, &[], v4);
        let refused = [
            &too_long,
            "10.9.8.7,port=1",
            "10.9.8.7\r\nslave9:ip=10.9.8.7",
        ]
        .map(|ip| start(io, &["--replica-announce-ip", ip], v4));
        for replica in [&announcing, &plain].into_iter().chain(&refused) {
            let mut r = Client::connect(v4(replica.port)).unwrap();
            assert_eq!(
                r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()]),
                "+OK"
            );
        }
        let mut m = Client::connect(v4(master.port)).unwrap();
        let info = replication_info(&mut m, io, |info| info.matches("state=online").count() == 5);
        assert!(
            info.contains(&format!("ip=10.9.8.7,port={},", announcing.port)),
            "{io}: {info}"
        );
        for replica in [&plain].into_iter().chain(&refused) {
            assert!(
                info.contains(&format!("ip=127.0.0.1,port={},", replica.port)),
                "{io}: {info}"
            );
        }
        let lines: Vec<&str> = info.lines().filter(|l| l.contains(":ip=")).collect();
        assert_eq!(lines.len(), 5, "{io}: {info}");
        for (n, line) in lines.iter().enumerate() {
            let fields = line.strip_prefix(&format!("slave{n}:")).unwrap_or("");
            let names: Vec<&str> = fields
                .split(',')
                .filter_map(|f| f.split_once('=').map(|(name, _)| name))
                .collect();
            assert_eq!(
                names,
                ["ip", "port", "state", "offset", "lag", "queued"],
                "{io}: {info}"
            );
        }
        for replica in &refused {
            assert!(
                replica
                    .log()
                    .contains("The master refused REPLCONF ip-address"),
                "{io}: {}",
                replica.log()
            );
        }
        assert_eq!(m.cmd(&["SET", "k", "v"]), "+OK", "{io}");
        assert_eq!(m.cmd(&["WAIT", "5", "10000"]), ":5", "{io}");
        let role = m.cmd(&["ROLE"]);
        assert!(
            role.contains(&format!("\n10.9.8.7\n{}\n", announcing.port)),
            "{io}: {role}"
        );
        assert!(
            role.contains(&format!("\n127.0.0.1\n{}\n", plain.port)),
            "{io}: {role}"
        );
        let clients = m.cmd(&["CLIENT", "LIST", "TYPE", "replica"]);
        assert_eq!(
            clients.matches(" addr=127.0.0.1:").count(),
            5,
            "{io}: {clients}"
        );
        assert!(!clients.contains("10.9.8.7"), "{io}: {clients}");
    }
}

/// `CONFIG SET replica-announce-ip`, under either name, is sent when the
/// replica next connects, as in Redis: the master then lists it, once, by
/// the new address, and by the one it connects from once the setting is
/// emptied.
#[test]
fn replica_announce_ip_set_at_run_time_is_sent_on_reconnect() {
    for io in io_models() {
        let master = start(io, &[], v4);
        let replica = start(io, &[], v4);
        let mut r = Client::connect(v4(replica.port)).unwrap();
        assert_eq!(
            r.cmd(&["REPLICAOF", "127.0.0.1", &master.port.to_string()]),
            "+OK"
        );
        let mut m = Client::connect(v4(master.port)).unwrap();
        let listed_as = |ip: &str| {
            let line = format!("slave0:ip={ip},port={},state=online", replica.port);
            move |info: &str| info.contains(&line) && !info.contains("slave1:")
        };
        replication_info(&mut m, io, listed_as("127.0.0.1"));
        for (name, value, ip) in [
            ("slave-announce-ip", "10.9.8.7", "10.9.8.7"),
            ("replica-announce-ip", "", "127.0.0.1"),
        ] {
            assert_eq!(r.cmd(&["CONFIG", "SET", name, value]), "+OK");
            assert_eq!(
                r.cmd(&["CONFIG", "GET", "replica-announce-ip"]),
                format!("replica-announce-ip\n{value}")
            );
            // The master lists the replica once it has sent it what it needs;
            // the replica has the link among its clients a little later.
            let deadline = Instant::now() + Duration::from_secs(20);
            while r.cmd(&["CLIENT", "KILL", "TYPE", "master"]) != ":1" {
                assert!(Instant::now() < deadline, "{io}: no link to the master");
                std::thread::sleep(Duration::from_millis(20));
            }
            replication_info(&mut m, io, listed_as(ip));
            let role = m.cmd(&["ROLE"]);
            assert!(
                role.contains(&format!("\n{ip}\n{}\n", replica.port)),
                "{io}: {role}"
            );
        }
    }
}

/// A node that still guesses its own address takes it only from a peer that
/// has shown it is a node: a connection to its bus that sends nothing a
/// node sends leaves it as it was.
#[test]
fn a_connection_to_the_bus_does_not_set_the_nodes_address() {
    let Some(ip) = non_loopback_ipv4() else {
        return;
    };
    // Until its bus listens too, which it does only after its client port.
    let mut dir = tempfile::tempdir().unwrap();
    let (child, port) = common::start_verified_cluster(|port| {
        dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kividb.conf"), "").unwrap();
        spawn_child("tokio", &["--cluster-enabled", "yes"], dir.path(), port)
    });
    let _node = Server {
        child,
        port,
        log: dir.path().join("server.log"),
        _dir: Some(dir),
    };
    let mine = |c: &mut Client| {
        c.cmd(&["CLUSTER", "NODES"])
            .lines()
            .find(|l| l.contains("myself"))
            .unwrap_or_default()
            .to_string()
    };
    let mut c = Client::connect(v4(port)).unwrap();
    let before = mine(&mut c);
    for _ in 0..3 {
        let mut bus = TcpStream::connect(SocketAddr::new(ip, port + 10_000)).unwrap();
        let _ = bus.write_all(b"*1\r\n$4\r\nPING\r\n");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(300));
    let after = mine(&mut c);
    assert!(!after.contains(&ip.to_string()), "{before}\n{after}");
    assert_eq!(before, after);
}
