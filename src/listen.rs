//! The ports clients connect to, and `CONFIG SET port` and `tls-port`
//! moving them (#24).
//!
//! Every accept loop wraps its listener in one of the types here. To move
//! the port, `CONFIG SET` binds a new socket for each loop, before it
//! answers: a port that is in use is refused then, with Redis's `Unable to
//! listen on this port`, and nothing has changed. Each loop then takes one
//! of the new sockets and drops its old one. Connections already open stay
//! open.
//!
//! On Linux the old port is closed before the reply, too: `CONFIG SET`
//! shuts the old sockets down (it keeps a copy of each for that), so a
//! connection that arrives after the reply is refused. That also ends an
//! accept that is waiting on the socket. An io_uring accept has to be ended
//! that way: dropping its future does not take it back from the kernel,
//! which goes on holding the socket, listening, and hands the next
//! connection to nobody (1.1.1 to 1.2.0-rc2).
//!
//! Port 0 is no port: a loop then has no socket and waits, until the port
//! is set again. That is how the TLS port is off, and how it is opened
//! with `CONFIG SET tls-port` on a server that started without it.
//!
//! Servers are told apart by the ports they were started on: a test
//! process runs many, each with its own.
//!
//! A port is listened on at every address of `bind`, with a socket of its
//! own for each (see [`parse_bind`]); `CONFIG SET port` moves them all
//! together.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;
use tokio::sync::watch;

/// Which of a server's ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `port`: plaintext.
    Plain,
    /// `tls-port`.
    Tls,
}

impl Kind {
    fn what(self) -> &'static str {
        match self {
            Kind::Plain => "connections",
            Kind::Tls => "TLS connections",
        }
    }
}

/// A server, by the `port` and `tls-port` it was started with.
pub type Server = (u16, u16);

/// The server `config` started.
pub fn server_of(config: &crate::config::Config) -> Server {
    (config.port, config.tls_port)
}

/// What `bind` is when it is not set: every IPv4 address, and every IPv6
/// address where the host has IPv6, as in Redis.
pub const DEFAULT_BIND: &str = "* -::*";

/// The most addresses `bind` takes, as in Redis.
const MAX_BIND: usize = 16;

/// One address of `bind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BindAddr {
    pub ip: IpAddr,
    /// Written with a `-` in front: passed over when the host does not have
    /// the address, or has no IPv6 ([`is_unavailable`]).
    pub optional: bool,
}

/// The addresses of a `bind` value, as Redis reads them: separated by
/// spaces, `*` for every IPv4 address and `::*` for every IPv6 one, each
/// optional with a `-` in front (`* -::*`, `127.0.0.1 -::1`). An IPv6
/// address may be written in brackets.
pub fn parse_bind(list: &str) -> Result<Vec<BindAddr>, String> {
    let mut out: Vec<BindAddr> = Vec::new();
    for word in list.split_whitespace() {
        let (optional, text) = match word.strip_prefix('-') {
            Some(text) => (true, text),
            None => (false, word),
        };
        let ip = match text {
            "*" => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            "::*" => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            _ => text
                .strip_prefix('[')
                .and_then(|inner| inner.strip_suffix(']'))
                .unwrap_or(text)
                .parse()
                .map_err(|_| {
                    format!(
                        "'bind': '{word}' is not an IP address (an IPv4 or IPv6 address, * for \
                         every IPv4 address, ::* for every IPv6 address)"
                    )
                })?,
        };
        if out.iter().any(|seen| seen.ip == ip) {
            return Err(format!("'bind' lists {text} twice"));
        }
        out.push(BindAddr { ip, optional });
    }
    if out.is_empty() {
        return Err("'bind' needs an address".into());
    }
    if out.len() > MAX_BIND {
        return Err(format!(
            "'bind' lists {} addresses; it takes at most {MAX_BIND}",
            out.len()
        ));
    }
    Ok(out)
}

/// Whether listening failed because the host does not have the address, or
/// has no IPv6 at all: what passes an optional `bind` address over.
pub fn is_unavailable(e: &std::io::Error) -> bool {
    if e.kind() == std::io::ErrorKind::AddrNotAvailable {
        return true;
    }
    #[cfg(unix)]
    if let Some(code) = e.raw_os_error() {
        return [
            libc::EAFNOSUPPORT,
            libc::EPFNOSUPPORT,
            libc::EPROTONOSUPPORT,
            libc::ENOPROTOOPT,
        ]
        .contains(&code);
    }
    false
}

/// What to tell the operator when a client port cannot be listened on.
pub fn cant_listen(addr: &SocketAddr, e: &std::io::Error) -> String {
    let hint = match e.kind() {
        std::io::ErrorKind::AddrInUse => {
            "Another process — often another KiviDB or Redis — is using the port. Stop it, or \
             start this server with another --port"
        }
        std::io::ErrorKind::PermissionDenied => {
            "Ports below 1024 need privileges; use a higher --port, or grant \
             CAP_NET_BIND_SERVICE"
        }
        _ if is_unavailable(e) => {
            "The bind address is not an address of this machine; check --bind, or write it \
             with a '-' in front to pass it over where the host does not have it"
        }
        _ => "Check --bind and --port",
    };
    format!("Can't listen on {addr}: {e}. {hint}")
}

/// How long an accept loop waits after `e` before it accepts again: for an
/// error that would come again at once (out of file descriptors or memory),
/// a moment, so that the loop does not spin and the other addresses' loops
/// keep their turn; for any other, not at all.
pub fn accept_pause(e: &std::io::Error) -> Option<std::time::Duration> {
    #[cfg(unix)]
    if let Some(code) = e.raw_os_error()
        && [libc::EMFILE, libc::ENFILE, libc::ENOBUFS, libc::ENOMEM].contains(&code)
    {
        return Some(std::time::Duration::from_millis(50));
    }
    #[cfg(not(unix))]
    let _ = e;
    None
}

/// Log that an optional `bind` address is passed over, and why.
pub fn passed_over(addr: &SocketAddr, e: &std::io::Error) {
    crate::log_info!("Not listening on {addr}: {e} (an optional bind address, passed over)");
}

/// One address of `bind`, with its socket on the port.
pub struct Opened {
    pub addr: SocketAddr,
    pub optional: bool,
    /// `None` on port 0: no socket until `CONFIG SET` opens the port.
    pub socket: Option<std::net::TcpListener>,
}

/// A socket on `port` at each address of `bind`, listening. An optional
/// address the host does not have is passed over, with a line in the log;
/// any other failure is the error, with what to do about it. On port 0 no
/// socket is made, and every address is kept, for `CONFIG SET` to open.
pub fn open_all(bind: &[BindAddr], port: u16) -> Result<Vec<Opened>, String> {
    let mut out = Vec::with_capacity(bind.len());
    let mut last = None;
    for each in bind {
        let addr = SocketAddr::new(each.ip, port);
        if port == 0 {
            out.push(Opened {
                addr,
                optional: each.optional,
                socket: None,
            });
            continue;
        }
        match open(addr, false) {
            Ok(socket) => out.push(Opened {
                addr,
                optional: each.optional,
                socket: Some(socket),
            }),
            Err(e) if each.optional && is_unavailable(&e) => {
                passed_over(&addr, &e);
                last = Some((addr, e));
            }
            Err(e) => return Err(cant_listen(&addr, &e)),
        }
    }
    if out.is_empty()
        && let Some((addr, e)) = last
    {
        return Err(cant_listen(&addr, &e));
    }
    Ok(out)
}

struct ServerPort {
    ip: IpAddr,
    /// An optional `bind` address: when `CONFIG SET` moves the port and
    /// this address is not available, it is passed over.
    optional: bool,
    /// What clients connect to now; 0 when there is none.
    current: AtomicU16,
    /// Accept loops listening: as many sockets are bound for a new port.
    loops: AtomicUsize,
    /// The io_uring workers share the port, each with a socket of its own.
    reuse_port: bool,
    /// Sockets bound for the new port, one for each loop to take.
    pending: Mutex<Vec<std::net::TcpListener>>,
    /// A copy of each socket listening on `current`, to shut it down with
    /// when the port moves or closes.
    #[cfg(target_os = "linux")]
    open: Mutex<Vec<socket2::Socket>>,
    moved: watch::Sender<u64>,
}

impl ServerPort {
    /// Keep `copy`, of a loop's socket on the current port.
    #[cfg(target_os = "linux")]
    fn hold(&self, copy: std::io::Result<socket2::Socket>) {
        match copy {
            Ok(copy) => self.open.lock().push(copy),
            Err(e) => crate::log_warn!("CONFIG SET port: can't keep the listening socket: {e}"),
        }
    }

    /// Stop the sockets of the port clients connected to until now from
    /// taking connections, and keep `now` instead.
    #[cfg(target_os = "linux")]
    fn shut_old(&self, now: Vec<socket2::Socket>) {
        let old = std::mem::replace(&mut *self.open.lock(), now);
        for socket in old {
            // A listening socket that is shut down listens no more: the
            // kernel refuses connections to it from then on, resets those
            // still waiting to be accepted, and ends the accept waiting on
            // it, with EINVAL.
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }

    /// Take no more connections on this address: see [`move_to`] with 0.
    fn close(&self, kind: Kind) {
        // Each accept loop lets its socket go as it wakes to this, a moment
        // after the reply: it is not waited for, as on io_uring this runs on
        // the very thread of one of those loops. On Linux the sockets are
        // shut down here, before the reply.
        self.pending.lock().clear();
        let old = self.current.swap(0, Ordering::SeqCst);
        self.moved.send_modify(|n| *n += 1);
        #[cfg(target_os = "linux")]
        self.shut_old(Vec::new());
        if old != 0 {
            crate::log_info!(
                "No longer accepting {} on {}; the ones open stay open",
                kind.what(),
                SocketAddr::new(self.ip, old)
            );
        }
    }
}

type Ports = HashMap<(Server, Kind, IpAddr), Arc<ServerPort>>;

static SERVERS: LazyLock<Mutex<Ports>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The addresses `server` listens on for `kind`, IPv4 first.
fn server_ports(server: Server, kind: Kind) -> Vec<Arc<ServerPort>> {
    let mut ports: Vec<_> = SERVERS
        .lock()
        .iter()
        .filter(|((s, k, _), _)| *s == server && *k == kind)
        .map(|(_, port)| Arc::clone(port))
        .collect();
    ports.sort_by_key(|port| port.ip);
    ports
}

/// The port of `kind` that `server` listens on now; 0 when it has none.
pub fn current_port(server: Server, kind: Kind) -> u16 {
    let ports = server_ports(server, kind);
    if ports.is_empty() {
        return match kind {
            Kind::Plain => server.0,
            Kind::Tls => server.1,
        };
    }
    // An optional address passed over has none, while the others have it.
    ports
        .iter()
        .map(|port| port.current.load(Ordering::SeqCst))
        .max()
        .unwrap_or(0)
}

/// One accept loop's part: told when the port moves.
pub struct PortWatch {
    server: Arc<ServerPort>,
    moved: watch::Receiver<u64>,
}

impl PortWatch {
    fn register(
        server: Server,
        kind: Kind,
        addr: SocketAddr,
        optional: bool,
        open: bool,
        reuse_port: bool,
    ) -> Self {
        let key = (server, kind, addr.ip());
        let server = Arc::clone(SERVERS.lock().entry(key).or_insert_with(|| {
            Arc::new(ServerPort {
                ip: addr.ip(),
                optional,
                current: AtomicU16::new(if open { addr.port() } else { 0 }),
                loops: AtomicUsize::new(0),
                reuse_port,
                pending: Mutex::new(Vec::new()),
                #[cfg(target_os = "linux")]
                open: Mutex::new(Vec::new()),
                moved: watch::channel(0).0,
            })
        }));
        server.loops.fetch_add(1, Ordering::SeqCst);
        let moved = server.moved.subscribe();
        PortWatch { server, moved }
    }

    /// Whether the port has moved, or closed, since this loop last looked.
    fn has_moved(&self) -> bool {
        self.moved.has_changed().unwrap_or(false)
    }

    /// The socket for the new port once the port has moved, or `None` once
    /// it is closed.
    async fn next(&mut self) -> Option<std::net::TcpListener> {
        loop {
            if self.moved.changed().await.is_err() {
                // The sender lives as long as `server`: never.
                std::future::pending::<()>().await;
            }
            if self.server.current.load(Ordering::SeqCst) == 0 {
                return None;
            }
            if let Some(socket) = self.server.pending.lock().pop() {
                return Some(socket);
            }
        }
    }
}

impl Drop for PortWatch {
    fn drop(&mut self) {
        // The last loop of the port is gone, and with it what accepted:
        // the copies would keep the port listening, for nobody.
        #[cfg(target_os = "linux")]
        if self.server.loops.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.server.shut_old(Vec::new());
        }
        #[cfg(not(target_os = "linux"))]
        self.server.loops.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Stop the io_uring workers' ports from taking connections: the process is
/// shutting down (`SHUTDOWN`, SIGTERM, SIGINT).
///
/// The kernel does not let go of a socket that an io_uring accept is waiting
/// on when the process ends: it does when it tears the ring down, after the
/// process is gone, and until then the port takes connections for nobody.
/// A client that connected in that moment, as a restart was awaited, held a
/// connection that was reset before the new server answered on it.
/// A socket shut down listens no more, and the accept waiting on it ends.
///
/// The TLS port's loop is Tokio's, whose socket is closed with the process.
#[cfg(target_os = "linux")]
pub fn stop_uring_ports() {
    let ports: Vec<_> = SERVERS
        .lock()
        .values()
        .filter(|port| port.reuse_port)
        .cloned()
        .collect();
    for port in ports {
        port.shut_old(Vec::new());
    }
}

/// `CONFIG SET port` or `tls-port`: listen on `port` instead, or on none
/// for 0, or say why not.
pub fn move_to(server: Server, kind: Kind, port: u16) -> Result<(), String> {
    let ports = server_ports(server, kind);
    if ports.is_empty() {
        return Err("the server is not listening".into());
    }
    let old = ports
        .iter()
        .map(|port| port.current.load(Ordering::SeqCst))
        .max()
        .unwrap_or(0);
    if port == old {
        return Ok(());
    }
    if port == 0 {
        for each in &ports {
            each.close(kind);
        }
        return Ok(());
    }
    // The sockets for every address, before anything changes: all of them
    // or none. On an error those bound are dropped, and nothing has changed.
    // An optional address that is not available is passed over.
    struct Bound {
        sockets: Vec<std::net::TcpListener>,
        #[cfg(target_os = "linux")]
        copies: Vec<socket2::Socket>,
    }
    let mut bound: Vec<Option<Bound>> = Vec::with_capacity(ports.len());
    let mut last = None;
    for each in &ports {
        let addr = SocketAddr::new(each.ip, port);
        let loops = each.loops.load(Ordering::SeqCst).max(1);
        let sockets = match bind_all(addr, loops, each.reuse_port) {
            Ok(sockets) => sockets,
            Err(e) if each.optional && is_unavailable(&e) => {
                last = Some(e.to_string());
                bound.push(None);
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        #[cfg(target_os = "linux")]
        let copies = sockets
            .iter()
            .map(|socket| socket2::SockRef::from(socket).try_clone())
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        bound.push(Some(Bound {
            sockets,
            #[cfg(target_os = "linux")]
            copies,
        }));
    }
    if bound.iter().all(Option::is_none) {
        return Err(last.unwrap_or_else(|| "no address to listen on".into()));
    }
    for (each, bound) in ports.iter().zip(bound) {
        let addr = SocketAddr::new(each.ip, port);
        let Some(bound) = bound else {
            crate::log_info!("Not listening on {addr}: an optional bind address, passed over");
            each.close(kind);
            continue;
        };
        *each.pending.lock() = bound.sockets;
        each.current.store(port, Ordering::SeqCst);
        // Before the old sockets are shut down: a loop whose accept that
        // ends knows from this why.
        each.moved.send_modify(|n| *n += 1);
        #[cfg(target_os = "linux")]
        each.shut_old(bound.copies);
        crate::log_info!("Ready to accept {} on {addr}", kind.what());
    }
    Ok(())
}

/// A socket for each of `loops` on `addr`, listening.
fn bind_all(
    addr: SocketAddr,
    loops: usize,
    reuse_port: bool,
) -> std::io::Result<Vec<std::net::TcpListener>> {
    #[cfg(target_os = "linux")]
    if reuse_port {
        // With SO_REUSEPORT the kernel lets any socket that set it share
        // the port, another server's too: a probe without it is refused if
        // anything at all listens on the port. Once, before the first of
        // ours: our own would refuse it after that (up to 1.2.0-rc2 it was
        // made for each, and every port was "in use").
        socket(addr)?.bind(&addr.into())?;
    }
    (0..loops).map(|_| open(addr, reuse_port)).collect()
}

/// A socket for `addr`, set up as the listener the server started with: a
/// port in TIME_WAIT is free. An IPv6 socket takes IPv6 only, as in Redis:
/// IPv4 clients come in on the IPv4 address's socket, and a client's
/// address is never an IPv4-mapped one.
pub fn socket(addr: SocketAddr) -> std::io::Result<socket2::Socket> {
    let socket = socket2::Socket::new(
        socket2::Domain::for_address(addr),
        socket2::Type::STREAM,
        None,
    )?;
    if addr.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    Ok(socket)
}

/// One socket on `addr`, listening and non-blocking, as the server sets its
/// sockets: with `reuse_port` (Linux), one of the io_uring workers', which
/// share the port.
pub fn open(addr: SocketAddr, reuse_port: bool) -> std::io::Result<std::net::TcpListener> {
    let socket = socket(addr)?;
    #[cfg(target_os = "linux")]
    if reuse_port {
        socket.set_reuse_port(true)?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = reuse_port;
    socket.bind(&addr.into())?;
    socket.listen(1024)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

/// What an accept loop woke to.
enum Woke<A> {
    Accepted(A),
    Moved(Option<std::net::TcpListener>),
}

/// A Tokio accept loop's listener.
pub struct Listener {
    inner: Option<tokio::net::TcpListener>,
    watch: PortWatch,
}

impl Listener {
    /// The loop of `server`'s port of `kind`, listening with `inner` on
    /// `addr` (an `optional` address of `bind`); with no `inner`, on no
    /// port until one is set.
    pub fn new(
        inner: Option<tokio::net::TcpListener>,
        addr: SocketAddr,
        optional: bool,
        server: Server,
        kind: Kind,
    ) -> Self {
        let watch = PortWatch::register(server, kind, addr, optional, inner.is_some(), false);
        #[cfg(target_os = "linux")]
        if let Some(inner) = &inner {
            watch.server.hold(socket2::SockRef::from(inner).try_clone());
        }
        Listener { inner, watch }
    }

    /// The next connection, on whichever port is current.
    pub async fn accept(&mut self) -> std::io::Result<(tokio::net::TcpStream, SocketAddr)> {
        loop {
            let woke = tokio::select! {
                accepted = async {
                    match &self.inner {
                        Some(inner) => inner.accept().await,
                        None => std::future::pending().await,
                    }
                } => Woke::Accepted(accepted),
                // Dropping a Tokio accept loses nothing: it takes a
                // connection only when it is polled.
                socket = self.watch.next() => Woke::Moved(socket),
            };
            let socket = match woke {
                // Shut down by `move_to`.
                Woke::Accepted(Err(_)) if self.watch.has_moved() => self.watch.next().await,
                Woke::Accepted(Err(e)) => {
                    if let Some(pause) = accept_pause(&e) {
                        tokio::time::sleep(pause).await;
                    }
                    return Err(e);
                }
                Woke::Accepted(accepted) => return accepted,
                Woke::Moved(socket) => socket,
            };
            match socket.map(tokio::net::TcpListener::from_std) {
                None => self.inner = None,
                Some(Ok(moved)) => self.inner = Some(moved),
                Some(Err(e)) => crate::log_warn!("CONFIG SET port: {e}"),
            }
        }
    }
}

/// The Tokio accept loops of a port, one for each address of `bind`, taken
/// as one: the next connection on any of them.
pub struct Listeners {
    each: Vec<Listener>,
    /// Which is asked first next time, so that a busy address does not keep
    /// the others waiting.
    next: usize,
}

impl Listeners {
    /// The listeners of `server`'s port of `kind`, from [`open_all`].
    pub fn new(opened: Vec<Opened>, server: Server, kind: Kind) -> std::io::Result<Self> {
        let each = opened
            .into_iter()
            .map(|opened| {
                let inner = opened
                    .socket
                    .map(tokio::net::TcpListener::from_std)
                    .transpose()?;
                Ok(Listener::new(
                    inner,
                    opened.addr,
                    opened.optional,
                    server,
                    kind,
                ))
            })
            .collect::<std::io::Result<Vec<_>>>()?;
        Ok(Listeners { each, next: 0 })
    }

    /// The next connection on any of the addresses. Cancel-safe, as a
    /// [`Listener`]'s accept is: a connection is taken only when it is
    /// returned.
    pub async fn accept(&mut self) -> std::io::Result<(tokio::net::TcpStream, SocketAddr)> {
        match self.each.as_mut_slice() {
            [] => std::future::pending().await,
            [one] => one.accept().await,
            many => {
                let first = self.next % many.len();
                self.next = first + 1;
                let mut accepts: Vec<_> = many
                    .iter_mut()
                    .map(|listener| Box::pin(listener.accept()))
                    .collect();
                accepts.rotate_left(first);
                std::future::poll_fn(|cx| {
                    for accept in &mut accepts {
                        if let std::task::Poll::Ready(accepted) =
                            std::future::Future::poll(accept.as_mut(), cx)
                        {
                            return std::task::Poll::Ready(accepted);
                        }
                    }
                    std::task::Poll::Pending
                })
                .await
            }
        }
    }
}

/// An io_uring worker's listener.
#[cfg(target_os = "linux")]
pub struct UringListener {
    inner: Option<tokio_uring::net::TcpListener>,
    watch: PortWatch,
}

#[cfg(target_os = "linux")]
impl UringListener {
    /// As [`Listener::new`], for the plaintext port.
    pub fn new(
        inner: Option<tokio_uring::net::TcpListener>,
        server: Server,
        addr: SocketAddr,
        optional: bool,
    ) -> Self {
        let watch = PortWatch::register(server, Kind::Plain, addr, optional, inner.is_some(), true);
        if let Some(inner) = &inner {
            watch.server.hold(copy_of(inner));
        }
        UringListener { inner, watch }
    }

    /// The next connection, on whichever port is current.
    pub async fn accept(&mut self) -> std::io::Result<(tokio_uring::net::TcpStream, SocketAddr)> {
        loop {
            let Some(inner) = &self.inner else {
                self.inner = self
                    .watch
                    .next()
                    .await
                    .map(tokio_uring::net::TcpListener::from_std);
                continue;
            };
            // The accept is in the kernel from its first poll until it
            // completes, and dropping its future does not take it back:
            // the socket would stay open and listening until a connection
            // came, and that one would be accepted for nobody, and hang. So
            // the accept is always awaited to the end, here once the socket
            // is shut down (by `move_to`, and here again), which ends it at
            // once.
            let (socket, raced) = {
                let accept = inner.accept();
                tokio::pin!(accept);
                let woke = tokio::select! {
                    accepted = &mut accept => Woke::Accepted(accepted),
                    socket = self.watch.next() => Woke::Moved(socket),
                };
                match woke {
                    Woke::Accepted(Err(_)) if self.watch.has_moved() => {
                        (self.watch.next().await, None)
                    }
                    Woke::Accepted(Err(e)) => {
                        if let Some(pause) = accept_pause(&e) {
                            tokio::time::sleep(pause).await;
                        }
                        return Err(e);
                    }
                    Woke::Accepted(accepted) => return accepted,
                    Woke::Moved(socket) => {
                        shut_down(inner);
                        (socket, accept.await.ok())
                    }
                }
            };
            self.inner = socket.map(tokio_uring::net::TcpListener::from_std);
            // A connection accepted as the port moved is served.
            if let Some(accepted) = raced {
                return Ok(accepted);
            }
        }
    }
}

/// A copy of `listener`'s socket.
#[cfg(target_os = "linux")]
fn copy_of(listener: &tokio_uring::net::TcpListener) -> std::io::Result<socket2::Socket> {
    use std::os::fd::{AsRawFd, BorrowedFd};
    // SAFETY: the descriptor is open as long as `listener` is, and it is
    // borrowed only to be duplicated.
    let fd = unsafe { BorrowedFd::borrow_raw(listener.as_raw_fd()) };
    Ok(socket2::Socket::from(fd.try_clone_to_owned()?))
}

/// Shut `listener`'s socket down: see [`ServerPort::shut_old`].
#[cfg(target_os = "linux")]
fn shut_down(listener: &tokio_uring::net::TcpListener) {
    use std::os::fd::AsRawFd;
    // SAFETY: a plain system call on a descriptor that `listener` keeps
    // open. It fails harmlessly on a socket already shut down.
    unsafe {
        libc::shutdown(listener.as_raw_fd(), libc::SHUT_RDWR);
    }
}

/// `tcp-keepalive`: how many seconds a client's connection may be silent
/// before the kernel starts to probe it, 300 as in Redis; 0 leaves the
/// kernel's keepalive off. Read as each connection is accepted, so a
/// `CONFIG SET` applies to the connections accepted after it, as in Redis.
pub static TCP_KEEPALIVE_SECS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(300);

/// TCP keepalive on a client's socket just accepted, as Redis sets it: the
/// first probe after `tcp-keepalive` seconds of silence and, where the
/// system lets them be set, the next ones a third of that apart, and the
/// connection given up after three unanswered. A peer that has gone without
/// closing its connection is then found, and the connection closed. Nothing
/// is set with `tcp-keepalive 0`.
pub fn keep_alive(socket: socket2::SockRef<'_>) {
    let secs = TCP_KEEPALIVE_SECS.load(Ordering::Relaxed);
    if secs == 0 {
        return;
    }
    let keepalive = socket2::TcpKeepalive::new().with_time(std::time::Duration::from_secs(secs));
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
    ))]
    let keepalive = keepalive.with_interval(std::time::Duration::from_secs((secs / 3).max(1)));
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "macos",
        target_os = "ios",
    ))]
    let keepalive = keepalive.with_retries(3);
    if let Err(e) = socket.set_tcp_keepalive(&keepalive) {
        crate::log_throttled!(
            60,
            crate::loglevel::WARN,
            "tcp-keepalive {secs}: cannot set it on a client's connection: {e}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(ip: &str, optional: bool) -> BindAddr {
        BindAddr {
            ip: ip.parse().unwrap(),
            optional,
        }
    }

    #[test]
    fn bind_is_read_as_redis_reads_it() {
        assert_eq!(
            parse_bind(DEFAULT_BIND).unwrap(),
            [addr("0.0.0.0", false), addr("::", true)]
        );
        assert_eq!(
            parse_bind("127.0.0.1 -::1").unwrap(),
            [addr("127.0.0.1", false), addr("::1", true)]
        );
        assert_eq!(
            parse_bind("  [::1]   -10.0.0.1 ").unwrap(),
            [addr("::1", false), addr("10.0.0.1", true)]
        );
        assert_eq!(parse_bind("::*").unwrap(), [addr("::", false)]);
        for bad in [
            "",
            "   ",
            "localhost",
            "-",
            "1.2.3.4.5",
            "::1 [::1]",
            "* 0.0.0.0",
        ] {
            assert!(parse_bind(bad).is_err(), "{bad:?}");
        }
        let sixteen: Vec<String> = (1..=16).map(|i| format!("10.0.0.{i}")).collect();
        assert_eq!(parse_bind(&sixteen.join(" ")).unwrap().len(), 16);
        let seventeen: Vec<String> = (1..=17).map(|i| format!("10.0.0.{i}")).collect();
        assert!(parse_bind(&seventeen.join(" ")).is_err());
    }

    #[test]
    fn an_address_the_host_does_not_have_is_unavailable() {
        use std::io::{Error, ErrorKind};
        assert!(is_unavailable(&Error::from(ErrorKind::AddrNotAvailable)));
        #[cfg(unix)]
        assert!(is_unavailable(&Error::from_raw_os_error(
            libc::EAFNOSUPPORT
        )));
        assert!(!is_unavailable(&Error::from(ErrorKind::AddrInUse)));
        assert!(!is_unavailable(&Error::from(ErrorKind::PermissionDenied)));
        #[cfg(unix)]
        assert!(accept_pause(&Error::from_raw_os_error(libc::EMFILE)).is_some());
        assert!(accept_pause(&Error::from(ErrorKind::ConnectionAborted)).is_none());
        // 192.0.2.0/24 is for documentation: no host has it.
        let e = open("192.0.2.1:0".parse().unwrap(), false).unwrap_err();
        assert!(is_unavailable(&e), "{e}");
    }

    /// An IPv6 socket takes IPv6 only, so that the IPv4 socket on the same
    /// port can be had beside it, and no client is IPv4-mapped.
    #[test]
    fn ipv6_and_ipv4_sockets_share_a_port() {
        let Ok(v6) = open("[::]:0".parse().unwrap(), false) else {
            return; // No IPv6 on this host.
        };
        assert!(socket2::SockRef::from(&v6).only_v6().unwrap());
        let port = v6.local_addr().unwrap().port();
        let v4 = open(SocketAddr::from(([0, 0, 0, 0], port)), false);
        assert!(v4.is_ok(), "{v4:?}");
    }
}
