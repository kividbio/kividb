//! `replica-serve-stale-data no`: a replica whose link to its master is not
//! up answers `-MASTERDOWN` instead of the data it holds, except to the
//! commands Redis flags `stale` (connection, server and pub/sub commands;
//! see [`allowed`]). Under the default, `yes`, it answers from what it has.
//!
//! "Up" is `master_link_status:up`: synced and streaming. A replica that is
//! connecting, or still taking its master's dataset, is not up.
//!
//! Where it is checked: for a client's command, after `READONLY` and
//! `LOADING`, in the per-command check the ACL already has
//! (`handler::acl_refusal`). That check runs only while
//! `acl::RESTRICTED_CMD_CLIENTS` is not zero, and the setting counts there
//! as one more while it is `no` on a replica ([`refresh`]): a master, and a
//! replica that serves stale data, run nothing more per command. A command
//! queued in `MULTI` is refused as it is queued, an `EXEC` whose queue holds
//! a command that is not allowed is refused whole (`transaction`), and
//! `WAIT` and `WAITAOF`, which the connection loop answers itself, are
//! checked there. A script (`EVAL`, `FCALL` and their read-only forms) is
//! refused as a whole: none of it runs.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::ReplState;

/// Redis's reply.
pub const MASTERDOWN: &str =
    "MASTERDOWN Link with MASTER is down and replica-serve-stale-data is set to 'no'.";

/// `replica-serve-stale-data`: `yes` (true), the default, or `no`.
static SERVE_STALE: AtomicBool = AtomicBool::new(true);

/// Whether this server is a replica, as [`note_role`] was last told.
static REPLICA: AtomicBool = AtomicBool::new(false);

/// Whether the check is counted in `acl::RESTRICTED_CMD_CLIENTS` (1) or
/// not (0). Changed only under [`COUNTING`].
static COUNTED: AtomicUsize = AtomicUsize::new(0);
static COUNTING: Mutex<()> = Mutex::new(());

/// `CONFIG SET replica-serve-stale-data`, and the configuration file.
pub fn set_serve_stale(yes: bool) {
    SERVE_STALE.store(yes, Ordering::Relaxed);
    refresh();
}

/// The server has become a replica (`true`) or a master.
pub fn note_role(replica: bool) {
    REPLICA.store(replica, Ordering::Relaxed);
    refresh();
}

/// Count the check in `acl::RESTRICTED_CMD_CLIENTS` while it can refuse
/// anything: on a replica, with `no`.
fn refresh() {
    let _counting = COUNTING.lock().unwrap_or_else(|e| e.into_inner());
    let wanted =
        usize::from(REPLICA.load(Ordering::Relaxed) && !SERVE_STALE.load(Ordering::Relaxed));
    let counted = COUNTED.load(Ordering::Relaxed);
    if wanted == counted {
        return;
    }
    if wanted == 1 {
        crate::acl::RESTRICTED_CMD_CLIENTS.fetch_add(1, Ordering::Relaxed);
    } else {
        crate::acl::RESTRICTED_CMD_CLIENTS.fetch_sub(1, Ordering::Relaxed);
    }
    COUNTED.store(wanted, Ordering::Relaxed);
}

/// How much of `acl::RESTRICTED_CMD_CLIENTS` is this check's: 0 or 1.
#[inline]
pub fn counted() -> usize {
    COUNTED.load(Ordering::Relaxed)
}

/// Whether a replica refuses what is not [`allowed`] now: `no`, and its
/// link to its master not up.
#[inline]
pub fn refusing(repl_state: &ReplState) -> bool {
    !SERVE_STALE.load(Ordering::Relaxed)
        && repl_state.is_slave()
        && !repl_state.slave_link_up.load(Ordering::Acquire)
}

/// The refusal of command `name` (in capitals) for a client, or `None`.
pub fn refusal(repl_state: &ReplState, name: &str, cmd: &[&[u8]]) -> Option<Vec<u8>> {
    (refusing(repl_state) && !allowed(name, cmd))
        .then(|| crate::resp::write::resp_error(MASTERDOWN))
}

/// `EXEC`'s refusal when its queue holds a command that is not [`allowed`]:
/// the transaction is discarded whole, as Redis discards it.
pub fn exec_refusal(repl_state: &ReplState, queue: &[Vec<Vec<u8>>]) -> Option<&'static str> {
    if !refusing(repl_state) {
        return None;
    }
    queue
        .iter()
        .any(|queued| {
            let Some(cmd0) = queued.first() else {
                return false;
            };
            let parts: Vec<&[u8]> = queued.iter().map(Vec::as_slice).collect();
            !allowed(&String::from_utf8_lossy(cmd0).to_ascii_uppercase(), &parts)
        })
        .then_some(MASTERDOWN)
}

/// Whether command `name` (in capitals), with its arguments, is answered by
/// a replica that does not serve stale data while its link is down: the
/// commands, and subcommands, Valkey's command table flags `STALE`. The
/// scripting commands are not: a script is refused whole on such a replica,
/// as Redis refuses one.
pub fn allowed(name: &str, cmd: &[&[u8]]) -> bool {
    let sub = || {
        cmd.get(1)
            .map(|sub| String::from_utf8_lossy(sub).to_ascii_uppercase())
            .unwrap_or_default()
    };
    match name {
        "AUTH" | "COMMAND" | "DEBUG" | "DISCARD" | "ECHO" | "EXEC" | "FAILOVER" | "HELLO"
        | "INFO" | "LASTSAVE" | "MONITOR" | "MULTI" | "PSUBSCRIBE" | "PSYNC" | "PUBLISH"
        | "PUNSUBSCRIBE" | "QUIT" | "READONLY" | "READWRITE" | "REPLCONF" | "REPLICAOF"
        | "RESET" | "ROLE" | "SELECT" | "SHUTDOWN" | "SLAVEOF" | "SPUBLISH" | "SSUBSCRIBE"
        | "SUBSCRIBE" | "SUNSUBSCRIBE" | "SYNC" | "TIME" | "UNSUBSCRIBE" | "UNWATCH" | "WATCH" => {
            true
        }
        // Every subcommand.
        "ACL" | "CLIENT" | "CLUSTER" | "COMMANDLOG" | "CONFIG" | "HOTKEYS" | "LATENCY"
        | "PUBSUB" | "SLOWLOG" => true,
        "SCRIPT" => matches!(
            sub().as_str(),
            "EXISTS" | "FLUSH" | "HELP" | "LOAD" | "SHOW"
        ),
        "FUNCTION" | "MEMORY" | "MODULE" | "OBJECT" | "SENTINEL" | "XGROUP" | "XINFO" => {
            sub() == "HELP"
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_a_stale_replica_answers() {
        for name in [
            "INFO",
            "PUBLISH",
            "SUBSCRIBE",
            "REPLICAOF",
            "ECHO",
            "TIME",
            "ROLE",
        ] {
            assert!(allowed(name, &[name.as_bytes()]), "{name}");
        }
        for (cmd, yes) in [
            (&[&b"CONFIG"[..], b"GET", b"port"][..], true),
            (&[b"CLIENT", b"LIST"], true),
            (&[b"SCRIPT", b"load", b"return 1"], true),
            (&[b"SCRIPT", b"KILL"], false),
            (&[b"OBJECT", b"help"], true),
            (&[b"OBJECT", b"ENCODING", b"k"], false),
            (&[b"MEMORY", b"USAGE", b"k"], false),
            (&[b"FUNCTION", b"LIST"], false),
        ] {
            let name = String::from_utf8_lossy(cmd[0]).to_ascii_uppercase();
            assert_eq!(allowed(&name, cmd), yes, "{cmd:?}");
        }
        for name in [
            "GET",
            "PING",
            "DBSIZE",
            "KEYS",
            "SCAN",
            "WAIT",
            "WAITAOF",
            "EVAL",
            "EVALSHA",
            "EVAL_RO",
            "FCALL",
            "FCALL_RO",
            "SAVE",
            "BGSAVE",
            "FT.SEARCH",
        ] {
            assert!(!allowed(name, &[name.as_bytes()]), "{name}");
        }
    }
}
