// src/protected_mode.rs
//
// `protected-mode`, as in Redis: while the `default` user has no password and
// no `bind` address was configured, a client that is not on this machine is
// told so and disconnected. Without it a server installed with no
// configuration, listening on every address, took commands from anyone who
// could reach it. A `bind` that was set is taken as meant, as in Redis
// before 7. The same holds over IPv4 and IPv6: only a loopback address
// (`127.0.0.0/8`, `::1`) is on this machine.

use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(true);
/// Set when `bind` was configured: then protected mode does not apply.
static BIND_EXPLICIT: AtomicBool = AtomicBool::new(false);

pub fn set_bind_explicit(explicit: bool) {
    BIND_EXPLICIT.store(explicit, Ordering::Relaxed);
}

pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

const DENIED: &[u8] = b"-DENIED KiviDB is running in protected mode because protected mode is \
enabled and no password is set for the default user. In this mode connections are only \
accepted from the loopback interface. To accept connections from other machines, do one of \
these: 1) set a password for the default user (requirepass, or ACL SETUSER default \
>password); 2) send 'CONFIG SET protected-mode no' from the loopback interface; 3) set \
'protected-mode no' in the configuration file and restart; 4) start the server with \
'--protected-mode no'. Make sure the server cannot be reached from the internet if you \
choose 2, 3 or 4.\r\n";

/// The reply that turns a client away, or `None` if it may connect.
pub fn refusal(acl_store: &crate::acl::AclStore, peer_addr: &str) -> Option<&'static [u8]> {
    if !is_on() || BIND_EXPLICIT.load(Ordering::Relaxed) || is_local(peer_addr) {
        return None;
    }
    let open = acl_store
        .read()
        .get("default")
        .is_none_or(|user| user.nopass);
    open.then_some(DENIED)
}

/// Whether a client at `peer_addr` is on this machine.
pub(crate) fn is_local(peer_addr: &str) -> bool {
    match peer_ip(peer_addr) {
        // An IPv4-mapped address (`::ffff:a.b.c.d`) is judged as its IPv4
        // address.
        Some(ip) => ip.to_canonical().is_loopback(),
        // Not an IP address: not known to be on this machine.
        None => false,
    }
}

/// The IP address of a client's address as `CLIENT LIST` writes it:
/// `127.0.0.1:5000`, `[::1]:5000`, or a link-local one with its interface,
/// `[fe80::1%2]:5000` or `[fe80::1%eth0]:5000`.
fn peer_ip(peer_addr: &str) -> Option<std::net::IpAddr> {
    if let Ok(addr) = peer_addr.parse::<std::net::SocketAddr>() {
        return Some(addr.ip());
    }
    let (host, port) = peer_addr.rsplit_once(':')?;
    port.parse::<u16>().ok()?;
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    let host = host.split_once('%').map_or(host, |(ip, _interface)| ip);
    host.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clients_of_this_machine_are_local() {
        assert!(is_local("127.0.0.1:5000"));
        assert!(is_local("[::1]:5000"));
        assert!(is_local("[::ffff:127.0.0.1]:5000"));
        // An address that cannot be read is not taken for this machine's.
        assert!(!is_local("/tmp/kividb.sock"));
        assert!(!is_local(""));
        assert!(!is_local("not an address"));
        assert!(!is_local("[::1]"));
        assert!(!is_local("10.0.0.7:5000"));
        assert!(!is_local("[::ffff:10.0.0.7]:5000"));
        assert!(!is_local("[2001:db8::1]:5000"));
        // A link-local client, with its interface.
        assert!(!is_local("[fe80::1%2]:5000"));
        assert!(!is_local("[fe80::1%eth0]:5000"));
        assert!(!is_local("[::]:5000"));
        assert!(!is_local("[::ffff:192.168.1.9]:6379"));
        assert!(is_local("127.8.9.10:5000"));
    }

    /// A client with no password set: served from loopback over IPv4 and
    /// IPv6, refused from anywhere else over either.
    #[test]
    fn protected_mode_refuses_every_other_address_over_ipv6_too() {
        // The switches are the process's: checked as they are by default.
        if !is_on() || BIND_EXPLICIT.load(Ordering::Relaxed) {
            return;
        }
        let open = crate::acl::new_acl_store("");
        for served in ["127.0.0.1:5000", "[::1]:5000", "[::ffff:127.0.0.1]:5000"] {
            assert!(refusal(&open, served).is_none(), "{served}");
        }
        for refused in [
            "10.0.0.7:5000",
            "[2001:db8::1]:5000",
            "[fe80::1%3]:5000",
            "[::ffff:10.0.0.7]:5000",
        ] {
            assert!(refusal(&open, refused).is_some(), "{refused}");
        }
    }
}
