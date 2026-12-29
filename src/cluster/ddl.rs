// src/cluster/ddl.rs
//
// Search index definitions across a cluster.
//
// Each node keeps its own indexes and indexes its own keys. In a cluster the
// keys of one index are spread over every master, so every master needs the
// definition. A command that defines, changes or drops an index (or an alias,
// or a dictionary) run on one master is therefore run, after it has succeeded
// there, on every other master too, over an ordinary client connection with
// the credentials replication uses (`masteruser` / `masterauth`). Replicas get
// it from their masters, as they always have.
//
// A repeat is harmless: the errors that mean "already done" (an index that
// already exists, one already dropped) count as success on the other nodes,
// and a command that fails here only for one of those reasons is still sent
// on. Running it again is how a node that missed it — down at the time, or
// added to the cluster since — is brought into line.
//
// Searching is not spread: FT.SEARCH and FT.AGGREGATE answer from the keys of
// the node they are sent to.

use crate::cluster::ClusterState;
use crate::cluster::node::NodeFlags;
use std::io::{BufRead, BufReader, Write};
use std::net::ToSocketAddrs;
use std::time::Duration;

/// The client name the forwarded copies are sent under, so that the node
/// receiving one runs it without sending it on again.
pub const FORWARDED: &str = "kividb-cluster-ddl";

/// What a node says beside [`FORWARDED`], as the connection's library name,
/// which an earlier release takes for any client's. Before the definition of an
/// index that the other lacks ([`give`]): the drops of that index it has heard
/// of. Before a drop: that drop's id. Each id in hexadecimal, after a comma.
const GIVEN: &str = "kividb-given";
const DROP: &str = "kividb-drop";

thread_local! {
    /// The id of the drop that has just run on this thread, for [`spread`].
    static DROPPED: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

const TIMEOUT: Duration = Duration::from_secs(5);

/// Whether `name` changes the index definitions every master must share.
pub fn is_definition_command(name: &str) -> bool {
    matches!(
        name,
        "FT.CREATE"
            | "FT.ALTER"
            | "FT.DROPINDEX"
            | "FT.DROP"
            | "FT.ALIASADD"
            | "FT.ALIASUPDATE"
            | "FT.ALIASDEL"
            | "FT.SYNUPDATE"
            | "FT.DICTADD"
            | "FT.DICTDEL"
    )
}

/// An error that means the command had already been applied.
fn already_done(error: &str) -> bool {
    if crate::commands::search::is_no_such_index(error) {
        return true;
    }
    let e = error.to_ascii_lowercase();
    e.contains("already exists") || e.contains("unknown index") || e.contains("does not exist")
}

/// Whether the reply this node gave means the command should go to the rest
/// of the cluster: it succeeded, or failed only because it had been done.
pub fn should_forward(reply: &[u8]) -> bool {
    match reply.strip_prefix(b"-") {
        None => true,
        Some(error) => already_done(&String::from_utf8_lossy(error)),
    }
}

/// Whether this command is a copy another master forwarded.
pub fn is_forwarded(ctx: &crate::commands::ctx::Ctx) -> bool {
    ctx.cluster.enabled
        && ctx
            .client_registry
            .get(ctx.client_id)
            .is_some_and(|c| c.name == FORWARDED)
}

/// The ids another master said after `what`, if this command is a copy it sent
/// and it said that.
fn said(ctx: &crate::commands::ctx::Ctx, what: &str) -> Option<Vec<u64>> {
    if !ctx.cluster.enabled {
        return None;
    }
    let client = ctx.client_registry.get(ctx.client_id)?;
    if client.name != FORWARDED {
        return None;
    }
    ids_after(&client.lib_name, what)
}

fn ids_after(text: &str, what: &str) -> Option<Vec<u64>> {
    let mut words = text.split(',');
    (words.next() == Some(what)).then(|| {
        words
            .filter_map(|id| u64::from_str_radix(id, 16).ok())
            .collect()
    })
}

fn with_ids(what: &str, ids: &[u64]) -> String {
    ids.iter()
        .fold(what.to_string(), |text, id| format!("{text},{id:x}"))
}

/// If this command is the definition of an index that another master found this
/// node to lack ([`give`]): the drops of that index which that master has heard
/// of.
pub fn given(ctx: &crate::commands::ctx::Ctx) -> Option<Vec<u64>> {
    said(ctx, GIVEN)
}

/// The id of the drop of an index that begins here, by which every master knows
/// it (`vector::Indexes::note_dropped`). `None` for one that is not to be noted:
/// it is not in a cluster, or applies to this node alone.
pub fn drop_id(ctx: &crate::commands::ctx::Ctx) -> Option<u64> {
    use crate::vector::DROP_UNKNOWN;
    if !ctx.cluster.enabled {
        return None;
    }
    if is_forwarded(ctx) {
        let id = said(ctx, DROP).and_then(|ids| ids.first().copied());
        return Some(id.unwrap_or(DROP_UNKNOWN));
    }
    if ctx.apply_replication || ctx.repl_state.is_slave() {
        return Some(DROP_UNKNOWN);
    }
    if !spreads(ctx) {
        return None;
    }
    let id = rand::random::<u64>().max(DROP_UNKNOWN + 1);
    DROPPED.set(Some(id));
    Some(id)
}

/// Whether a change made by this command goes to the other masters.
///
/// Not from a replica, nor for a command its master or the AOF replays,
/// nor for a copy another master forwarded. Nor inside a transaction or a
/// script: those hold the server's gates, and waiting on the network under
/// them would stall every write here; such a command applies to this node.
fn spreads(ctx: &crate::commands::ctx::Ctx) -> bool {
    !(ctx.apply_replication
        || ctx.repl_state.is_slave()
        || crate::write_gate::held_by_this_thread()
        || crate::command_gate::alone_on_this_thread()
        || is_forwarded(ctx))
}

/// Send the command in `ctx`, which this node answered with `reply`, to the
/// other masters, and give the client `reply` — or, if some of them did not
/// take it, an error that says so.
///
/// The other masters are asked by threads kept for it (`lanes`), and the
/// client's connection waits for the reply asleep: the command has run, and
/// let go of the gates. Each of them is sent the changes one at a time, in the
/// order they are left here. Not every one is sent: see [`spreads`].
pub fn spread(ctx: &mut crate::commands::ctx::Ctx, reply: Vec<u8>) -> Vec<u8> {
    let dropped = DROPPED.take();
    if !should_forward(&reply) || !spreads(ctx) {
        return reply;
    }
    let targets = others(ctx.cluster);
    if targets.is_empty() {
        return reply;
    }
    let name = String::from_utf8_lossy(ctx.cmd[0]).to_ascii_uppercase();
    let cmd: Vec<Vec<u8>> = (name == "FT.CREATE")
        .then(|| crate::commands::search::create_as_stored(ctx))
        .flatten()
        .unwrap_or_else(|| ctx.cmd.iter().map(|arg| arg.to_vec()).collect());
    let credentials = ctx.repl_state.master_credentials();
    let says = dropped.map(|id| with_ids(DROP, &[id]));
    let (tell, answer) = tokio::sync::oneshot::channel();
    let own = reply.clone();
    let asking = ctx.cluster.ddl_lanes.ask(
        targets,
        move |(host, port)| {
            send(host, *port, &credentials, &cmd, says.as_deref())
                .map_err(|e| format!("{host}:{port} ({e})"))
        },
        move |answers| {
            let _ = tell.send(match not_applied(&name, &answers) {
                None => own,
                Some(error) => crate::resp::write::resp_error(&error),
            });
        },
    );
    // Run on every master, whether or not the client is there to be told.
    asking.see_through();
    match ctx.blocking.as_mut() {
        Some(slot) if slot.awaitable && slot.parked.is_none() => {
            slot.parked = Some(crate::commands::blocking::BlockingWait::offload(
                crate::deferred::Offload::Answer(answer),
            ));
            reply
        }
        // No connection to wait: it has been run here.
        _ => reply,
    }
}

/// The other masters a definition is sent to.
fn others(cluster: &ClusterState) -> Vec<(String, u16)> {
    let me = cluster.myself();
    cluster
        .nodes
        .read()
        .values()
        .filter(|n| {
            n.id != me
                && n.flags.contains(NodeFlags::MASTER)
                && !n.flags.intersects(NodeFlags::HANDSHAKE | NodeFlags::FAIL)
                && !n.ip.is_empty()
                && n.client_port != 0
        })
        .map(|n| (n.ip.clone(), n.client_port))
        .collect()
}

/// `None` if the other masters all applied `name` (or had already); otherwise
/// the error to give the client.
fn not_applied(name: &str, answers: &[Result<(), String>]) -> Option<String> {
    let failed: Vec<&str> = answers
        .iter()
        .filter_map(|answer| answer.as_ref().err().map(String::as_str))
        .collect();
    if failed.is_empty() {
        return None;
    }
    Some(format!(
        "ERR {name} was applied on this node but not on {} of the other {} master(s): {}. \
         Run it again once they are reachable; where it was applied, a repeat changes nothing",
        failed.len(),
        answers.len(),
        failed.join("; ")
    ))
}

fn encode(parts: &[&[u8]]) -> Vec<u8> {
    let owned: Vec<Vec<u8>> = parts.iter().map(|p| p.to_vec()).collect();
    crate::resp::write::encode_resp_command(&owned)
}

/// Read one reply and say whether it was an error, skipping over the body
/// of an aggregate or bulk one (FT.DICTADD answers with an integer, the rest
/// with a status).
fn read_reply(reader: &mut impl BufRead) -> Result<Result<(), String>, String> {
    let mut line = String::new();
    if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
        return Err("connection closed".into());
    }
    let line = line.trim_end();
    let (kind, rest) = line.split_at(line.len().min(1));
    match kind {
        "-" => Ok(Err(rest.to_string())),
        "+" | ":" | "_" | "#" | "," => Ok(Ok(())),
        "$" => {
            let len: i64 = rest.parse().map_err(|_| "bad reply")?;
            if len >= 0 {
                // Read and thrown away, a piece at a time.
                let want = len as u64 + 2;
                let got = std::io::copy(
                    &mut std::io::Read::take(&mut *reader, want),
                    &mut std::io::sink(),
                )
                .map_err(|e| e.to_string())?;
                if got != want {
                    return Err("connection closed".into());
                }
            }
            Ok(Ok(()))
        }
        "*" | "%" | "~" => {
            let n: i64 = rest.parse().map_err(|_| "bad reply")?;
            let n = if kind == "%" { n.saturating_mul(2) } else { n };
            for _ in 0..n.max(0) {
                read_reply(reader)??;
            }
            Ok(Ok(()))
        }
        _ => Err(format!("unexpected reply: {line}")),
    }
}

/// Give the node at `host`, `port` the definition of an index it lacks, saying
/// which drops of it this node has heard of. The other does not take one it has
/// dropped since; that is no error here.
pub(crate) fn give(
    host: &str,
    port: u16,
    credentials: &(String, String),
    create: &[Vec<u8>],
    heard: &[u64],
) -> Result<(), String> {
    let says = with_ids(GIVEN, heard);
    send(host, port, credentials, create, Some(&says))
}

/// Run `cmd` on the node at `host`, `port`, as [`FORWARDED`], and `says` said
/// ([`GIVEN`], [`DROP`]).
fn send(
    host: &str,
    port: u16,
    (user, password): &(String, String),
    cmd: &[Vec<u8>],
    says: Option<&str>,
) -> Result<(), String> {
    let addr = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut it| it.next())
        .ok_or("could not resolve")?;
    let (stream, _) =
        crate::node_tls::connect_node(host, &addr, TIMEOUT).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);

    let mut out = Vec::new();
    let mut steps = 0;
    if !password.is_empty() {
        out.extend(if user.is_empty() {
            // As the default user, by name: `AUTH <password>` is refused by a
            // node that has no password (#135), and with the name it logs in as
            // before.
            encode(&[b"AUTH", b"default", password.as_bytes()])
        } else {
            encode(&[b"AUTH", user.as_bytes(), password.as_bytes()])
        });
        steps += 1;
    }
    if let Some(says) = says {
        let named = [&b"CLIENT"[..], b"SETINFO", b"LIB-NAME", says.as_bytes()];
        out.extend(encode(&named));
        steps += 1;
    }
    out.extend(encode(&[b"CLIENT", b"SETNAME", FORWARDED.as_bytes()]));
    out.extend(crate::resp::write::encode_resp_command(cmd));
    let writer = reader.get_mut();
    writer
        .write_all(&out)
        .and_then(|()| writer.flush())
        .map_err(|e| e.to_string())?;
    for step in 0..steps + 2 {
        match read_reply(&mut reader)? {
            Ok(()) => {}
            // Of a user that may not say it.
            Err(_) if says.is_some() && step + 1 == steps => {}
            Err(e) if step == steps + 1 && already_done(&e) => {}
            // Taken for a master in this node's view, it has just become a
            // replica: its master gives it the definition.
            Err(e) if step == steps + 1 && e.starts_with("READONLY") => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeat_is_not_a_failure() {
        assert!(should_forward(b"+OK\r\n"));
        assert!(should_forward(b":2\r\n"));
        assert!(should_forward(b"-Index already exists\r\n"));
        assert!(should_forward(b"-Unknown Index name\r\n"));
        assert!(should_forward(
            b"-SEARCH_INDEX_NOT_FOUND Index not found: idx\r\n"
        ));
        assert!(should_forward(b"-ERR no such index\r\n"));
        assert!(!should_forward(b"-ERR syntax error\r\n"));
    }

    #[test]
    fn the_ids_said_are_read_back() {
        for ids in [&[][..], &[1], &[u64::MAX, 7, 0x10]] {
            let text = with_ids(GIVEN, ids);
            assert_eq!(ids_after(&text, GIVEN).unwrap(), ids);
            assert_eq!(ids_after(&text, DROP), None);
        }
        assert_eq!(ids_after("", DROP), None);
        assert_eq!(ids_after("redis-py", GIVEN), None);
    }

    #[test]
    fn replies_of_every_shape_are_read_whole() {
        let mut r = std::io::Cursor::new(b"*2\r\n$3\r\nabc\r\n:1\r\n-ERR no\r\n+OK\r\n".to_vec());
        assert_eq!(read_reply(&mut r).unwrap(), Ok(()));
        assert_eq!(read_reply(&mut r).unwrap(), Err("ERR no".to_string()));
        assert_eq!(read_reply(&mut r).unwrap(), Ok(()));
    }
}
