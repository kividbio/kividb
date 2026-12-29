// src/commands/cluster.rs
//
// CLUSTER subcommands. Step 2 implements the read-only surface plus
// CLUSTER MYID. Mutating subcommands (ADDSLOTS, MEET, FORGET, SETSLOT,
// etc.) come in Step 4 and beyond.

use crate::cluster::{
    CLUSTER_SLOTS, ClusterState, MigrationState, NodeFlags, NodeId, key_hash_slot, node_id_str,
};
use crate::commands::ctx::Ctx;
use crate::resp::write::*;
use std::sync::Arc;

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    let cmd = &ctx.cmd;

    match name {
        "CLUSTER" => {
            if cmd.len() < 2 {
                return Some(resp_error(
                    "ERR wrong number of arguments for 'cluster' command",
                ));
            }
            let sub = String::from_utf8_lossy(cmd[1]).to_ascii_uppercase();
            Some(handle_cluster(ctx, &sub))
        }
        "ASKING" => Some(cmd_asking(ctx)),
        "READONLY" => Some(cmd_readonly(ctx)),
        "READWRITE" => Some(cmd_readwrite(ctx)),
        _ => None,
    }
}

fn handle_cluster(ctx: &mut Ctx, sub: &str) -> Vec<u8> {
    let state: &Arc<ClusterState> = ctx.cluster;

    // Subcommands that work even when cluster is disabled: INFO reports
    // `cluster_enabled:0` on a standalone, and KEYSLOT is a pure hash of a
    // key — nothing about either says "cluster". The replies a client
    // would read as one — a slot table, a node table — refuse instead
    // (#899): an empty `CLUSTER SLOTS` answer makes the client take a
    // standalone for a cluster.
    match sub {
        "INFO" => return cmd_info(state),
        "KEYSLOT" => return cmd_keyslot(&ctx.cmd),

        // Mutating — require cluster mode (each handler checks via state.enabled)
        "ADDSLOTS" => return cmd_addslots(ctx),
        "DELSLOTS" => return cmd_delslots(state, &ctx.cmd),
        "ADDSLOTSRANGE" => return cmd_addslotsrange(ctx),
        "DELSLOTSRANGE" => return cmd_delslotsrange(state, &ctx.cmd),
        "FLUSHSLOTS" => return cmd_flushslots(ctx),
        "BUMPEPOCH" => return cmd_bumpepoch(state),
        "SET-CONFIG-EPOCH" => return cmd_set_config_epoch(state, &ctx.cmd),
        "SAVECONFIG" => return cmd_saveconfig(state),

        _ => {}
    }

    // Anything past this point requires cluster mode for now.
    // (ADDSLOTS / SETSLOT / MEET come in later steps; until they exist we
    // return the same error redis-cli expects, instead of "unknown".) A
    // subcommand there is no such thing as is unknown either way, as in
    // Redis.
    if !state.enabled {
        if crate::commands::arity::of(&format!("CLUSTER|{sub}")).is_none()
            && !matches!(sub, "MIGRATION" | "SYNCSLOTS")
        {
            return unknown_cluster_subcommand(ctx);
        }
        return resp_error("ERR This instance has cluster support disabled");
    }

    match sub {
        // As in Redis, these refuse on a node with cluster support disabled
        // (#563): there is no node id, and a slot means nothing — and the
        // slot and node tables most of all (#899).
        // A client is told the addresses for its own connection's family
        // (#847).
        "NODES" => cmd_nodes(state, ctx.peer_ipv6),
        "SLOTS" => cmd_slots(state, ctx.peer_ipv6),
        "SHARDS" => cmd_shards(state, ctx.peer_ipv6),
        "MYID" => cmd_myid(state),
        "COUNTKEYSINSLOT" => cmd_countkeysinslot(ctx),
        "GETKEYSINSLOT" => cmd_getkeysinslot(ctx),
        "MEET" => cmd_meet(ctx),
        "FORGET" => cmd_forget(ctx),
        "COUNT-FAILURE-REPORTS" => cmd_count_failure_reports(ctx),
        "LINKS" => cmd_links(ctx),
        "REPLICAS" | "SLAVES" => cmd_replicas(ctx),

        "REPLICATE" => cmd_replicate(ctx),
        "FAILOVER" => cmd_failover(ctx),
        "SETSLOT" => cmd_setslot(ctx),

        "RESET" => cmd_reset(ctx),
        "MYSHARDID" => cmd_myshardid(ctx),
        "SLOT-STATS" => cmd_slot_stats(ctx),
        "ORPHANSLOTS" => cmd_orphanslots(ctx),
        "DROPORPHANS" => cmd_droporphans(ctx),

        "MIGRATION" => cmd_migration(ctx),
        // Node-to-node half of CLUSTER MIGRATION; not for clients.
        "SYNCSLOTS" => cmd_syncslots(ctx),
        "HELP" if ctx.cmd.len() == 2 => cluster_help(),
        _ => unknown_cluster_subcommand(ctx),
    }
}

/// Redis's reply to a `CLUSTER` subcommand there is no such thing as.
fn unknown_cluster_subcommand(ctx: &Ctx) -> Vec<u8> {
    resp_error(&format!(
        "ERR unknown subcommand '{}'. Try CLUSTER HELP.",
        String::from_utf8_lossy(ctx.cmd[1])
    ))
}

/// `CLUSTER HELP`, Redis 8.10's lines (#562).
fn cluster_help() -> Vec<u8> {
    const LINES: &[&str] = &[
        "CLUSTER <subcommand> [<arg> [value] [opt] ...]. Subcommands are:",
        "COUNTKEYSINSLOT <slot>",
        "    Return the number of keys in <slot>.",
        "GETKEYSINSLOT <slot> <count>",
        "    Return key names stored by current node in a slot.",
        "INFO",
        "    Return information about the cluster.",
        "KEYSLOT <key>",
        "    Return the hash slot for <key>.",
        "MYID",
        "    Return the node id.",
        "MYSHARDID",
        "    Return the node's shard id.",
        "NODES",
        "    Return cluster configuration seen by node. Output format:",
        "    <id> <ip:port@bus-port[,hostname]> <flags> <master> <pings> <pongs> <epoch> <link> <slot> ...",
        "REPLICAS <node-id>",
        "    Return <node-id> replicas.",
        "SLOTS",
        "    Return information about slots range mappings. Each range is made of:",
        "    start, end, master and replicas IP addresses, ports and ids",
        "SLOT-STATS",
        "    Return an array of slot usage statistics for slots assigned to the current node.",
        "SHARDS",
        "    Return information about slot range mappings and the nodes associated with them.",
        "ADDSLOTS <slot> [<slot> ...]",
        "    Assign slots to current node.",
        "ADDSLOTSRANGE <start slot> <end slot> [<start slot> <end slot> ...]",
        "    Assign slots which are between <start-slot> and <end-slot> to current node.",
        "BUMPEPOCH",
        "    Advance the cluster config epoch.",
        "COUNT-FAILURE-REPORTS <node-id>",
        "    Return number of failure reports for <node-id>.",
        "DELSLOTS <slot> [<slot> ...]",
        "    Delete slots information from current node.",
        "DELSLOTSRANGE <start slot> <end slot> [<start slot> <end slot> ...]",
        "    Delete slots information which are between <start-slot> and <end-slot> from current node.",
        "FAILOVER [FORCE|TAKEOVER]",
        "    Promote current replica node to being a master.",
        "FORGET <node-id>",
        "    Remove a node from the cluster.",
        "FLUSHSLOTS",
        "    Delete current node own slots information.",
        "MEET <ip> <port> [<bus-port>]",
        "    Connect nodes into a working cluster.",
        "REPLICATE <node-id>",
        "    Configure current node as replica to <node-id>.",
        "RESET [HARD|SOFT]",
        "    Reset current node (default: soft).",
        "SET-CONFIG-EPOCH <epoch>",
        "    Set config epoch of current node.",
        "SETSLOT <slot> (IMPORTING <node-id>|MIGRATING <node-id>|STABLE|NODE <node-id>)",
        "    Set slot state.",
        "SAVECONFIG",
        "    Force saving cluster configuration on disk.",
        "LINKS",
        "    Return information about all network links between this node and its peers.",
        "    Output format is an array where each array element is a map containing attributes of a link",
        "ORPHANSLOTS",
        "    Return the slots this node holds keys of but does not serve, with their key",
        "    counts and owners: [start, end, keys, owner-id] (KiviDB).",
        "DROPORPHANS [SLOT <slot> [<slot> ...] | SLOTSRANGE <start slot> <end slot> [...]]",
        "    Delete, in the background, the keys this master holds of slots another master",
        "    owns and has the keys of: those ORPHANSLOTS lists, or the slots given (KiviDB).",
        "DROPORPHANS STATUS",
        "    How the last DROPORPHANS went: [state, slots, deleted, kept, reason] (KiviDB).",
        "MIGRATION IMPORT <start-slot end-slot [start-slot end-slot ...]> |",
        "          STATUS [ID <task-id> | ALL] | CANCEL [ID <task-id> | ALL]",
        "    Start, monitor and cancel slot migration.",
        "HELP",
        "    Print this help.",
    ];
    resp_array(LINES.iter().map(|line| resp_simple(line)).collect())
}

// ── CLUSTER MYID ─────────────────────────────────────────────────────────────

fn cmd_myid(state: &ClusterState) -> Vec<u8> {
    resp_bulk_str(node_id_str(&state.myself()))
}

// ── CLUSTER INFO ─────────────────────────────────────────────────────────────
//
// Returns a bulk string with key:value lines, separated by \r\n.
// Same format Redis uses, so redis-cli prints it cleanly.

fn cmd_info(state: &ClusterState) -> Vec<u8> {
    // Refresh first: this is what operators and orchestration poll, and it
    // should never trail a change they just made.
    state.refresh_state();
    let cluster_enabled = if state.enabled { 1 } else { 0 };
    let cluster_state = state.cluster_state_str();
    // Slot counts by the health of each slot's owner, and the cluster's size
    // as Redis defines it: masters that own at least one slot. These used to
    // report every assigned slot as ok and every master as part of the size.
    let (slots_assigned, slots_ok, slots_pfail, slots_fail) = state.slot_health();
    let size = state.voting_master_count();
    let current_epoch = state.current_epoch();
    let (not_held, not_held_ranges) = state.slots_not_held();
    let nodes = state.nodes.read();
    let known_nodes = nodes.len();

    let mut out = String::with_capacity(512);
    out.push_str(&format!("cluster_enabled:{cluster_enabled}\r\n"));
    out.push_str(&format!("cluster_state:{cluster_state}\r\n"));
    out.push_str(&format!("cluster_slots_assigned:{slots_assigned}\r\n"));
    out.push_str(&format!("cluster_slots_ok:{slots_ok}\r\n"));
    out.push_str(&format!("cluster_slots_pfail:{slots_pfail}\r\n"));
    out.push_str(&format!("cluster_slots_fail:{slots_fail}\r\n"));
    out.push_str(&format!("cluster_known_nodes:{known_nodes}\r\n"));
    out.push_str(&format!("cluster_size:{size}\r\n"));
    out.push_str(&format!("cluster_current_epoch:{current_epoch}\r\n"));
    out.push_str(&format!(
        "cluster_my_epoch:{}\r\n",
        nodes
            .get(&state.myself())
            .map(|n| n.config_epoch)
            .unwrap_or(0)
    ));
    out.push_str(&format!(
        "cluster_stats_messages_sent:{}\r\n",
        state
            .stats_messages_sent
            .load(std::sync::atomic::Ordering::Relaxed)
    ));
    out.push_str(&format!(
        "cluster_stats_messages_received:{}\r\n",
        state
            .stats_messages_received
            .load(std::sync::atomic::Ordering::Relaxed)
    ));
    out.push_str(&format!(
        "cluster_stats_bus_connects:{}\r\n",
        state
            .stats_bus_connects
            .load(std::sync::atomic::Ordering::Relaxed)
    ));
    out.push_str("total_cluster_links_buffer_limit_exceeded:0\r\n");
    // On a replica: the slots of its master it does not hold yet (see
    // `ClusterState::slots_not_held`).
    out.push_str(&format!("cluster_slots_not_held:{not_held}\r\n"));
    out.push_str(&format!(
        "cluster_slots_not_held_ranges:{not_held_ranges}\r\n"
    ));

    resp_bulk_str(&out)
}

// ── CLUSTER KEYSLOT ──────────────────────────────────────────────────────────

fn cmd_keyslot(cmd: &[&[u8]]) -> Vec<u8> {
    if cmd.len() != 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|keyslot' command");
    }
    let slot = key_hash_slot(cmd[2]);
    resp_integer(slot as i64)
}

// ── CLUSTER COUNTKEYSINSLOT ──────────────────────────────────────────────────
//
// Walk the keyspace of the currently selected DB and count keys hashing to
// the given slot. O(N) over the DB. Cluster mode normally restricts the
// keyspace to the slots we own, but in standalone mode this still works
// and returns a count for any slot — useful for testing.

fn cmd_countkeysinslot(ctx: &Ctx) -> Vec<u8> {
    if ctx.cmd.len() != 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|countkeysinslot' command");
    }
    let slot: u16 = match parse_slot_arg(ctx.cmd[2]) {
        Ok(s) => s,
        Err(e) => return e,
    };

    let db = &ctx.store[*ctx.selected_db];
    let mut count: i64 = 0;
    for shard in shards_of_slot(db, slot) {
        let map = crate::read_lock!(shard);
        for k in map.keys() {
            if key_hash_slot(k) == slot {
                count += 1;
            }
        }
    }
    resp_integer(count)
}

// ── CLUSTER ORPHANSLOTS / DROPORPHANS (KiviDB) ───────────────────────────────
//
// Keys a master holds of slots it does not serve, which nothing deletes on
// its own (#517; see `cluster::orphans`).
//
//   CLUSTER ORPHANSLOTS
//     [[start-slot, end-slot, key-count, owner-id | nil], ...]: runs of
//     consecutive slots with keys here and the same owner, counted afresh.
//   CLUSTER DROPORPHANS [SLOT slot [slot ...] | SLOTSRANGE start end [...]]
//     Begin deleting this master's keys of the slots given, or of every
//     slot ORPHANSLOTS lists: all of them, or none if one may not be. The
//     number of keys found to delete; they are deleted in the background.

fn cmd_orphanslots(ctx: &Ctx) -> Vec<u8> {
    if ctx.cmd.len() != 2 {
        return resp_error("ERR wrong number of arguments for 'cluster|orphanslots' command");
    }
    let found = crate::cluster::migration::off_the_runtime(|| {
        crate::cluster::orphans::orphan_counts(ctx.cluster, ctx.store, ctx.repl_state)
    });
    ctx.cluster.orphans.record(&found, None);
    let owners: Vec<Option<NodeId>> = {
        let table = ctx.cluster.slots.read();
        found
            .iter()
            .map(|&(slot, _)| table[slot as usize])
            .collect()
    };
    // Runs of consecutive slots of one owner.
    let mut runs: Vec<(u16, u16, u64, Option<NodeId>)> = Vec::new();
    for (&(slot, keys), owner) in found.iter().zip(owners) {
        match runs.last_mut() {
            Some((_, end, n, o)) if *end + 1 == slot && *o == owner => {
                *end = slot;
                *n += keys;
            }
            _ => runs.push((slot, slot, keys, owner)),
        }
    }
    resp_array(
        runs.into_iter()
            .map(|(start, end, keys, owner)| {
                resp_array(vec![
                    resp_integer(i64::from(start)),
                    resp_integer(i64::from(end)),
                    resp_integer(keys as i64),
                    owner.map_or_else(resp_null_bulk, |id| resp_bulk_str(node_id_str(&id))),
                ])
            })
            .collect(),
    )
}

fn cmd_droporphans(ctx: &Ctx) -> Vec<u8> {
    let args = &ctx.cmd[2..];
    let wanted = match args.first().map(|a| a.to_ascii_uppercase()) {
        None => None,
        Some(form) if form == b"STATUS" && args.len() == 1 => {
            return droporphans_status(ctx);
        }
        Some(form) if form == b"SLOT" && args.len() > 1 => {
            let mut slots = Vec::with_capacity(args.len() - 1);
            for arg in &args[1..] {
                match parse_slot_arg(arg) {
                    Ok(slot) => slots.push(slot),
                    Err(e) => return e,
                }
            }
            Some(slots)
        }
        Some(form) if form == b"SLOTSRANGE" && args.len() > 1 && args.len() % 2 == 1 => {
            let mut slots = Vec::new();
            for pair in args[1..].chunks(2) {
                let (start, end) = match (parse_slot_arg(pair[0]), parse_slot_arg(pair[1])) {
                    (Ok(start), Ok(end)) => (start, end),
                    (Err(e), _) | (_, Err(e)) => return e,
                };
                if start > end {
                    return resp_error(&format!(
                        "ERR start slot number {start} is greater than end slot number {end}"
                    ));
                }
                slots.extend(start..=end);
            }
            Some(slots)
        }
        Some(_) => {
            return resp_error(
                "ERR syntax error: CLUSTER DROPORPHANS [SLOT slot [slot ...] | SLOTSRANGE \
                 start-slot end-slot [start-slot end-slot ...] | STATUS]",
            );
        }
    };
    // Nothing here waits on another node: the owners are asked on the
    // deletion's own thread.
    let env = crate::cluster::migration::Env::from_ctx(ctx);
    match crate::cluster::orphans::drop_orphans(&env, wanted) {
        Ok(keys) => resp_integer(keys as i64),
        Err(e) => resp_error(&format!("ERR {e}")),
    }
}

/// `CLUSTER DROPORPHANS STATUS`: `[state, slots, deleted, kept, reason]` of
/// the last run, as name-value pairs; an empty array if none has run.
fn droporphans_status(ctx: &Ctx) -> Vec<u8> {
    let status = ctx.cluster.orphans.drop_status.lock().clone();
    let Some(status) = status else {
        return resp_array(Vec::new());
    };
    resp_array(vec![
        resp_bulk_str("state"),
        resp_bulk_str(status.state),
        resp_bulk_str("slots"),
        resp_integer(status.slots as i64),
        resp_bulk_str("deleted"),
        resp_integer(status.deleted as i64),
        resp_bulk_str("kept"),
        resp_integer(status.kept as i64),
        resp_bulk_str("reason"),
        resp_bulk_str(&status.reason),
    ])
}

// ── CLUSTER GETKEYSINSLOT ────────────────────────────────────────────────────

fn cmd_getkeysinslot(ctx: &Ctx) -> Vec<u8> {
    if ctx.cmd.len() != 4 {
        return resp_error("ERR wrong number of arguments for 'cluster|getkeysinslot' command");
    }
    let slot: u16 = match parse_slot_arg(ctx.cmd[2]) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let count: i64 = match crate::commands::login::strict_integer(ctx.cmd[3]) {
        Some(n) => n,
        None => return resp_error("ERR value is not an integer or out of range"),
    };
    if count < 0 {
        return resp_error("ERR Invalid slot or number of keys");
    }
    let count = count as usize;

    let db = &ctx.store[*ctx.selected_db];
    let mut out: Vec<Vec<u8>> = Vec::with_capacity(count.min(64));
    // A count of 0 is an empty array, as in Redis: the loop below pushes
    // a key before it compares (#563).
    if count == 0 {
        return resp_array(out);
    }
    'outer: for shard in shards_of_slot(db, slot) {
        let map = crate::read_lock!(shard);
        for k in map.keys() {
            if key_hash_slot(k) == slot {
                out.push(resp_bulk(k));
                if out.len() >= count {
                    break 'outer;
                }
            }
        }
    }
    resp_array(out)
}

// ── CLUSTER NODES ────────────────────────────────────────────────────────────
//
// Bulk string with one line per node. Format must match Redis byte-for-byte
// or clients (redis-cli, redis-py cluster client, jedis) will misparse it.
// Reuse the same line format as nodes.conf — that's by design in Redis too.

fn cmd_nodes(state: &ClusterState, ipv6_client: bool) -> Vec<u8> {
    use std::fmt::Write;

    let nodes = state.nodes.read();
    let slots = state.slots.read();
    let migrations = state.migrations.read();
    let myself = state.myself();

    let mut out = String::with_capacity(256 * nodes.len().max(1));

    let mut sorted: Vec<&crate::cluster::ClusterNode> = nodes.values().collect();
    sorted.sort_by_key(|n| n.id);

    for node in sorted {
        let _ = write!(
            out,
            "{} {}:{}@{}{}",
            node_id_str(&node.id),
            node.client_ip(ipv6_client),
            node.client_facing_port(),
            node.cluster_port,
            crate::cluster::persist::hostname_suffix(&node.hostname)
        );
        out.push(' ');
        out.push_str(&format_flags_for_nodes(node.flags));
        out.push(' ');
        match node.master_id {
            Some(m) => out.push_str(node_id_str(&m)),
            None => out.push('-'),
        }
        let _ = write!(
            out,
            " {} {} {} {}",
            node.ping_sent_ms,
            node.pong_received_ms,
            node.config_epoch,
            link_state(node)
        );

        if node.flags.contains(NodeFlags::MASTER) {
            for (a, b) in compute_slot_ranges(&slots, node.id) {
                if a == b {
                    let _ = write!(out, " {a}");
                } else {
                    let _ = write!(out, " {a}-{b}");
                }
            }
        }
        // As Redis, on this node's own line: the slots it is moving out
        // (`[slot->-dest]`) or in (`[slot-<-src]`). redis-cli --cluster check
        // and fix find open slots by them.
        if node.id == myself {
            let mut open: Vec<(u16, MigrationState)> =
                migrations.iter().map(|(slot, m)| (*slot, *m)).collect();
            open.sort_by_key(|(slot, _)| *slot);
            for (slot, migration) in open {
                let _ = match migration {
                    MigrationState::Migrating { dest_id } => {
                        write!(out, " [{slot}->-{}]", node_id_str(&dest_id))
                    }
                    MigrationState::Importing { src_id } => {
                        write!(out, " [{slot}-<-{}]", node_id_str(&src_id))
                    }
                };
            }
        }
        out.push('\n');
    }

    resp_bulk_str(&out)
}

// ── CLUSTER SLOTS ────────────────────────────────────────────────────────────
//
// Returns an array of [start, end, [master_ip, master_port, master_id], ...].
// One element per contiguous range of slots owned by a single master.

fn cmd_slots(state: &ClusterState, ipv6_client: bool) -> Vec<u8> {
    let nodes = state.nodes.read();
    let slots = state.slots.read();

    // Build one (start, end, owner_id) entry per contiguous range.
    let mut ranges: Vec<(usize, usize, NodeId)> = Vec::new();
    let mut start: Option<(usize, NodeId)> = None;
    for i in 0..CLUSTER_SLOTS {
        match (slots[i], start) {
            (Some(owner), None) => start = Some((i, owner)),
            (Some(owner), Some((s, prev_owner))) if owner != prev_owner => {
                ranges.push((s, i - 1, prev_owner));
                start = Some((i, owner));
            }
            (None, Some((s, prev_owner))) => {
                ranges.push((s, i - 1, prev_owner));
                start = None;
            }
            _ => {}
        }
    }
    if let Some((s, owner)) = start {
        ranges.push((s, CLUSTER_SLOTS - 1, owner));
    }

    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(ranges.len());
    for (a, b, owner_id) in ranges {
        let owner = match nodes.get(&owner_id) {
            Some(n) => n,
            None => continue,
        };
        let mut entry = vec![
            resp_integer(a as i64),
            resp_integer(b as i64),
            slots_node_entry(state, owner, ipv6_client),
        ];
        // Append replicas of this master.
        for replica in nodes
            .values()
            .filter(|n| n.flags.contains(NodeFlags::REPLICA) && n.master_id == Some(owner_id))
        {
            entry.push(slots_node_entry(state, replica, ipv6_client));
        }
        entries.push(resp_array(entry));
    }

    resp_array(entries)
}

/// One node in a CLUSTER SLOTS range, as Redis 7 gives it: the endpoint
/// `cluster-preferred-endpoint-type` asks for (null for `unknown-endpoint`),
/// port, id, and then what the endpoint does not already say — the address
/// in place of a hostname, the hostname in place of an address. That last
/// part is left out when there is nothing in it, which is the reply before
/// Redis 7 and what every client reads.
fn slots_node_entry(
    state: &ClusterState,
    node: &crate::cluster::ClusterNode,
    ipv6_client: bool,
) -> Vec<u8> {
    use crate::cluster::Endpoint;
    let preferred = state.preferred_endpoint();
    let mut fields = vec![
        match preferred {
            Endpoint::Unknown => resp_null_bulk(),
            _ => resp_bulk_str(&state.endpoint_of(node, ipv6_client)),
        },
        resp_integer(node.client_facing_port() as i64),
        resp_bulk_str(node_id_str(&node.id)),
    ];
    let mut metadata: Vec<Vec<u8>> = Vec::new();
    if preferred != Endpoint::Ip {
        metadata.push(resp_bulk_str("ip"));
        metadata.push(resp_bulk_str(node.client_ip(ipv6_client)));
    }
    if preferred != Endpoint::Hostname && !node.hostname.is_empty() {
        metadata.push(resp_bulk_str("hostname"));
        metadata.push(resp_bulk_str(&node.hostname));
    }
    if !metadata.is_empty() {
        fields.push(resp_array(metadata));
    }
    resp_array(fields)
}

// ── CLUSTER SHARDS ───────────────────────────────────────────────────────────
//
// Redis 7+. Groups nodes by shard and returns the slot ranges each covers.
// Each shard is a map: { slots: [...], nodes: [...] }. See `shard_entries`
// for which nodes share an entry.

fn cmd_shards(state: &ClusterState, ipv6_client: bool) -> Vec<u8> {
    let nodes = state.nodes.read();
    let slots = state.slots.read();

    let mut shards: Vec<Vec<u8>> = Vec::new();
    for entry in shard_entries(&nodes, &slots[..]) {
        let mut slot_pairs: Vec<Vec<u8>> = Vec::new();
        for (a, b) in compute_slot_ranges(&slots, entry[0]) {
            slot_pairs.push(resp_integer(a as i64));
            slot_pairs.push(resp_integer(b as i64));
        }
        let node_descs: Vec<Vec<u8>> = entry
            .iter()
            .filter_map(|id| nodes.get(id))
            .map(|n| node_description(state, n, ipv6_client))
            .collect();
        shards.push(resp_array(vec![
            resp_bulk_str("slots"),
            resp_array(slot_pairs),
            resp_bulk_str("nodes"),
            resp_array(node_descs),
        ]));
    }

    resp_array(shards)
}

/// The entries of `CLUSTER SHARDS`: in each, its master, then any failed
/// master folded into it, then their replicas. Its slots are the first
/// master's.
///
/// A client takes one master for an entry and sends it the entry's slots,
/// so every master that owns slots has an entry of its own, whatever its
/// shard id: two can share one, an old master back for a moment before it
/// says it is a replica, or a replica reset into an empty master that keeps
/// its id and is given slots. A master that owns none joins the entry of a
/// slot owner of its shard only when it has failed (`FAIL`): the master a
/// replica took over from, which Redis shows in that shard (#563). One
/// only suspected (`PFAIL`) still reads `online` in its description, and a
/// client that takes an entry's last online master would send it the
/// owner's slots.
/// Any other master has an entry of its own.
fn shard_entries(
    nodes: &ahash::AHashMap<crate::cluster::NodeId, crate::cluster::ClusterNode>,
    slots: &[Option<crate::cluster::NodeId>],
) -> Vec<Vec<crate::cluster::NodeId>> {
    let owners: ahash::AHashSet<crate::cluster::NodeId> = slots.iter().flatten().copied().collect();
    let masters: Vec<&crate::cluster::ClusterNode> = nodes
        .values()
        .filter(|n| n.flags.contains(NodeFlags::MASTER))
        .collect();
    let mut entries: Vec<Vec<&crate::cluster::ClusterNode>> = masters
        .iter()
        .filter(|m| owners.contains(&m.id))
        .map(|m| vec![*m])
        .collect();
    for master in masters.iter().filter(|m| !owners.contains(&m.id)) {
        let failed = master.flags.contains(NodeFlags::FAIL);
        match entries
            .iter_mut()
            .find(|e| failed && owners.contains(&e[0].id) && e[0].shard_id == master.shard_id)
        {
            Some(entry) => entry.push(master),
            None => entries.push(vec![master]),
        }
    }
    entries
        .into_iter()
        .map(|entry| {
            let mut ids: Vec<crate::cluster::NodeId> = entry.iter().map(|m| m.id).collect();
            for master in &entry {
                ids.extend(
                    nodes
                        .values()
                        .filter(|n| {
                            n.flags.contains(NodeFlags::REPLICA) && n.master_id == Some(master.id)
                        })
                        .map(|n| n.id),
                );
            }
            ids
        })
        .collect()
}

/// The link-state column of `CLUSTER NODES`: whether we can currently reach
/// the node. Our own row is always `connected`.
fn link_state(node: &crate::cluster::ClusterNode) -> &'static str {
    if !node.flags.contains(NodeFlags::MYSELF)
        && node
            .flags
            .intersects(NodeFlags::PFAIL | NodeFlags::FAIL | NodeFlags::HANDSHAKE)
    {
        "disconnected"
    } else {
        "connected"
    }
}

fn node_description(
    state: &ClusterState,
    node: &crate::cluster::ClusterNode,
    ipv6_client: bool,
) -> Vec<u8> {
    let role = if node.flags.contains(NodeFlags::MASTER) {
        "master"
    } else if node.flags.contains(NodeFlags::REPLICA) {
        "replica"
    } else {
        "unknown"
    };
    // `loading` means a node that is still syncing its dataset, which is not
    // something a suspected-unreachable node is known to be doing.
    let health = if node.flags.contains(NodeFlags::FAIL) {
        "fail"
    } else {
        "online"
    };
    let mut fields = vec![
        resp_bulk_str("id"),
        resp_bulk_str(node_id_str(&node.id)),
        resp_bulk_str("port"),
        resp_integer(node.client_facing_port() as i64),
        resp_bulk_str("ip"),
        resp_bulk_str(node.client_ip(ipv6_client)),
        resp_bulk_str("endpoint"),
        resp_bulk_str(&state.endpoint_of(node, ipv6_client)),
    ];
    if !node.hostname.is_empty() {
        fields.push(resp_bulk_str("hostname"));
        fields.push(resp_bulk_str(&node.hostname));
    }
    fields.extend([
        resp_bulk_str("role"),
        resp_bulk_str(role),
        resp_bulk_str("replication-offset"),
        resp_integer(0),
        resp_bulk_str("health"),
        resp_bulk_str(health),
    ]);
    resp_array(fields)
}

// ── Shared helpers ───────────────────────────────────────────────────────────

fn parse_slot_arg(arg: &[u8]) -> Result<u16, Vec<u8>> {
    let n: i64 = crate::commands::login::strict_integer(arg)
        .ok_or_else(|| resp_error("ERR value is not an integer or out of range"))?;
    if !(0..CLUSTER_SLOTS as i64).contains(&n) {
        return Err(resp_error(&format!(
            "ERR Invalid slot {n}, must be between 0 and {}",
            CLUSTER_SLOTS - 1
        )));
    }
    Ok(n as u16)
}

/// A slot as Redis's `getSlotOrReply` reads it, for the commands that name
/// slots to take or give up: an integer from 0 to 16383, or `Invalid or out
/// of range slot`.
fn parse_slot_of_command(arg: &[u8]) -> Result<u16, Vec<u8>> {
    crate::commands::login::strict_integer(arg)
        .filter(|n| (0..CLUSTER_SLOTS as i64).contains(n))
        .map(|n| n as u16)
        .ok_or_else(|| resp_error("ERR Invalid or out of range slot"))
}

fn format_flags_for_nodes(f: NodeFlags) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if f.contains(NodeFlags::MYSELF) {
        parts.push("myself");
    }
    if f.contains(NodeFlags::MASTER) {
        parts.push("master");
    }
    if f.contains(NodeFlags::REPLICA) {
        parts.push("slave");
    }
    if f.contains(NodeFlags::PFAIL) {
        parts.push("fail?");
    }
    if f.contains(NodeFlags::FAIL) {
        parts.push("fail");
    }
    if f.contains(NodeFlags::HANDSHAKE) {
        parts.push("handshake");
    }
    if f.contains(NodeFlags::NOADDR) {
        parts.push("noaddr");
    }
    if parts.is_empty() {
        return "noflags".into();
    }
    parts.join(",")
}

fn compute_slot_ranges(
    slots: &[Option<NodeId>; CLUSTER_SLOTS],
    owner: NodeId,
) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for (i, slot) in slots.iter().enumerate().take(CLUSTER_SLOTS) {
        let owned = matches!(*slot, Some(o) if o == owner);
        match (start, owned) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                ranges.push((s, i - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        ranges.push((s, CLUSTER_SLOTS - 1));
    }
    ranges
}

// ── Mutating subcommands (Step 3) ─────────────────────────────────────────────
//
// All of these:
//   1. Require cluster mode (state.enabled). The release_/claim_ helpers
//      check this themselves; we still need an explicit check for the
//      argument-only commands (FLUSHSLOTS, BUMPEPOCH, SAVECONFIG).
//   2. Persist to nodes.conf on success. A failed mutation does not
//      trigger a save.
//   3. Return Redis-compatible error strings. The format matters because
//      cluster orchestrators (redis-cli --cluster, redis-trib) parse them.

fn require_cluster_mode(state: &ClusterState) -> Option<Vec<u8>> {
    if !state.enabled {
        Some(resp_error("ERR This instance has cluster support disabled"))
    } else {
        None
    }
}

/// CLUSTER ADDSLOTS slot [slot ...]
fn cmd_addslots(ctx: &mut Ctx) -> Vec<u8> {
    let (state, cmd): (&ClusterState, &[&[u8]]) = (ctx.cluster, &ctx.cmd);
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    if cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|addslots' command");
    }

    // Parse all slots first, before mutating anything. Same pattern as the
    // range mutators: validate-then-apply so we don't leave half-claimed
    // state on a parse error.
    let mut slots: Vec<u16> = Vec::with_capacity(cmd.len() - 2);
    for arg in &cmd[2..] {
        match parse_slot_of_command(arg) {
            Ok(s) => slots.push(s),
            Err(e) => return e,
        }
    }
    // Every slot is checked (free, and named once) before any is claimed,
    // as in Redis: one busy slot claims none of them. The earlier ones used
    // to stay claimed, unsaved and with `cluster_state` stale (#553).
    if let Err(e) = state.check_slots_claimable(&slots) {
        return resp_error(&format!("ERR {e}"));
    }
    if let Some(refused) = before_slots_come(ctx, &slots, "ADDSLOTS") {
        return refused;
    }
    let state: &ClusterState = ctx.cluster;
    if let Err(e) = state.claim_slots(&slots) {
        return resp_error(&format!("ERR {e}"));
    }
    if let Err(e) = state.save_to_disk() {
        return resp_error(&format!(
            "ERR ADDSLOTS persisted in memory but disk save failed: {e}"
        ));
    }
    resp_simple("OK")
}

/// CLUSTER DELSLOTS slot [slot ...]
fn cmd_delslots(state: &ClusterState, cmd: &[&[u8]]) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    if cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|delslots' command");
    }
    let mut slots: Vec<u16> = Vec::with_capacity(cmd.len() - 2);
    for arg in &cmd[2..] {
        match parse_slot_of_command(arg) {
            Ok(s) => slots.push(s),
            Err(e) => return e,
        }
    }
    {
        let mut seen = std::collections::HashSet::with_capacity(slots.len());
        for &s in &slots {
            if !seen.insert(s) {
                return resp_error(&format!("ERR Slot {s} specified multiple times"));
            }
        }
    }
    // All or nothing, as in Redis.
    if let Err(e) = state.release_slots(&slots) {
        return resp_error(&format!("ERR {e}"));
    }
    if let Err(e) = state.save_to_disk() {
        return resp_error(&format!(
            "ERR DELSLOTS persisted in memory but disk save failed: {e}"
        ));
    }
    resp_simple("OK")
}

/// CLUSTER ADDSLOTSRANGE start-slot end-slot [start-slot end-slot ...]
fn cmd_addslotsrange(ctx: &mut Ctx) -> Vec<u8> {
    let (state, cmd): (&ClusterState, &[&[u8]]) = (ctx.cluster, &ctx.cmd);
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    // Need at least: CLUSTER ADDSLOTSRANGE start end -> 4 args
    if cmd.len() < 4 || !(cmd.len() - 2).is_multiple_of(2) {
        return resp_error("ERR wrong number of arguments for 'cluster|addslotsrange' command");
    }
    // Parse all (start, end) pairs first.
    let mut ranges: Vec<(u16, u16)> = Vec::new();
    let mut i = 2;
    while i + 1 < cmd.len() {
        let start = match parse_slot_of_command(cmd[i]) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let end = match parse_slot_of_command(cmd[i + 1]) {
            Ok(s) => s,
            Err(e) => return e,
        };
        if start > end {
            return resp_error(&format!(
                "ERR start slot number {start} is greater than end slot number {end}"
            ));
        }
        ranges.push((start, end));
        i += 2;
    }

    let slots: Vec<u16> = ranges
        .iter()
        .flat_map(|&(start, end)| start..=end)
        .collect();
    // All the ranges or none, as in Redis. A busy slot in a later range
    // used to leave the earlier ranges claimed, unsaved (#553).
    if let Err(e) = state.check_slots_claimable(&slots) {
        return resp_error(&format!("ERR {e}"));
    }
    if let Some(refused) = before_slots_come(ctx, &slots, "ADDSLOTSRANGE") {
        return refused;
    }
    let state: &ClusterState = ctx.cluster;
    if let Err(e) = state.claim_slots(&slots) {
        return resp_error(&format!("ERR {e}"));
    }
    if let Err(e) = state.save_to_disk() {
        return resp_error(&format!(
            "ERR ADDSLOTSRANGE persisted in memory but disk save failed: {e}"
        ));
    }
    resp_simple("OK")
}

/// CLUSTER DELSLOTSRANGE start-slot end-slot [start-slot end-slot ...]
fn cmd_delslotsrange(state: &ClusterState, cmd: &[&[u8]]) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    if cmd.len() < 4 || !(cmd.len() - 2).is_multiple_of(2) {
        return resp_error("ERR wrong number of arguments for 'cluster|delslotsrange' command");
    }
    let mut ranges: Vec<(u16, u16)> = Vec::new();
    let mut i = 2;
    while i + 1 < cmd.len() {
        let start = match parse_slot_of_command(cmd[i]) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let end = match parse_slot_of_command(cmd[i + 1]) {
            Ok(s) => s,
            Err(e) => return e,
        };
        if start > end {
            return resp_error(&format!("ERR Invalid range {start}-{end}"));
        }
        ranges.push((start, end));
        i += 2;
    }
    // Every range is checked before any slot is released, as in Redis.
    let mut slots: Vec<u16> = Vec::new();
    let mut seen = vec![false; crate::cluster::CLUSTER_SLOTS];
    for (start, end) in ranges {
        for s in start..=end {
            if std::mem::replace(&mut seen[s as usize], true) {
                return resp_error(&format!("ERR Slot {s} specified multiple times"));
            }
            slots.push(s);
        }
    }
    if let Err(e) = state.release_slots(&slots) {
        return resp_error(&format!("ERR {e}"));
    }
    if let Err(e) = state.save_to_disk() {
        return resp_error(&format!(
            "ERR DELSLOTSRANGE persisted in memory but disk save failed: {e}"
        ));
    }
    resp_simple("OK")
}

/// CLUSTER FLUSHSLOTS — give up every slot this node owns, as Redis's
/// `clusterDelNodeSlots(myself)`. Refused while the node holds keys, as in
/// Redis. It used to unassign every slot in this node's view, the other
/// masters' too, keys or not, and the node went to `cluster_state:fail`
/// (#552).
fn cmd_flushslots(ctx: &Ctx) -> Vec<u8> {
    let state: &ClusterState = ctx.cluster;
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    {
        // No write lands between the check and the flush: the writes in
        // the gate are waited for, and the next ones held back, until the
        // slots are gone. Those find them gone, and are refused. (Not
        // inside a transaction or a script: nothing runs beside them.)
        let _cut = (!crate::command_gate::alone_on_this_thread()).then(crate::write_gate::cut);
        let has_keys = ctx
            .store
            .iter()
            .any(|db| db.iter().any(|shard| !crate::read_lock!(shard).is_empty()));
        if has_keys {
            return resp_error("ERR DB must be empty to perform CLUSTER FLUSHSLOTS.");
        }
        state.flush_slots();
    }
    if let Err(e) = state.save_to_disk() {
        return resp_error(&format!(
            "ERR FLUSHSLOTS persisted in memory but disk save failed: {e}"
        ));
    }
    resp_simple("OK")
}

/// CLUSTER BUMPEPOCH — give this node a config epoch of its own, above
/// every other one, unless it has one already: `BUMPED <n>` or `STILL <n>`,
/// with this node's config epoch, as Redis's
/// `clusterBumpConfigEpochWithoutConsensus`. It used to raise only the
/// current epoch, and always said `BUMPED` (#563).
fn cmd_bumpepoch(state: &ClusterState) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    // Not while slots handed over from here may not be known as moved
    // everywhere (`ClusterState::epoch_may_change`), checked with the bump
    // under one hold.
    let (bumped, epoch) =
        match state.change_epoch_if_it_may(|| state.bump_config_epoch_without_consensus()) {
            Ok(bumped) => bumped,
            Err(why) => return resp_error(&format!("ERR BUMPEPOCH refused for now: {why}")),
        };
    if !bumped {
        return resp_simple(&format!("STILL {epoch}"));
    }
    // Save to disk so the bump survives restart.
    if let Err(e) = state.save_to_disk() {
        return resp_error(&format!(
            "ERR BUMPEPOCH persisted in memory but disk save failed: {e}"
        ));
    }
    resp_simple(&format!("BUMPED {epoch}"))
}

/// CLUSTER SET-CONFIG-EPOCH <epoch>
/// Only on a fresh node: one that knows no other node and has no config
/// epoch yet, as in Redis.
fn cmd_set_config_epoch(state: &ClusterState, cmd: &[&[u8]]) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    if cmd.len() != 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|set-config-epoch' command");
    }
    let new_epoch: i64 = match crate::commands::login::strict_integer(cmd[2]) {
        Some(n) => n,
        None => return resp_error("ERR value is not an integer or out of range"),
    };
    if new_epoch < 0 {
        return resp_error(&format!("ERR Invalid config epoch specified: {new_epoch}"));
    }
    if let Err(e) = state.set_my_config_epoch(new_epoch as u64) {
        return resp_error(&format!("ERR {e}"));
    }
    if let Err(e) = state.save_to_disk() {
        return resp_error(&format!(
            "ERR SET-CONFIG-EPOCH persisted in memory but disk save failed: {e}"
        ));
    }
    resp_simple("OK")
}

/// CLUSTER SAVECONFIG — force a write of nodes.conf.
fn cmd_saveconfig(state: &ClusterState) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(state) {
        return err;
    }
    match state.save_to_disk() {
        Ok(()) => resp_simple("OK"),
        Err(e) => resp_error(&format!("ERR {e}")),
    }
}

// ── CLUSTER MEET ip port [cluster-bus-port] ───────────────────────────────────

fn cmd_meet(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    if cmd.len() < 4 || cmd.len() > 5 {
        return resp_error("ERR wrong number of arguments for 'cluster|meet' command");
    }
    let ip = match std::str::from_utf8(cmd[2]) {
        Ok(s) => s.to_string(),
        Err(_) => return resp_error("ERR invalid IP"),
    };
    let client_port: u16 = match crate::commands::login::strict_integer(cmd[3]) {
        Some(p) => match u16::try_from(p) {
            Ok(p) => p,
            Err(_) => return resp_error("ERR invalid port"),
        },
        None => {
            return resp_error(&format!(
                "ERR Invalid base port specified: {}",
                String::from_utf8_lossy(cmd[3])
            ));
        }
    };
    let bus_port: u16 = if cmd.len() == 5 {
        match std::str::from_utf8(cmd[4])
            .ok()
            .and_then(|s| s.parse().ok())
        {
            Some(p) => p,
            None => return resp_error("ERR invalid cluster bus port"),
        }
    } else {
        client_port + crate::cluster::bus::BUS_PORT_OFFSET
    };

    let Some(bus) = ctx.cluster.bus_runtime.get() else {
        return resp_error("ERR the cluster bus is not running");
    };

    // Insert a HANDSHAKE placeholder so CLUSTER NODES immediately reflects
    // the in-flight handshake even before the PONG comes back.
    let placed = crate::cluster::bus::dialer::insert_handshake_placeholder(
        ctx.cluster,
        &ip,
        client_port,
        bus_port,
    );

    // Fire off the actual handshake. We don't await it from the command
    // handler — the command returns OK as soon as the request is queued,
    // matching Redis's behavior.
    let state = std::sync::Arc::clone(ctx.cluster);
    bus.spawn(async move {
        if let Err(e) =
            crate::cluster::bus::dialer::send_meet(Arc::clone(&state), ip.clone(), bus_port).await
        {
            log_warn!("Cluster: MEET {ip}:{client_port} failed: {e}");
            // Nobody answered; do not leave a handshake row behind.
            if placed {
                crate::cluster::bus::dialer::remove_handshake_placeholder(&state, &ip, client_port);
            }
        }
    });

    resp_simple("OK")
}

// ── CLUSTER FORGET node-id ────────────────────────────────────────────────────

fn cmd_forget(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    if cmd.len() != 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|forget' command");
    }
    let id = match crate::cluster::node::parse_node_id(cmd[2]) {
        Some(id) => id,
        None => return resp_error("ERR Invalid node id"),
    };
    if id == ctx.cluster.myself() {
        return resp_error("ERR I tried hard but I can't forget myself...");
    }
    if ctx.cluster.my_master_id() == Some(id) {
        return resp_error("ERR Can't forget my master!");
    }

    // Removes the node, releases its slots, and bans it from being re-added
    // by gossip for a minute — long enough to send FORGET to every node.
    if !ctx.cluster.forget_node(id) {
        return resp_error("ERR Unknown node");
    }
    if let Err(e) = ctx.cluster.save_to_disk() {
        return resp_error(&format!(
            "ERR FORGET applied in memory but disk save failed: {e}"
        ));
    }
    resp_simple("OK")
}

// ── CLUSTER COUNT-FAILURE-REPORTS node-id ─────────────────────────────────────

fn cmd_count_failure_reports(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    if cmd.len() != 3 {
        return resp_error(
            "ERR wrong number of arguments for 'cluster|count-failure-reports' command",
        );
    }
    // A node this one does not know is an error, as in Redis; it used to
    // count 0 failure reports for it (#563).
    let id = crate::cluster::node::parse_node_id(cmd[2])
        .filter(|id| ctx.cluster.nodes.read().contains_key(id));
    let Some(id) = id else {
        return resp_error(&format!(
            "ERR Unknown node {}",
            String::from_utf8_lossy(cmd[2])
        ));
    };
    let count = ctx.cluster.failure_report_count(id);
    resp_integer(count as i64)
}

// ── CLUSTER LINKS ─────────────────────────────────────────────────────────────
//
// Returns one entry per peer connection. We don't yet track real bus link
// state (each PING is a fresh TCP connect — we'd need a connection cache to
// expose link uptime properly), so we report what we know: peer id, address,
// last ping/pong timestamps. This is enough for cluster monitoring tools.

fn cmd_links(ctx: &mut Ctx) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    let nodes = ctx.cluster.nodes.read();
    let mut out: Vec<Vec<u8>> = Vec::new();

    for n in nodes.values() {
        if n.id == ctx.cluster.myself() || n.flags.contains(crate::cluster::NodeFlags::HANDSHAKE) {
            continue;
        }
        // We expose two "links" per peer (Redis convention: one for-receiving,
        // one for-sending) but ours are the same — each PING uses a fresh
        // connection. Report a single direction.
        let entry = resp_array(vec![
            resp_bulk_str("direction"),
            resp_bulk_str("to"),
            resp_bulk_str("node"),
            resp_bulk_str(crate::cluster::node_id_str(&n.id)),
            resp_bulk_str("create-time"),
            resp_integer(n.ping_sent_ms as i64),
            resp_bulk_str("events"),
            resp_bulk_str("rw"),
            resp_bulk_str("send-buffer-allocated"),
            resp_integer(0),
            resp_bulk_str("send-buffer-used"),
            resp_integer(0),
        ]);
        out.push(entry);
    }
    resp_array(out)
}

// ── CLUSTER REPLICAS / SLAVES node-id ─────────────────────────────────────────

fn cmd_replicas(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    if cmd.len() != 3 {
        return resp_error("ERR wrong number of arguments");
    }
    let master_id = match crate::cluster::node::parse_node_id(cmd[2]) {
        Some(id) => id,
        None => return resp_error("ERR Invalid node id"),
    };

    let nodes = ctx.cluster.nodes.read();
    if !nodes.contains_key(&master_id) {
        return resp_error("ERR Unknown node");
    }

    // An array, as Redis replies: one bulk string per replica, in the format
    // of a `CLUSTER NODES` line. It was one string of the lines (#138).
    let mut out = Vec::new();
    for n in nodes.values() {
        if n.flags.contains(crate::cluster::NodeFlags::REPLICA) && n.master_id == Some(master_id) {
            out.push(resp_bulk_str(&format!(
                "{} {}:{}@{}{} {} {} {} {} {} connected",
                crate::cluster::node_id_str(&n.id),
                n.client_ip(ctx.peer_ipv6),
                n.client_facing_port(),
                n.cluster_port,
                crate::cluster::persist::hostname_suffix(&n.hostname),
                format_flags_for_nodes(n.flags),
                crate::cluster::node_id_str(&master_id),
                n.ping_sent_ms,
                n.pong_received_ms,
                n.config_epoch,
            )));
        }
    }
    resp_array(out)
}

// ── CLUSTER REPLICATE node-id ────────────────────────────────────────────────
//
// Configure this node as a replica of the given master. Internally this is
// equivalent to REPLICAOF <master_ip> <master_port>, plus updating our own
// cluster node entry to set the REPLICA flag and master_id field.
//
// We reuse the existing replication client machinery — kicking it off via
// the same code path REPLICAOF uses ensures the handshake/RDB-sync/stream
// flow is identical between standalone and cluster replication.

fn cmd_replicate(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    if cmd.len() != 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|replicate' command");
    }
    let master_id = match crate::cluster::node::parse_node_id(cmd[2]) {
        Some(id) => id,
        None => return resp_error("ERR Invalid node id"),
    };

    // `dataset_commit` is taken first and held until the replication epoch
    // is claimed below: the bus, which starts a session when the cluster
    // view names a master this node does not follow yet, looks again under
    // it (`reconcile_replication`), so that the two do not each start one.
    // Inside `EXEC`, only if it is free within a moment: a full sync putting
    // a dataset in place holds it while it cuts through the write gate this
    // thread holds. Busy, nothing is changed.
    let repl = Arc::clone(ctx.repl_state);
    let commit = match repl.dataset_commit_for_command() {
        Ok(commit) => commit,
        Err(why) => return resp_error(&format!("ERR {why}")),
    };

    // Update cluster topology — returns the master's address so we can
    // hand it to the replication client.
    let (master_ip, master_port) = match ctx.cluster.set_replica_of(master_id) {
        Ok(v) => v,
        Err(e) => return resp_error(&format!("ERR {e}")),
    };

    // Persist nodes.conf with the new replica state.
    if let Err(e) = ctx.cluster.save_to_disk() {
        return resp_error(&format!(
            "ERR REPLICATE applied in memory but disk save failed: {e}"
        ));
    }

    // Start (or restart) the replication client — same path REPLICAOF uses.
    // It flips the ReplState role synchronously, so INFO replication agrees
    // with the cluster view before this command returns.
    let starter = crate::replication::replica_client::ReplicaStarter::from_ctx(ctx);
    starter.start_holding(commit, master_ip, master_port);

    resp_simple("OK")
}

// ── CLUSTER FAILOVER [FORCE | TAKEOVER] ──────────────────────────────────────
//
// Manually trigger a failover from a replica. Three modes:
//   default   — ask the master to pause writes, catch up to it, then win
//               an election; nothing acknowledged is lost
//   FORCE     — skip the handshake (the master may be unreachable) but still
//               win an election
//   TAKEOVER  — skip the election too (dangerous; bypasses quorum)
//
// This must run on a REPLICA; master receiving it returns an error.

fn cmd_failover(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    let mode = if cmd.len() == 2 {
        "default"
    } else if cmd.len() == 3 {
        match std::str::from_utf8(cmd[2]) {
            Ok(s) => match s.to_ascii_uppercase().as_str() {
                "FORCE" => "force",
                "TAKEOVER" => "takeover",
                _ => return resp_error("ERR syntax: CLUSTER FAILOVER [FORCE | TAKEOVER]"),
            },
            Err(_) => return resp_error("ERR invalid argument"),
        }
    } else {
        return resp_error("ERR wrong number of arguments for 'cluster|failover' command");
    };

    // Must be a replica with a known master.
    let master_id = match ctx.cluster.my_master_id() {
        Some(id) => id,
        None => return resp_error("ERR You should send CLUSTER FAILOVER to a replica"),
    };
    if !ctx.cluster.nodes.read().contains_key(&master_id) {
        return resp_error("ERR Master is unknown. Please use CLUSTER FAILOVER FORCE.");
    }
    let Some(bus) = ctx.cluster.bus_runtime.get() else {
        return resp_error("ERR the cluster bus is not running");
    };

    match mode {
        "takeover" => {
            // Inside `EXEC`, the locks a promotion takes are taken first,
            // and only if they are free within a moment: a full sync putting
            // a dataset in place and a save hold them while they cut through
            // the write gate this thread holds. Busy, nothing is changed.
            // Held until the replication layer is a master too.
            let repl = Arc::clone(ctx.repl_state);
            let held = if crate::write_gate::held_by_this_thread() {
                match repl.promotion_locks_in_write() {
                    Some(locks) => Some(locks),
                    None => {
                        return resp_error(&format!(
                            "ERR not taking over: {}",
                            crate::replication::SYNC_OR_SAVE_IN_PROGRESS
                        ));
                    }
                }
            } else {
                None
            };
            // Bypass quorum entirely: bump epoch, claim slots, broadcast.
            let epoch = ctx.cluster.bump_epoch();
            let repl_state = Some(repl.as_ref());
            // With the guard off the operator has accepted that a dataset
            // only partly loaded is what this node serves.
            let accept_partial = repl.full_sync_guard() == crate::replication::FullSyncGuard::Off;
            let promoted = match &held {
                Some(locks) => ctx.cluster.promote_self_holding(
                    master_id,
                    epoch,
                    repl_state,
                    Some(locks.commit()),
                    accept_partial,
                ),
                None => ctx
                    .cluster
                    .promote_self(master_id, epoch, repl_state, accept_partial),
            };
            let claimed = match promoted {
                Ok(claimed) => claimed,
                Err(why) => return resp_error(&format!("ERR not taking over: {why}")),
            };
            match held {
                Some(locks) => repl.become_master_holding(locks),
                None => repl.become_master(),
            }
            ctx.cluster.drop_slots_lost_while_promoting(&claimed);
            log_info!("Cluster: Manual TAKEOVER promoted us to master at epoch {epoch}");
            // On disk before it is announced and answered, unless the save
            // takes longer than `PROMOTION_SAVE_WAIT` or fails: see
            // `ClusterState::save_promotion`.
            let _ = ctx.cluster.save_promotion();
            // Announce it now, not on the next heartbeat.
            let state = Arc::clone(ctx.cluster);
            bus.spawn(async move {
                crate::cluster::bus::heartbeat::send_one_round(&state).await;
            });
            resp_simple("OK")
        }
        "force" => {
            // No handshake with the master — it may be unreachable — but still
            // a real election: the other masters have to agree.
            let state = Arc::clone(ctx.cluster);
            bus.spawn(async move {
                crate::cluster::bus::heartbeat::start_forced_election(&state, master_id, None)
                    .await;
            });
            resp_simple("OK")
        }
        _ => {
            // The safe form. The master is asked to stop taking writes and
            // tell us where its stream ends; we take over only once we have
            // read up to that point, so nothing acknowledged is lost. That
            // needs the master to be there to ask.
            if !ctx
                .repl_state
                .slave_link_up
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return resp_error(
                    "ERR Master is down or failed, please use CLUSTER FAILOVER FORCE",
                );
            }
            let state = Arc::clone(ctx.cluster);
            bus.spawn(async move {
                if let Err(e) =
                    crate::cluster::bus::heartbeat::run_manual_failover(state, master_id).await
                {
                    log_warn!("Cluster: Manual failover aborted: {e}");
                }
            });
            resp_simple("OK")
        }
    }
}

// ── ASKING ───────────────────────────────────────────────────────────────────
//
// Set a per-connection single-shot flag: the next command bypasses normal
// slot-ownership and migration-state checks. Cleared automatically after
// the next command runs, whether it succeeded or not.

fn cmd_asking(ctx: &mut Ctx) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    ctx.client_registry.update(ctx.client_id, |info| {
        info.asking = true;
    });
    resp_simple("OK")
}

// ── READONLY / READWRITE ─────────────────────────────────────────────────────
//
// READONLY enables reads against a replica's slots (slots owned by our master).
// READWRITE flips it back. The flag persists until explicitly toggled.
//
// We don't *currently* serve replica reads — Step 7c-followup if you want
// that. The flag is plumbed; the routing layer can grow conditional logic
// later: "if asking_flag OR (readonly_flag AND slot owned by my master),
// accept the read."

//
// All three refuse on a node with cluster support disabled, as in Redis
// (#563).

fn cmd_readonly(ctx: &mut Ctx) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    ctx.client_registry.update(ctx.client_id, |info| {
        info.readonly = true;
    });
    resp_simple("OK")
}

fn cmd_readwrite(ctx: &mut Ctx) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    ctx.client_registry.update(ctx.client_id, |info| {
        info.readonly = false;
    });
    resp_simple("OK")
}

// ── CLUSTER SETSLOT slot <IMPORTING node-id | MIGRATING node-id | NODE node-id | STABLE> ──

/// A slot here has changed state (`SETSLOT`): a write routed before, and not
/// yet in the write gate, is routed again there (#331).
fn slot_changed_state() {
    crate::pause::routes_moved();
}

/// Before `slots` come to this node by `what`: the keys it still had of
/// them, if a deletion of them is under way, are deleted first
/// (`migration::delete_before_coming`, #353). These commands do not hold
/// the command gate for it (`command_gate::skips`). The refusal, inside a
/// transaction, if any.
fn before_slots_come(ctx: &Ctx, slots: &[u16], what: &str) -> Option<Vec<u8>> {
    let env = crate::cluster::migration::Env::from_ctx(ctx);
    crate::cluster::migration::delete_before_coming(&env, slots, what, None)
        .err()
        .map(|e| resp_error(&e))
}

/// After `SETSLOT IMPORTING`, `MIGRATING` or `STABLE`: what the cluster
/// serves from is brought up to date, and nodes.conf is saved in the
/// background, not waited for. These change no slot's owner, no node and no
/// epoch, nothing nodes.conf holds (a slot being migrated is not in it), so
/// a save waited for here made nothing of the command's own durable. It
/// cost the reply a save all the same, skipped as unchanged or, with another
/// under way, written and synced: on two of the five commands a resharding
/// sends for each slot. `SETSLOT NODE`, which changes an owner, is answered
/// once its save is synced.
fn migration_state_changed(ctx: &Ctx) {
    ctx.cluster.save_soon();
}

fn cmd_setslot(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    if cmd.len() < 4 {
        return resp_error("ERR wrong number of arguments for 'cluster|setslot' command");
    }
    let slot: u16 = match parse_slot_of_command(cmd[2]) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let action = match std::str::from_utf8(cmd[3]) {
        Ok(s) => s.to_ascii_uppercase(),
        Err(_) => return resp_error("ERR invalid action"),
    };
    // Not on a slot an atomic slot migration to or from this node is moving
    // (#755), whatever the form, as Redis: first, before anything is looked
    // at or deleted; and again, with the tasks locked, as the change is made.
    let known = matches!(
        action.as_str(),
        "IMPORTING" | "MIGRATING" | "STABLE" | "NODE"
    );
    if known && let Err(e) = ctx.cluster.setslot_unless_migrating(slot, || Ok(())) {
        return resp_error(&format!("ERR {e}"));
    }

    match action.as_str() {
        "MIGRATING" => {
            if cmd.len() != 5 {
                return resp_error(
                    "ERR wrong number of arguments for 'cluster|setslot|migrating' command",
                );
            }
            let dest = match crate::cluster::node::parse_node_id(cmd[4]) {
                Some(id) => id,
                None => return resp_error("ERR Invalid node id"),
            };
            if let Err(e) = ctx
                .cluster
                .setslot_unless_migrating(slot, || ctx.cluster.set_migrating(slot, dest))
            {
                return resp_error(&format!("ERR {e}"));
            }
            slot_changed_state();
            // And the writes already in the gate are waited for. A write
            // that found its key missing from the slot before it was
            // migrating, and makes it here, is done before this answers: the
            // `CLUSTER GETKEYSINSLOT` that comes next finds the key. One that
            // had not reached the gate is sent on with `-ASK`.
            drop(crate::write_gate::cut());
            migration_state_changed(ctx);
            resp_simple("OK")
        }
        "IMPORTING" => {
            if cmd.len() != 5 {
                return resp_error(
                    "ERR wrong number of arguments for 'cluster|setslot|importing' command",
                );
            }
            let src = match crate::cluster::node::parse_node_id(cmd[4]) {
                Some(id) => id,
                None => return resp_error("ERR Invalid node id"),
            };
            if let Some(refused) = before_slots_come(ctx, &[slot], "SETSLOT IMPORTING") {
                return refused;
            }
            if let Err(e) = ctx
                .cluster
                .setslot_unless_migrating(slot, || ctx.cluster.set_importing(slot, src))
            {
                return resp_error(&format!("ERR {e}"));
            }
            slot_changed_state();
            migration_state_changed(ctx);
            resp_simple("OK")
        }
        "STABLE" => {
            if cmd.len() != 4 {
                return resp_error(
                    "ERR wrong number of arguments for 'cluster|setslot|stable' command",
                );
            }
            let cleared = ctx.cluster.setslot_unless_migrating(slot, || {
                ctx.cluster.clear_migration(slot);
                Ok(())
            });
            if let Err(e) = cleared {
                return resp_error(&format!("ERR {e}"));
            }
            slot_changed_state();
            migration_state_changed(ctx);
            resp_simple("OK")
        }
        "NODE" => {
            if cmd.len() != 5 {
                return resp_error(
                    "ERR wrong number of arguments for 'cluster|setslot|node' command",
                );
            }
            let new_owner = match crate::cluster::node::parse_node_id(cmd[4]) {
                Some(id) => id,
                None => return resp_error("ERR Invalid node id"),
            };
            // `command_gate::skips` lets `SETSLOT ... NODE` past the gate,
            // for the keys `NODE` to this node may delete first. To another
            // node it takes the gate here, as every command does, and is
            // turned away as they are by a script past its time limit: the
            // look below for keys of the slot is then not beside a
            // transaction or a script that writes one.
            let _gate = if new_owner != ctx.cluster.myself() {
                #[cfg(feature = "lua")]
                let overrun = crate::commands::lua::running_script_is_over_its_time_limit;
                #[cfg(not(feature = "lua"))]
                let overrun = || false;
                match crate::command_gate::enter_unless(
                    std::time::Duration::from_millis(10),
                    overrun,
                ) {
                    Some(gate) => Some(gate),
                    None => {
                        return resp_error(
                            "BUSY Redis is busy running a script. You can only call SCRIPT KILL \
                             or SHUTDOWN NOSAVE.",
                        );
                    }
                }
            } else {
                None
            };
            // Handing a slot to another node while keys from it are still here
            // strands them: clients are redirected away, and the keys sit
            // unreachable until the slot comes back. Finish the migration.
            if new_owner != ctx.cluster.myself()
                && ctx.cluster.owns_slot(slot)
                && slot_has_keys(ctx, slot)
            {
                return resp_error(&format!(
                    "ERR Can't assign hashslot {slot} to a different node while I still hold \
                     keys for this hash slot."
                ));
            }
            if new_owner == ctx.cluster.myself()
                && let Some(refused) = before_slots_come(ctx, &[slot], "SETSLOT NODE")
            {
                return refused;
            }
            if let Err(e) = ctx
                .cluster
                .setslot_unless_migrating(slot, || ctx.cluster.finalize_slot(slot, new_owner))
            {
                return resp_error(&format!("ERR {e}"));
            }
            slot_changed_state();
            let _ = ctx.cluster.save_to_disk();
            resp_simple("OK")
        }
        other => resp_error(&format!("ERR Unknown SETSLOT subcommand '{other}'")),
    }
}

// ── CLUSTER MIGRATION (Redis 8.4) ────────────────────────────────────────────
//
// CLUSTER MIGRATION IMPORT start-slot end-slot [start-slot end-slot ...]
// CLUSTER MIGRATION CANCEL <ID task-id | ALL>
// CLUSTER MIGRATION STATUS [ID task-id | ALL]
//
// Atomic slot migration: see `cluster::migration`.

fn cmd_migration(ctx: &mut Ctx) -> Vec<u8> {
    use crate::cluster::migration;
    let cmd = &ctx.cmd;
    if cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|migration' command");
    }
    let registry = &ctx.cluster.slot_migrations;
    let action = String::from_utf8_lossy(cmd[2]).to_ascii_uppercase();
    // `ID <task-id>` or `ALL`, for CANCEL and STATUS.
    let selector = |args: &[&[u8]]| -> Result<Option<String>, Vec<u8>> {
        match args {
            [all] if all.eq_ignore_ascii_case(b"ALL") => Ok(None),
            [id, task] if id.eq_ignore_ascii_case(b"ID") => {
                Ok(Some(String::from_utf8_lossy(task).into_owned()))
            }
            _ => Err(resp_error("ERR syntax error")),
        }
    };

    match action.as_str() {
        "IMPORT" => {
            let ranges = match migration::parse_ranges(&cmd[3..]) {
                Ok(r) => r,
                Err(e) => return resp_error(&format!("ERR {e}")),
            };
            match migration::start_import(migration::Env::from_ctx(ctx), ranges) {
                Ok(id) => resp_bulk_str(&id),
                Err(e) => resp_error(&format!("ERR {e}")),
            }
        }
        "CANCEL" => match selector(&cmd[3..]) {
            Ok(id) => resp_integer(registry.cancel(id.as_deref()) as i64),
            Err(e) => e,
        },
        "STATUS" => {
            // With no argument, the same as ALL.
            let id = if cmd.len() == 3 {
                None
            } else {
                match selector(&cmd[3..]) {
                    Ok(id) => id,
                    Err(e) => return e,
                }
            };
            let resp = crate::commands::handler::effective_resp_for_reply(ctx);
            let text = |s: &str| resp_bulk_str(s);
            let number = |n: u64| resp_integer(n.min(i64::MAX as u64) as i64);
            let tasks: Vec<Vec<u8>> = registry
                .all()
                .iter()
                .filter(|task| id.as_deref().is_none_or(|id| task.id == id))
                .map(|task| {
                    resp_map_for(
                        resp,
                        vec![
                            text("id"),
                            text(&task.id),
                            text("slots"),
                            text(&migration::ranges_text(&task.ranges)),
                            text("source"),
                            text(node_id_str(&task.source)),
                            text("dest"),
                            text(node_id_str(&task.dest)),
                            text("operation"),
                            text(match task.operation {
                                migration::Operation::Import => "import",
                                migration::Operation::Migrate => "migrate",
                            }),
                            text("state"),
                            text(task.state.name()),
                            text("last_error"),
                            text(&task.last_error),
                            text("retries"),
                            number(task.retries),
                            text("create_time"),
                            number(task.create_time_ms),
                            text("start_time"),
                            number(task.start_time_ms),
                            text("end_time"),
                            number(task.end_time_ms),
                            text("write_pause_ms"),
                            number(task.write_pause_ms),
                            text("capture_pause_ms"),
                            number(task.capture_pause_ms),
                            text("takeover_refused"),
                            text(&task.takeover_refused),
                        ],
                    )
                })
                .collect();
            resp_array(tasks)
        }
        other => resp_error(&format!(
            "ERR unknown CLUSTER MIGRATION subcommand '{other}'"
        )),
    }
}

// CLUSTER SYNCSLOTS START <task-id> <dest-node-id> start end [start end ...]
//     destination → source: begin sending these slots to me
// CLUSTER SYNCSLOTS CANCEL <task-id>
//     destination → source: stop
// CLUSTER SYNCSLOTS APPLY <task-id> <command> [arg ...]
//     source → destination: a key, or a write, belonging to the slots
// CLUSTER SYNCSLOTS TAKEOVER <task-id>
//     source → destination: that was everything; the slots are yours
// CLUSTER SYNCSLOTS FAIL <task-id> <reason> [start end ...] [FROM <node-id>]
//     source → destination: I have given up on this attempt. OK promises the
//     slots were not taken and will not be in this attempt; an error says
//     they have been, or are being, taken over
//     (`migration::source_failed`)

fn cmd_syncslots(ctx: &mut Ctx) -> Vec<u8> {
    use crate::cluster::migration;
    if ctx.cmd.len() < 4 {
        return resp_error("ERR wrong number of arguments for 'cluster|syncslots' command");
    }
    let action = String::from_utf8_lossy(ctx.cmd[2]).to_ascii_uppercase();
    let task_id = String::from_utf8_lossy(ctx.cmd[3]).into_owned();
    let done = |result: Result<(), String>| match result {
        Ok(()) => resp_simple("OK"),
        Err(e) => resp_error(&format!("ERR {e}")),
    };

    match action.as_str() {
        "START" => {
            if ctx.cmd.len() < 7 {
                return resp_error("ERR syntax error");
            }
            let Some(dest) = crate::cluster::node::parse_node_id(ctx.cmd[4]) else {
                return resp_error("ERR Invalid node id");
            };
            let ranges = match migration::parse_ranges(&ctx.cmd[5..]) {
                Ok(r) => r,
                Err(e) => return resp_error(&format!("ERR {e}")),
            };
            done(migration::start_source(
                migration::Env::from_ctx(ctx),
                &task_id,
                dest,
                ranges,
            ))
        }
        "CANCEL" => {
            ctx.cluster.slot_migrations.cancel(Some(&task_id));
            resp_simple("OK")
        }
        "TAKEOVER" => {
            // It waits (see `migration::take_over`): on an io_uring worker,
            // run on a thread of its own, while the worker serves its other
            // connections.
            if crate::deferred::on_ring_thread() && !crate::deferred::running_elsewhere() {
                if crate::deferred::run_alone_elsewhere(&mut ctx.blocking, &ctx.cmd) {
                    return crate::pause::HELD_IN_GATE.to_vec();
                }
                // Not where it can wait without holding up the worker's
                // other connections: refused, and the source keeps the
                // slots (it asks, and is told they were not taken).
                return resp_error(
                    "ERR the takeover cannot wait on this connection: the slots stay with \
                     the source",
                );
            }
            let pause_ms = migration::write_pause_timeout_ms(ctx.config);
            // The source's config epoch, from a source of this release:
            // `TAKEOVER <task-id> <epoch>`.
            let source_epoch = ctx
                .cmd
                .get(4)
                .and_then(|e| std::str::from_utf8(e).ok())
                .and_then(|e| e.parse().ok());
            let taken =
                migration::take_over(ctx.cluster, &task_id, ctx.client_id, pause_ms, source_epoch);
            if taken.is_ok() {
                note_import_source(ctx, false);
            }
            done(taken)
        }
        "FAIL" => {
            let reason = ctx
                .cmd
                .get(4)
                .map(|r| String::from_utf8_lossy(r).into_owned())
                .unwrap_or_default();
            let mut rest: &[&[u8]] = ctx.cmd.get(5..).unwrap_or_default();
            // Who asks, from a source that says (#516).
            let mut from = None;
            if let [head @ .., word, id] = rest
                && word.eq_ignore_ascii_case(b"FROM")
            {
                let Some(id) = crate::cluster::node::parse_node_id(id) else {
                    return resp_error("ERR Invalid node id");
                };
                from = Some(id);
                rest = head;
            }
            // The slots, from a source that sends them (#278).
            let ranges = if rest.is_empty() {
                Vec::new()
            } else {
                match migration::parse_ranges(rest) {
                    Ok(r) => r,
                    Err(e) => return resp_error(&format!("ERR {e}")),
                }
            };
            done(migration::source_failed(
                ctx.cluster,
                &task_id,
                &reason,
                &ranges,
                from,
            ))
        }
        "APPLY" => syncslots_apply(ctx, &task_id),
        // `CLUSTER SYNCSLOTS ORPHANCHECK <asker-id> <slot> ...`: what this
        // node, the owner another one's slot table names, says of those
        // slots before that one deletes its keys of them (#517).
        "ORPHANCHECK" => {
            let Some(asker) = crate::cluster::node::parse_node_id(ctx.cmd[3]) else {
                return resp_error("ERR Invalid node id");
            };
            let mut slots = Vec::with_capacity(ctx.cmd.len().saturating_sub(4));
            for arg in &ctx.cmd[4..] {
                match parse_slot_arg(arg) {
                    Ok(slot) => slots.push(slot),
                    Err(e) => return e,
                }
            }
            crate::log_info!(
                "Cluster: {} asks, before it deletes its keys of {} slot(s) it says are this \
                 node's, whether they are (CLUSTER DROPORPHANS)",
                crate::cluster::node_id_str(&asker),
                slots.len()
            );
            // Counts the slots' keys: O(N) in them, off the runtime.
            let answer = migration::off_the_runtime(|| {
                crate::cluster::orphans::orphan_check_answer(
                    ctx.cluster,
                    ctx.store,
                    ctx.repl_state,
                    &slots,
                )
            });
            resp_simple(&answer)
        }
        // `CLUSTER SYNCSLOTS ORPHANKEYS <asker-id> <key> ...`: which of
        // those keys this node has, looked at without using them, before
        // the asker deletes its copies (#517).
        "ORPHANKEYS" => {
            let Some(asker) = crate::cluster::node::parse_node_id(ctx.cmd[3]) else {
                return resp_error("ERR Invalid node id");
            };
            if ctx.cmd.len() < 5 {
                return resp_error("ERR syntax error");
            }
            crate::log_verbose!(
                "Cluster: {} asks which of {} key(s) this node has (CLUSTER DROPORPHANS)",
                crate::cluster::node_id_str(&asker),
                ctx.cmd.len() - 4
            );
            let answer = crate::cluster::orphans::orphan_keys_answer(
                ctx.cluster,
                ctx.store,
                ctx.repl_state,
                &ctx.cmd[4..],
            );
            resp_simple(&answer)
        }
        // `CLUSTER SYNCSLOTS SERVED -`: the slots this node serves, which the
        // coordinator of a search asks before the search and after it.
        "SERVED" => resp_bulk_str(&crate::cluster::search::Served::answer(ctx.cluster)),
        other => resp_error(&format!(
            "ERR unknown CLUSTER SYNCSLOTS subcommand '{other}'"
        )),
    }
}

/// Whether this connection carries a slot import under way here
/// (`Activity::set_import_source`).
fn note_import_source(ctx: &Ctx, carries: bool) {
    if let Some(activity) = ctx.client_registry.activity(ctx.client_id) {
        activity.set_import_source(carries);
    }
}

/// Run the command a migration's source sent, as a write of this node's own:
/// it goes to this node's replicas and AOF like any other. The slot does not
/// belong to this node yet, so the ownership check is bypassed — for this
/// command only, and only for keys inside the task's slots.
fn syncslots_apply(ctx: &mut Ctx, task_id: &str) -> Vec<u8> {
    use crate::cluster::migration;
    if ctx.cmd.len() < 5 {
        return resp_error("ERR syntax error");
    }
    let accepted = migration::accept_apply(ctx.cluster, task_id, ctx.client_id);
    note_import_source(ctx, accepted.is_ok());
    if let Err(e) = accepted {
        return resp_error(&format!("ERR {e}"));
    }
    let inner: Vec<&[u8]> = ctx.cmd[4..].to_vec();
    let name = String::from_utf8_lossy(inner[0]).to_ascii_uppercase();
    if !crate::replication::command_mutates_for_replication(&name, &inner) {
        return resp_error("ERR only writes can be applied to an importing slot");
    }
    let Some(task) = ctx.cluster.slot_migrations.get(task_id) else {
        return resp_error("ERR no such import in progress");
    };
    let keys = crate::keyspec::key_positions(&name, &inner);
    let inside = !keys.is_empty()
        && keys
            .iter()
            .all(|pos| migration::in_ranges(&task.ranges, key_hash_slot(inner[pos])));
    if !inside {
        return resp_error("ERR the command's keys are not in the importing slots");
    }

    // Values on disk it needs are read back first: `CLUSTER` itself is sent
    // back to have them read, and runs again (`store::promote`). What it
    // answers now is dropped.
    let tiered = crate::store::promote::on();
    let sent_back = || resp_error("ERR values on disk are read back first");
    if tiered && crate::store::promote::needed_first(ctx.store, *ctx.selected_db, &name, &inner) {
        return sent_back();
    }

    let saved_cmd = std::mem::replace(&mut ctx.cmd, inner);
    let saved_bypass = std::mem::replace(&mut ctx.bypass_cluster_check, true);
    let result = {
        // A write like any other: whole, as far as a cut is concerned, and
        // in order with the other writes to its keys.
        let _command = crate::command_gate::enter();
        let _gate = crate::write_gate::enter();
        let _order = crate::write_order::lock_keys(
            *ctx.selected_db,
            crate::keyspec::key_positions(&name, &ctx.cmd)
                .iter()
                .map(|pos| ctx.cmd[pos]),
        );
        if tiered {
            crate::commands::handler::says_it_writes(&name, &ctx.cmd);
        }
        let result = crate::commands::handler::dispatch_command_handlers(ctx, &name)
            .unwrap_or_else(|| resp_error("ERR unknown command"));
        if tiered && crate::store::promote::met() {
            // It has changed nothing, and nothing of it goes anywhere.
            sent_back()
        } else {
            crate::commands::handler::apply_write_side_effects(ctx, &name, &result);
            result
        }
    };
    ctx.cmd = saved_cmd;
    ctx.bypass_cluster_check = saved_bypass;

    if result.starts_with(b"-") {
        result
    } else {
        resp_simple("OK")
    }
}

/// The shards of `db` that can hold keys of `slot`: in cluster mode, where a
/// key's shard is chosen by its slot, the one shard of the slot; else all of
/// them.
fn shards_of_slot(db: &crate::store::Db, slot: u16) -> impl Iterator<Item = &crate::store::Shard> {
    let (skip, take) = if crate::store::sharded_by_slot() {
        (crate::store::shard_of_slot(db.len(), slot), 1)
    } else {
        (0, db.len())
    };
    db.iter().skip(skip).take(take)
}

/// Whether any key in the selected database hashes to `slot`.
fn slot_has_keys(ctx: &Ctx, slot: u16) -> bool {
    shards_of_slot(&ctx.store[*ctx.selected_db], slot).any(|shard| {
        crate::read_lock!(shard)
            .keys()
            .any(|k| key_hash_slot(k) == slot)
    })
}

// ── MIGRATE host port key|"" db timeout [COPY] [REPLACE]
//            [AUTH password | AUTH2 username password] [KEYS key [key ...]] ──
//
// Move keys to another node: serialise each, RESTORE it there, and delete it
// here once the destination has acknowledged it. This is what a cluster
// resharding is made of — `redis-cli --cluster reshard` and `rebalance` drive
// it with the `KEYS` form, a batch of keys from one slot at a time.
//
// It used to handle one key, of type string only, sent as a plain `SET`: the
// TTL was dropped in transit, every other type was refused, and the `KEYS`
// form the resharding tools rely on was rejected outright.

pub fn handle_migrate(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    if name != "MIGRATE" {
        return None;
    }
    // It blocks this thread on the network for up to its timeout: with
    // `--io-model tokio`, a worker that waits so keeps the sockets and
    // timers of every client unpolled unless it hands its place over first
    // (#274, see `hold_while_moving`).
    Some(crate::cluster::migration::off_the_runtime(|| migrate(ctx)))
}

/// One key on its way out: name, serialised value, absolute expiry (0 = none).
struct Outgoing {
    key: crate::store::Key,
    payload: Vec<u8>,
    expires_at_ms: u64,
}

fn migrate(ctx: &mut Ctx) -> Vec<u8> {
    use std::io::Write;
    use std::net::ToSocketAddrs;
    use std::time::Duration;

    let cmd = &ctx.cmd;
    if cmd.len() < 6 {
        return resp_error("ERR wrong number of arguments for 'migrate' command");
    }
    let Ok(host) = std::str::from_utf8(cmd[1]) else {
        return resp_error("ERR invalid host");
    };
    let Some(port) = std::str::from_utf8(cmd[2])
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
    else {
        return resp_error("ERR invalid port");
    };
    let Some(dest_db) =
        crate::commands::login::strict_integer(cmd[4]).and_then(|n| usize::try_from(n).ok())
    else {
        return resp_error("ERR value is not an integer or out of range");
    };
    let timeout = match crate::commands::login::strict_integer(cmd[5]) {
        // Redis treats a non-positive timeout as one second.
        Some(ms) if ms > 0 => Duration::from_millis(ms as u64),
        Some(_) => Duration::from_secs(1),
        None => return resp_error("ERR value is not an integer or out of range"),
    };

    // ── Options ──────────────────────────────────────────────────────────
    let mut copy = false;
    let mut replace = false;
    let mut auth: Option<Vec<Vec<u8>>> = None;
    // The key argument, or with `KEYS` what follows it: an empty key
    // argument names the empty key unless `KEYS` follows, as in Redis (#458).
    let mut keys: Vec<&[u8]> = vec![cmd[3]];
    let mut i = 6;
    while i < cmd.len() {
        let option = cmd[i].to_ascii_uppercase();
        match option.as_slice() {
            b"COPY" => copy = true,
            b"REPLACE" => replace = true,
            b"AUTH" => {
                let Some(password) = cmd.get(i + 1) else {
                    return resp_error("ERR syntax error");
                };
                auth = Some(vec![b"AUTH".to_vec(), password.to_vec()]);
                i += 1;
            }
            b"AUTH2" => {
                let (Some(user), Some(password)) = (cmd.get(i + 1), cmd.get(i + 2)) else {
                    return resp_error("ERR syntax error");
                };
                auth = Some(vec![b"AUTH".to_vec(), user.to_vec(), password.to_vec()]);
                i += 2;
            }
            b"KEYS" => {
                if !cmd[3].is_empty() {
                    return resp_error(
                        "ERR When using MIGRATE KEYS option, the key argument must be set to \
                         the empty string",
                    );
                }
                // KEYS is the last option: everything after it is a key.
                // None at all is a migration of nothing (`NOKEY`).
                keys = cmd[i + 1..].to_vec();
                break;
            }
            _ => return resp_error("ERR syntax error"),
        }
        i += 1;
    }

    let db = *ctx.selected_db;
    // The test hook that holds a write up before its gate: `MIGRATE` takes
    // its gate here (`hold_while_moving`), not where other writes do.
    #[cfg(debug_assertions)]
    if !copy && !crate::write_gate::held_by_this_thread() {
        crate::pause::test_stall_before_the_gate(&ctx.cmd);
    }
    // From before the keys are read until they are deleted here, writes to
    // them wait (#295). Not for `COPY`, which deletes nothing: it holds the
    // locks of its keys' hash tags only, as a client's command does.
    let (_holding, _tags_of_copy) = if copy {
        match lock_tags_of_keys(ctx) {
            Ok(tags) => (None, tags),
            Err(sent_back) => return sent_back,
        }
    } else {
        match hold_while_moving(ctx, db, &keys) {
            Ok(holding) => (holding, None),
            Err(sent_back) => return sent_back,
        }
    };
    // A `CLIENT PAUSE` set since this passed its connection's pause check:
    // it would delete its keys here after the pause had been answered and
    // the master's offset read, and a switchover at that offset would keep
    // them on the promoted replica (#640). It goes back to its connection,
    // out of the gate, and is held there like any write during the pause,
    // as `run_command` holds a write that finds the pause in its gate.
    if _holding.is_some()
        && !ctx.apply_replication
        && crate::pause::write_held_in_gate(&ctx.cmd)
        && !crate::commands::blocking::client_gone(ctx)
    {
        drop(_holding);
        return crate::commands::blocking::hold_for_pause(ctx);
    }
    // A node that has become a replica since this was routed: its keys are
    // its master's, and deleting them once they are sent would leave it
    // without keys its master has (#348). In the write gate, held from here
    // until they are deleted (`hold_while_moving`, or the transaction or
    // script this runs in), this is exact: a master becomes a replica with
    // the gate cut.
    if !copy && !ctx.apply_replication && ctx.repl_state.is_slave() {
        return resp_error("READONLY You can't write against a read only replica.");
    }

    // ── Serialise what exists ────────────────────────────────────────────
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut outgoing: Vec<Outgoing> = Vec::with_capacity(keys.len());
    for &key in &keys {
        // Any bytes: a key that is not text was skipped here, and the
        // command answered OK without moving it.
        if crate::commands::helpers::lazy_expire_key(ctx.store, db, key) {
            continue;
        }
        // The value and its time to live, read together.
        let (value, expires_at_ms) = {
            let shard = crate::store::get_shard(&ctx.store[db], key);
            match crate::read_lock!(shard).get_expiring(key) {
                // Read back first; the answer is not sent.
                Some((crate::store::ValueRef::OnDisk(_), _)) => {
                    return resp_simple("NOKEY");
                }
                Some((v, expires)) => (v.to_value(), expires.unwrap_or(0)),
                None => continue,
            }
        };
        if expires_at_ms != 0 && expires_at_ms <= now_ms {
            continue;
        }
        let payload = match crate::snapshot::dump_payload(&value) {
            Ok(p) => p,
            Err(e) => {
                let key = String::from_utf8_lossy(key);
                return resp_error(&format!("ERR could not serialise '{key}': {e}"));
            }
        };
        outgoing.push(Outgoing {
            key: crate::store::Key::new(key),
            payload,
            expires_at_ms,
        });
    }
    if outgoing.is_empty() {
        return resp_simple("NOKEY");
    }

    // ── Send ─────────────────────────────────────────────────────────────
    let addr = crate::config::host_port(host, port);
    // A connection kept from an earlier call to the same target, opened
    // with the same `AUTH` and TLS setup, and still open; else a new one
    // (#726). See `cluster::migrate_conns`: nothing written on it has been
    // sent before, and nothing is sent again.
    let conn_key = crate::cluster::migrate_conns::Key::new(host, port, auth.as_deref());
    let mut conn = match crate::cluster::migrate_conns::take(&conn_key) {
        Some(conn) => conn,
        None => {
            let Some(socket_addr) = addr.to_socket_addrs().ok().and_then(|mut it| it.next()) else {
                return resp_error(&format!("IOERR could not resolve {addr}"));
            };
            // TLS with `tls-cluster`, as every connection between nodes.
            match crate::node_tls::connect_node(host, &socket_addr, timeout) {
                Ok((stream, socket)) => crate::cluster::migrate_conns::Conn::new(stream, socket),
                Err(e) => {
                    return resp_error(&format!(
                        "IOERR error or timeout connecting to the client: {e}"
                    ));
                }
            }
        }
    };
    conn.set_timeout(timeout);

    let mut pipeline = Vec::new();
    // Replies that precede the per-key ones and must each be +OK.
    let mut preamble: Vec<&str> = Vec::new();
    // Every time, as Redis sends it: a password the target no longer takes
    // fails the call on a kept connection too.
    if let Some(auth) = &auth {
        pipeline.extend_from_slice(&crate::resp::write::encode_resp_command(auth));
        preamble.push("AUTH");
    }
    // Only when the connection is not in that database already.
    if conn.db != Some(dest_db) {
        pipeline.extend_from_slice(&crate::resp::write::encode_resp_command(&[
            b"SELECT".to_vec(),
            dest_db.to_string().into_bytes(),
        ]));
        preamble.push("SELECT");
    }
    for item in &outgoing {
        // ASKING is single-shot and must immediately precede the RESTORE: the
        // destination is still only *importing* the slot, and would answer a
        // bare RESTORE with a redirect back to us.
        pipeline.extend_from_slice(&crate::resp::write::encode_resp_command(&[
            b"ASKING".to_vec()
        ]));
        let mut restore = vec![
            b"RESTORE".to_vec(),
            item.key.as_bytes().to_vec(),
            item.expires_at_ms.to_string().into_bytes(),
            item.payload.clone(),
        ];
        if replace {
            restore.push(b"REPLACE".to_vec());
        }
        if item.expires_at_ms != 0 {
            // Absolute, so the key expires when it would have here however
            // long the transfer takes.
            restore.push(b"ABSTTL".to_vec());
        }
        pipeline.extend_from_slice(&crate::resp::write::encode_resp_command(&restore));
    }
    // On any failure from here on, `conn` is dropped, closing the
    // connection, and nothing is sent again: some of it may have run.
    {
        let sock = conn.reader.get_mut();
        if let Err(e) = sock.write_all(&pipeline).and_then(|()| sock.flush()) {
            return resp_error(&format!(
                "IOERR error or timeout writing to target instance: {e}"
            ));
        }
    }

    // ── Read the replies ─────────────────────────────────────────────────
    for what in preamble {
        match read_status_reply(&mut conn.reader) {
            Ok(Ok(())) => {}
            Ok(Err(reply)) => {
                return resp_error(&format!(
                    "ERR Target instance replied with error to {what}: {reply}"
                ));
            }
            Err(e) => {
                return resp_error(&format!(
                    "IOERR error or timeout reading to target instance: {e}"
                ));
            }
        }
    }
    conn.db = Some(dest_db);
    let mut moved: Vec<&Outgoing> = Vec::with_capacity(outgoing.len());
    let mut failure: Option<String> = None;
    // Whether every reply came whole, so that the connection can be kept.
    // An error reply is a whole reply; one saying the connection is not
    // logged in is not kept for all that.
    let mut reusable = true;
    for item in &outgoing {
        // ASKING's reply does not matter; RESTORE's does. A destination that
        // is not in cluster mode answers ASKING with an error and still
        // performs the RESTORE.
        let asking = read_status_reply(&mut conn.reader);
        let restore = match asking {
            Err(e) => Err(e),
            Ok(_) => read_status_reply(&mut conn.reader),
        };
        match restore {
            Ok(Ok(())) => moved.push(item),
            Ok(Err(reply)) => {
                if reply.starts_with("NOAUTH") || reply.starts_with("WRONGPASS") {
                    reusable = false;
                }
                failure.get_or_insert(format!("ERR Target instance replied with error: {reply}"));
            }
            Err(e) => {
                // The connection is gone; nothing after this can be confirmed.
                failure.get_or_insert(format!(
                    "IOERR error or timeout reading to target instance: {e}"
                ));
                reusable = false;
                break;
            }
        }
    }
    // Kept for the next call only with every reply read whole, and nothing
    // left unread on it, in its buffer or, with TLS, in rustls's.
    let keep = |mut conn: crate::cluster::migrate_conns::Conn, reusable: bool| {
        if reusable && conn.drained() {
            crate::cluster::migrate_conns::put(conn_key.clone(), conn);
        }
    };

    if copy || moved.is_empty() {
        keep(conn, reusable);
        return match failure {
            None => resp_simple("OK"),
            Some(error) => resp_error(&error),
        };
    }

    // ── Delete what the destination confirmed ────────────────────────────
    crate::aof::failpoint("migrate-before-delete");
    let not_deleted = delete_moved(ctx, db, &moved, _holding.is_some());
    // The copies sent of the keys kept here are older than they are: they
    // are taken back, so that the newest, here, is the only one (#295).
    let take_back = !not_deleted.kept.is_empty() && only_here(ctx, &not_deleted.kept);
    let taken_back = take_back && take_back_copies(&mut conn.reader, &not_deleted.kept);
    keep(conn, reusable && (taken_back || !take_back));
    // The copies of the keys gone from here stay at the destination: a
    // client is sent there for a key that is not here, and may have
    // written it there since.
    let (kept, gone) = (not_deleted.kept.clone(), not_deleted.gone.clone());
    // Their order, held until the copies are gone, is let go of.
    drop(not_deleted);
    if failure.is_none() && !(kept.is_empty() && gone.is_empty()) {
        failure = Some(written_while_moving(&kept, &gone, &addr, taken_back));
    }
    match failure {
        None => resp_simple("OK"),
        Some(error) => resp_error(&error),
    }
}

/// What [`migrate`] holds from before it reads its keys until it has
/// deleted them here, so that nothing writes them meanwhile (#295). Let go
/// of in this order: the keys' write order, the write gate and the locks of
/// the keys' hash tags, then the keys' mark (the writes that waited for
/// them go on, and find them gone). The gate is entered first by the tags'
/// locks when there are any, and let go of last by them.
struct MoveHold {
    _order: crate::write_order::OrderGuard,
    _gate: crate::write_gate::WriteGuard,
    _tags: Option<crate::tag_locks::KeysGuard>,
    _marked: crate::key_moves::Marked,
}

/// Hold `keys`, of database `db`, for a `MIGRATE` that will delete them:
/// - **the keys' mark** (`key_moves`): a write that enters the write gate
///   after this, to one of them, steps out and waits (`run_command`); a
///   transaction that does is refused with `TRYAGAIN` (its commands run
///   alone, and cannot wait);
/// - then a wait for every write already in the gate (`write_gate::cut`,
///   let go of at once), the ones that looked before the mark among them;
/// - **the write gate and the keys' write order, whole**: an expiry, an
///   eviction or the field-expiry sweep waits for the move too.
///
/// Not the command gate: a transaction or a script waiting to run alone
/// holds back every command that comes after it, and with one in the
/// queue at each round trip a node being resharded did little else.
///
/// Writes to other keys go on, but for the instant of the cut and a key
/// that shares a stripe of the write order. A cut (a checkpoint, a full
/// sync, a handoff) waits for the move: for as long as the destination
/// takes to answer, each step at most `MIGRATE`'s timeout. A real handoff
/// under way is waited out first, as a write waits it out.
///
/// A script, in the write gate already, does not wait on the mark: its
/// write to a marked key it did not declare is refused with `TRYAGAIN`
/// (`handler::script_key_refusal`), and its declared keys were waited for
/// before it ran. The keys are deleted only if they still hold what was
/// sent, and kept with `TRYAGAIN` otherwise. Nothing is held, and `None` returned,
/// from inside a transaction or a script that runs alone (nothing runs
/// beside them), or when this thread is in the write gate already. A script
/// that runs beside others under its tags is refused `MIGRATE` before it
/// gets here (`handler::run_from_script`, #340).
///
/// Whatever the keys' hash tags: a client's `MIGRATE` comes here holding no
/// tag's lock (`tag_locks::migrate_keys`), so a key with a tag is marked,
/// and waited for by the writes, scripts and transactions that come after
/// the mark, as a key without one is. The locks of the tags are then taken
/// here (**the tags' locks**), so that a script that runs beside others
/// under one of them is waited for, or waits, as for a client's command.
///
/// The order everything is taken in, and nothing earlier in it is taken
/// while something later is held:
/// 1. a real handoff under way waited out (`pause::HANDOFF`, held by
///    nothing here);
/// 2. the keys' mark, then the cut (which cannot be taken from inside the
///    write gate: so nothing below is held yet);
/// 3. the write gate, entered by the tags' locks (`tag_locks`: gate, then
///    tags, lowest first) or here;
/// 4. the keys' write order (`write_order`), as every writer takes it after
///    the gate and the tags.
///
/// A handoff that began meanwhile is found again inside the gate, as a
/// write finds it (`pause::HANDOFF`, checked in the gate): all of it is let
/// go of, the handoff waited out, and it is all taken again. Where a script
/// holds one of the tags and the connection can wait for it off its thread
/// (#882), it is let go of too and the `MIGRATE` is sent back to wait and
/// run again: `Err` with its reply.
fn hold_while_moving(
    ctx: &mut Ctx,
    db: usize,
    keys: &[&[u8]],
) -> Result<Option<MoveHold>, Vec<u8>> {
    if crate::command_gate::alone_on_this_thread() || crate::write_gate::held_by_this_thread() {
        // Nested only from a transaction or a script that runs alone (the
        // command gate alone), a script held to its tags, or the replication
        // stream. A client's `MIGRATE` is not in the write gate here:
        // `run_command` leaves it out of the gate, for this to take.
        debug_assert!(
            crate::command_gate::alone_on_this_thread()
                || crate::tag_locks::in_script()
                || ctx.apply_replication,
            "a client's MIGRATE reached hold_while_moving in the write gate"
        );
        return Ok(None);
    }
    loop {
        while crate::pause::handoff() {
            crate::pause::wait_out_handoff();
        }
        let marked = crate::key_moves::mark(db, keys.iter().map(|key| key.to_vec()).collect());
        drop(crate::write_gate::cut());
        let tags = lock_tags_of_keys(ctx)?;
        let gate = crate::write_gate::enter();
        if crate::pause::handoff() {
            drop(gate);
            drop(tags);
            drop(marked);
            continue;
        }
        let order = crate::write_order::lock_keys(db, keys.iter().copied());
        return Ok(Some(MoveHold {
            _order: order,
            _gate: gate,
            _tags: tags,
            _marked: marked,
        }));
    }
}

/// The locks of the hash tags of the keys the `MIGRATE` in `ctx.cmd` names,
/// when commands lock the tags of their keys (`tag_locks::enabled`), as a
/// client's command takes them before it runs (`run_command`, which leaves
/// a `MIGRATE`'s to this): they enter the write gate. None from inside a
/// transaction or a script, which hold the command gate alone or run under
/// their own tags. `Err` with the reply to give when a script holds one of
/// them and the connection waits for it off its thread (#882): nothing is
/// held then, and the `MIGRATE` runs again once the script is done.
fn lock_tags_of_keys(ctx: &mut Ctx) -> Result<Option<crate::tag_locks::KeysGuard>, Vec<u8>> {
    if !crate::tag_locks::enabled()
        || crate::command_gate::alone_on_this_thread()
        || crate::tag_locks::in_script()
    {
        return Ok(None);
    }
    let Some(keys) = crate::tag_locks::migrate_keys(&ctx.cmd) else {
        return Ok(None);
    };
    #[cfg(feature = "lua")]
    {
        match crate::commands::handler::lock_tags_found(ctx, keys) {
            Ok(tags) => Ok(tags),
            Err(busy) => {
                crate::commands::blocking::hold_for_tags(ctx, busy);
                Err(crate::pause::HELD_IN_GATE.to_vec())
            }
        }
    }
    #[cfg(not(feature = "lua"))]
    {
        Ok(crate::tag_locks::lock_found_keys(keys, &ctx.cmd))
    }
}

/// How near its time a hash's field may be and still be on one side only of
/// [`same_hash_but_for_expired_fields`]: the two sides are read a moment
/// apart, and a read between them may have dropped a field that ran out.
/// Its time, kept as the Unix milliseconds the payload carries, is the
/// same on both sides to the millisecond (#594).
const FIELD_TIME_SLACK_MS: u64 = 5;

/// Whether `value`, a hash, holds what `payload` held but for fields whose
/// time has run out since: a read (`HGETALL`) drops those, and that is no
/// write.
///
/// A field that is due, or nearly, may be on either side alone: the decoder
/// drops the payload's fields whose time is up, by a time that is up to 2 ms
/// early, and here a field is due by the monotonic clock. Compared field by
/// field with each side's own rule, an unchanged hash with a field in its
/// last 2 ms looked written, and `MIGRATE` answered `TRYAGAIN` (#332). So
/// the two sides are compared by one clock and one rule: every field that is
/// not within [`FIELD_TIME_SLACK_MS`] of its time, on either side, is on the
/// other side too, with the same value and a time (or none) that agrees.
fn same_hash_but_for_expired_fields(value: &crate::types::KiviDBValue, payload: &[u8]) -> bool {
    use crate::types::{HashInner, KiviDBValue, SetInner};
    let restored = crate::snapshot::restore_payload(payload);
    // A set with member TTLs, by the same rule: every member not about to
    // go is on the other side too, with a time (or none) that agrees.
    if let (KiviDBValue::SetEx(now), Some(KiviDBValue::SetEx(then))) = (value, &restored) {
        let (now, then) = (now.read(), then.read());
        let soon = crate::replication::unix_ms().saturating_add(FIELD_TIME_SLACK_MS);
        let held_by = |a: &SetInner, b: &SetInner| {
            let mut all = true;
            a.members.for_each(|member| {
                let time = a.deadline(member);
                all &= time.is_some_and(|time| time <= soon)
                    || (b.members.contains(member) && time == b.deadline(member));
            });
            all
        };
        return held_by(&now, &then) && held_by(&then, &now);
    }
    let (KiviDBValue::HashEx(now), Some(KiviDBValue::HashEx(then))) = (value, restored) else {
        return false;
    };
    let (now, then) = (now.read(), then.read());
    // The real clock, not the command's reading: this compares what is in
    // memory now with a payload that went over the network meanwhile.
    let soon = crate::replication::unix_ms().saturating_add(FIELD_TIME_SLACK_MS);
    let same_time = |a: Option<&u64>, b: Option<&u64>| a == b;
    // Every field of `a` not about to go is in `b`, the same.
    let held_by = |a: &HashInner, b: &HashInner| {
        a.fields.iter().all(|(field, val)| {
            let time = a.expiries.get(field);
            time.is_some_and(|time| *time <= soon)
                || (b.fields.get_bytes(field) == Some(val.bytes())
                    && same_time(time, b.expiries.get(field)))
        })
    };
    held_by(&now, &then) && held_by(&then, &now)
}

/// Delete the keys the destination has confirmed, each only if it still
/// holds what was sent: the same value, and the same time to live (#274).
///
/// [`hold_while_moving`] keeps the writes of clients off the keys while
/// they travel (`held`), and a script's commands are refused a key it
/// did not declare that is marked (`handler::script_key_refusal`). Where it
/// holds nothing (see there), a key can be written in the meantime: the write is acknowledged here, and
/// the destination has the value from before it, so deleting the key would
/// lose an acknowledged write. Such a key is kept, and returned, for
/// `MIGRATE` to fail with: the slot then still holds it here, its newest
/// value, and moving it again takes the write along. A key gone meanwhile is
/// returned too, unless it went because its time was up: the destination's
/// copy has the same absolute time, and is gone there as well.
///
/// The deletions are one write, as far as a full sync, a checkpoint and the
/// other writes to these keys are concerned: under the write gate and the
/// keys' write order (held since the keys were read, by [`hold_while_moving`],
/// or else taken here for the deletions only).
/// They are sent to replicas and the AOF as one `DEL` of exactly the keys
/// deleted, before the order is let go of. (`MIGRATE`'s reply used to be
/// propagated as a `DEL` of every key it named, deleted or not: one written
/// meanwhile, or made meanwhile by a write to a key the dump had not found,
/// was deleted on every replica and kept here.)
fn delete_moved<'a>(ctx: &Ctx, db: usize, moved: &[&'a Outgoing], held: bool) -> NotDeleted<'a> {
    let nested = crate::write_gate::held_by_this_thread();
    let mut gate = crate::write_gate::enter();
    while !nested && !ctx.apply_replication && crate::pause::handoff() {
        drop(gate);
        crate::pause::wait_out_handoff();
        gate = crate::write_gate::enter();
    }
    let order = crate::write_order::lock_keys(db, moved.iter().map(|item| item.key.as_bytes()));
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut del: Vec<Vec<u8>> = vec![b"DEL".to_vec()];
    let mut kept: Vec<&'a [u8]> = Vec::new();
    let mut gone: Vec<&'a [u8]> = Vec::new();
    for item in moved {
        let key = item.key.as_bytes();
        let shard = crate::store::get_shard(&ctx.store[db], key);
        let removal = {
            let mut map = crate::write_lock!(shard);
            let expires_at_ms = map.expires(key).unwrap_or(0);
            // Held, it may still not dump as it did: a read (`HGETALL`)
            // drops a hash's fields whose time is up, which the
            // destination's copy drops too, at the same absolute time.
            map.remove_if(key, |value| {
                // Gone to disk since it was sent: not compared, and kept.
                if matches!(value, crate::store::ValueRef::OnDisk(_)) {
                    return false;
                }
                let value = value.to_value();
                expires_at_ms == item.expires_at_ms
                    && (crate::snapshot::dump_payload(&value).is_ok_and(|now| now == item.payload)
                        || (held && same_hash_but_for_expired_fields(&value, &item.payload)))
            })
        };
        match removal {
            crate::store::Removal::Taken(taken) => {
                // Freed with the shard unlocked.
                drop(taken);
                del.push(key.to_vec());
            }
            crate::store::Removal::Kept => kept.push(key),
            crate::store::Removal::Absent => {
                let expired = item.expires_at_ms != 0 && item.expires_at_ms <= now_ms;
                if !expired {
                    gone.push(key);
                }
            }
        }
    }
    // A write routed here before these keys left, and not yet in the write
    // gate, is routed again there (#331).
    if del.len() > 1 && ctx.cluster.enabled {
        crate::pause::routes_moved();
    }
    crate::aof::failpoint("migrate-deleted");
    if del.len() > 1 && crate::replication::write_is_observed(ctx) {
        crate::replication::replicate_one_write(ctx, &del);
    }
    drop(gate);
    NotDeleted {
        kept,
        gone,
        _order: order,
    }
}

/// What [`delete_moved`] left here.
struct NotDeleted<'a> {
    /// Keys written while they travelled: here, with their newest value.
    kept: Vec<&'a [u8]>,
    /// Keys that went from here meanwhile, other than by their time running
    /// out.
    gone: Vec<&'a [u8]>,
    /// The order of the keys, still held: nothing writes them here, or
    /// deletes them, until it is let go of (see [`take_back_copies`]).
    _order: crate::write_order::OrderGuard,
}

/// Whether nobody can have written `keys` at the destination since they
/// were read here, so that the copies this `MIGRATE` sent are the only
/// thing there under those names: this node owns their slot, so clients are
/// sent here for them, and they have been here all along, so no client was
/// sent on with `-ASK` (a node migrating a slot sends a client on only for
/// a key it does not hold). Their order, held since, keeps it so: a key
/// deleted here, and then written by a client sent on to the destination,
/// would otherwise be deleted there by [`take_back_copies`].
///
/// Not when this node does not own the slot (a tool moving keys "cold" from
/// a node that is not the owner, which clients do not reach anyway), and
/// not outside cluster mode, where clients may write at the destination
/// directly.
fn only_here(ctx: &Ctx, keys: &[&[u8]]) -> bool {
    ctx.cluster.enabled
        && keys
            .iter()
            .all(|key| ctx.cluster.owns_slot(crate::cluster::key_hash_slot(key)))
}

/// Delete at the destination the copies of `keys` that this `MIGRATE` sent,
/// on the connection it sent them on (authenticated, the database selected).
/// Each `DEL` goes after `ASKING`, as the `RESTORE` did. Whether every reply
/// came back: a copy that could not be deleted stays, older than the key
/// here, as it always did before.
///
/// Without this, a key written while it travelled (#274) was on both nodes:
/// the newest value here and an older one there. `redis-cli --cluster fix`,
/// closing a slot left open, then found it on both, and, when it picked the
/// destination as the slot's owner, the older value was the one served
/// (#295).
fn take_back_copies(
    reader: &mut std::io::BufReader<Box<dyn crate::node_tls::ReadWrite>>,
    keys: &[&[u8]],
) -> bool {
    use std::io::Write;
    let mut pipeline = Vec::new();
    for key in keys {
        pipeline.extend_from_slice(&crate::resp::write::encode_resp_command(&[
            b"ASKING".to_vec()
        ]));
        pipeline.extend_from_slice(&crate::resp::write::encode_resp_command(&[
            b"DEL".to_vec(),
            key.to_vec(),
        ]));
    }
    let sock = reader.get_mut();
    if sock
        .write_all(&pipeline)
        .and_then(|()| sock.flush())
        .is_err()
    {
        return false;
    }
    // ASKING's reply and DEL's count; an error from either is still a reply.
    (0..keys.len() * 2).all(|_| read_status_reply(reader).is_ok())
}

/// The error `MIGRATE` answers with when keys it moved were written while
/// they travelled (see [`delete_moved`]): `kept` here, with their newest
/// value, or `gone` from here, deleted by something other than their time
/// running out, while their copies stay at the destination.
///
/// `TRYAGAIN`: the move did not happen for the kept keys, and can be made
/// again. A tool resharding a cluster (`redis-cli --cluster reshard`,
/// `rebalance`) stops on it and says so, rather than moving on to the next
/// keys as though the slot were empty here; run again (with `REPLACE`, or
/// `--cluster-replace`, as the destination holds a copy) it takes the keys
/// along with their writes.
fn written_while_moving(kept: &[&[u8]], gone: &[&[u8]], addr: &str, taken_back: bool) -> String {
    const SHOWN: usize = 5;
    let names = |keys: &[&[u8]]| {
        let mut names = keys
            .iter()
            .take(SHOWN)
            .map(|k| format!("'{}'", String::from_utf8_lossy(k)))
            .collect::<Vec<_>>()
            .join(", ");
        if keys.len() > SHOWN {
            names.push_str(&format!(" and {} more", keys.len() - SHOWN));
        }
        names
    };
    let a_key_was = |keys: &[&[u8]]| {
        if keys.len() == 1 {
            "a key was"
        } else {
            "keys were"
        }
    };
    let mut parts = Vec::new();
    if !kept.is_empty() {
        let copies = if taken_back {
            format!("The copies sent to {addr} were deleted there; MIGRATE them again")
        } else {
            format!("The copy sent to {addr} may be older; MIGRATE them again with REPLACE")
        };
        parts.push(format!(
            "{} written while being migrated, and kept here: {}. {copies}",
            a_key_was(kept),
            names(kept)
        ));
    }
    if !gone.is_empty() {
        let lead = match (parts.is_empty(), gone.len()) {
            (true, _) => a_key_was(gone),
            (false, 1) => "A key was",
            (false, _) => "Keys were",
        };
        parts.push(format!(
            "{lead} deleted here while being migrated: {}. The {} sent to {addr} {} still there",
            names(gone),
            if gone.len() == 1 { "copy" } else { "copies" },
            if gone.len() == 1 { "is" } else { "are" },
        ));
    }
    format!("TRYAGAIN {}", parts.join(". "))
}

/// Read one reply that is expected to be a status. `Ok(Ok(()))` for any `+`
/// reply, `Ok(Err(text))` for an error reply (or an integer), `Err` when
/// the connection fails or times out, or the reply is cut short or is of
/// another kind: a reply of more than one line would leave the rest of it
/// to be read as the next reply, and the connection is not used again
/// (`cluster::migrate_conns`).
fn read_status_reply(
    reader: &mut std::io::BufReader<Box<dyn crate::node_tls::ReadWrite>>,
) -> std::io::Result<Result<(), String>> {
    use std::io::BufRead;
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "connection closed by target instance",
        ));
    }
    if !line.ends_with("\r\n") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "reply cut short by target instance",
        ));
    }
    if !line.starts_with(['+', '-', ':']) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("unexpected reply from target instance: {}", line.trim_end()),
        ));
    }
    let line = line.trim_end_matches(['\r', '\n']);
    Ok(match line.strip_prefix('+') {
        Some(_) => Ok(()),
        None => Err(line.trim_start_matches('-').to_string()),
    })
}

// ── CLUSTER RESET [HARD | SOFT] ──────────────────────────────────────────────

fn cmd_reset(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    let hard = if cmd.len() == 2 {
        false // default is SOFT
    } else if cmd.len() == 3 {
        match std::str::from_utf8(cmd[2]) {
            Ok(s) => match s.to_ascii_uppercase().as_str() {
                "HARD" => true,
                "SOFT" => false,
                _ => return resp_error("ERR syntax: CLUSTER RESET [HARD | SOFT]"),
            },
            Err(_) => return resp_error("ERR invalid argument"),
        }
    } else {
        return resp_error("ERR wrong number of arguments for 'cluster|reset' command");
    };

    // No slot takeover is under way, nor begins, while this runs: it would
    // drop the slots and the config the takeover is saving.
    let Some(_takeovers_held) = ctx.cluster.slot_migrations.hold_takeovers() else {
        return resp_error(
            "ERR a slot takeover is under way on this node; try CLUSTER RESET again once it has \
             ended",
        );
    };

    // As in FLUSHSLOTS: no write lands between the check for keys below
    // and the reset dropping the slots.
    let cut = (!crate::command_gate::alone_on_this_thread()).then(crate::write_gate::cut);

    // Redis refuses to reset a master that holds keys: the reset drops its
    // slots, and the keys would be left belonging to nothing. (A replica's
    // dataset is flushed by the reset instead.)
    if ctx.cluster.my_master_id().is_none() && !hard {
        let has_keys = ctx
            .store
            .iter()
            .any(|db| db.iter().any(|shard| !crate::read_lock!(shard).is_empty()));
        if has_keys {
            return resp_error(
                "ERR CLUSTER RESET can't be called with master nodes containing keys",
            );
        }
    }

    // FLUSHALL the data on hard reset, mirroring Redis behavior.
    if hard {
        let new_id = ctx.cluster.hard_reset();
        let flushed = crate::store::clear_store(ctx.store);
        let indexes = crate::vector::drop_all_indexes(ctx.index_store);
        crate::vector::drop_all_dicts(ctx.dict_store);
        crate::store::clear_ts_label_index(ctx.ts_index);
        if flushed.should_trim() || indexes > 0 {
            crate::commands::memory::purge_allocator();
        }
        log_info!(
            "Cluster: Hard reset performed — new node ID {}",
            node_id_str(&new_id)
        );
    } else {
        ctx.cluster.soft_reset();
        log_info!("Cluster: Soft reset performed");
    }
    drop(cut);

    // The imports of the master this node followed are no longer its to
    // settle: it is no one's replica, nor in that cluster (#741). Before it
    // becomes a master, which would begin their cleanup.
    ctx.cluster
        .followed_imports
        .forget_all(ctx.cluster, "CLUSTER RESET");

    // Drop our replica relationship if any.
    if let Err(why) = ctx.repl_state.try_become_master() {
        return resp_error(&format!("ERR {why}"));
    }

    resp_simple("OK")
}

// ── CLUSTER MYSHARDID ────────────────────────────────────────────────────────
//
// This node's shard id, 40 hex characters, as Redis keeps it: its master's
// while it is a replica, and kept when a replica is promoted, so a shard's id
// is the same before and after a failover (#563). See `ClusterNode::shard_id`.

fn cmd_myshardid(ctx: &mut Ctx) -> Vec<u8> {
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    resp_bulk_str(crate::cluster::node_id_str(&ctx.cluster.my_shard_id()))
}

// ── CLUSTER SLOT-STATS ───────────────────────────────────────────────────────
//
// Two forms:
//   CLUSTER SLOT-STATS SLOTSRANGE <start> <end>
//   CLUSTER SLOT-STATS ORDERBY <metric> [LIMIT <n>] [ASC | DESC]
//
// We track `key-count` honestly (computed by walking the keyspace) and report
// 0 for cpu-usec / network-bytes-in / network-bytes-out — these would require
// per-slot instrumentation we don't currently have.
//
// Returns an array of slot stat entries. Each entry is a 2-element array:
//   [slot, [field1, value1, field2, value2, ...]]

fn cmd_slot_stats(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if let Some(err) = require_cluster_mode(ctx.cluster) {
        return err;
    }
    if cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'cluster|slot-stats' command");
    }
    let mode = match std::str::from_utf8(cmd[2]) {
        Ok(s) => s.to_ascii_uppercase(),
        Err(_) => return resp_error("ERR syntax error"),
    };

    // Compute key counts per slot, only for slots we own.
    // Walk every key in the selected DB once.
    let key_counts = key_counts_per_slot(&ctx.store[*ctx.selected_db], ctx.cluster);

    let entries: Vec<(u16, u64)> = match mode.as_str() {
        "SLOTSRANGE" => {
            if cmd.len() != 5 {
                return resp_error("ERR syntax: CLUSTER SLOT-STATS SLOTSRANGE start-slot end-slot");
            }
            let start: u16 = match parse_slot_arg(cmd[3]) {
                Ok(s) => s,
                Err(e) => return e,
            };
            let end: u16 = match parse_slot_arg(cmd[4]) {
                Ok(s) => s,
                Err(e) => return e,
            };
            if start > end {
                return resp_error(&format!("ERR Invalid range {start}-{end}"));
            }
            (start..=end)
                .filter(|s| ctx.cluster.owns_slot(*s))
                .map(|s| (s, key_counts.get(&s).copied().unwrap_or(0)))
                .collect()
        }
        "ORDERBY" => {
            if cmd.len() < 4 {
                return resp_error(
                    "ERR syntax: CLUSTER SLOT-STATS ORDERBY metric [LIMIT n] [ASC | DESC]",
                );
            }
            let metric = match std::str::from_utf8(cmd[3]) {
                Ok(s) => s.to_ascii_lowercase(),
                Err(_) => return resp_error("ERR invalid metric"),
            };
            // Only "key-count" is meaningful for us.
            if metric != "key-count" {
                return resp_error(&format!(
                    "ERR ORDERBY metric '{metric}' not supported (use 'key-count')"
                ));
            }
            let mut limit: usize = 16384;
            // Busiest first unless asked otherwise, as in Redis: the
            // command is for finding the hot slots. It was ascending (#139).
            let mut descending = true;
            let mut i = 4;
            while i < cmd.len() {
                let arg = match std::str::from_utf8(cmd[i]) {
                    Ok(s) => s.to_ascii_uppercase(),
                    Err(_) => return resp_error("ERR syntax error"),
                };
                match arg.as_str() {
                    "LIMIT" => {
                        i += 1;
                        if i >= cmd.len() {
                            return resp_error("ERR LIMIT requires a value");
                        }
                        limit = match std::str::from_utf8(cmd[i])
                            .ok()
                            .and_then(|s| s.parse().ok())
                        {
                            Some(n) => n,
                            None => return resp_error("ERR invalid LIMIT"),
                        };
                    }
                    "ASC" => descending = false,
                    "DESC" => descending = true,
                    other => {
                        return resp_error(&format!("ERR unexpected token '{other}'"));
                    }
                }
                i += 1;
            }
            // Take all our owned slots, sort by count, truncate.
            let mut all: Vec<(u16, u64)> = (0..crate::cluster::CLUSTER_SLOTS as u16)
                .filter(|s| ctx.cluster.owns_slot(*s))
                .map(|s| (s, key_counts.get(&s).copied().unwrap_or(0)))
                .collect();
            if descending {
                all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            } else {
                all.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
            }
            all.truncate(limit);
            all
        }
        other => return resp_error(&format!("ERR Unknown subcommand '{other}'")),
    };

    let resp_entries: Vec<Vec<u8>> = entries
        .into_iter()
        .map(|(slot, key_count)| {
            resp_array(vec![
                resp_integer(slot as i64),
                resp_array(vec![
                    resp_bulk_str("key-count"),
                    resp_integer(key_count as i64),
                    resp_bulk_str("cpu-usec"),
                    resp_integer(0),
                    resp_bulk_str("network-bytes-in"),
                    resp_integer(0),
                    resp_bulk_str("network-bytes-out"),
                    resp_integer(0),
                ]),
            ])
        })
        .collect();
    resp_array(resp_entries)
}

/// Walk the selected DB once and return a map of slot → key-count, but only
/// for slots we own. Used by CLUSTER SLOT-STATS.
///
/// O(N) over all keys in the DB. For a multi-million-key DB this is slow,
/// but SLOT-STATS is an operator command, not a hot-path one — fine for now.
///
/// The slots this node owns are read once, before any shard is locked. It
/// used to look each key's slot up in the slot table with the key's shard
/// locked; with a deletion of a lost slot's keys waiting for that shard,
/// and `ADDSLOTS` waiting for the deletion's batch with the slot table
/// held, the three waited for each other for good, and the node with them
/// (#353; see `ClusterState`).
pub(crate) fn key_counts_per_slot(
    db: &crate::store::Db,
    cluster: &ClusterState,
) -> std::collections::HashMap<u16, u64> {
    let owned = cluster.owned_slots();
    let mut counts: std::collections::HashMap<u16, u64> = std::collections::HashMap::new();
    for shard in db.iter() {
        let map = crate::read_lock!(shard);
        for k in map.keys() {
            let slot = key_hash_slot(k);
            if owned[slot as usize] {
                *counts.entry(slot).or_insert(0) += 1;
            }
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{HashInner, KiviDBValue};
    use std::time::Instant;

    /// `CLUSTER SHARDS`: a master that owns slots has an entry of its own,
    /// even beside another of its shard id; a failed master without slots
    /// joins its shard's slot owner, one that has not failed does not (#563).
    #[test]
    fn every_slot_owner_has_a_shard_entry_of_its_own() {
        use crate::cluster::{ClusterNode, generate_node_id};
        let shard = generate_node_id();
        let master = |flags: NodeFlags| {
            let mut n = ClusterNode::new(generate_node_id(), "127.0.0.1".into(), 7000, 17000);
            n.flags = NodeFlags::MASTER | flags;
            n.shard_id = shard;
            n
        };
        let (a, b) = (master(NodeFlags::empty()), master(NodeFlags::empty()));
        let failed = master(NodeFlags::FAIL);
        let suspect = master(NodeFlags::PFAIL);
        let empty = master(NodeFlags::empty());
        let mut replica = ClusterNode::new(generate_node_id(), "127.0.0.1".into(), 7001, 17001);
        replica.flags = NodeFlags::REPLICA;
        replica.master_id = Some(failed.id);
        let mut slots = vec![None; crate::cluster::slot::CLUSTER_SLOTS];
        slots[0] = Some(a.id);
        slots[1] = Some(b.id);
        let ids = [a.id, b.id, failed.id, suspect.id, empty.id, replica.id];
        let nodes: ahash::AHashMap<_, _> = [a, b, failed, suspect, empty, replica]
            .into_iter()
            .map(|n| (n.id, n))
            .collect();
        let [a, b, failed, suspect, empty, replica] = ids;

        let entries = shard_entries(&nodes, &slots);
        assert_eq!(entries.len(), 4, "{entries:?}");
        let of = |id| {
            entries
                .iter()
                .find(|e| e[0] == id)
                .cloned()
                .unwrap_or_default()
        };
        assert!(
            of(b).len() == 1 || of(a).len() == 1,
            "a and b each lead an entry"
        );
        let folded: Vec<_> = entries.iter().filter(|e| e.len() > 1).collect();
        assert_eq!(folded.len(), 1, "{entries:?}");
        let folded = folded[0];
        assert!(folded[0] == a || folded[0] == b);
        assert_eq!(folded.len(), 3, "the failed master and its replica");
        assert!(folded.contains(&failed) && !folded.contains(&suspect));
        assert_eq!(of(suspect), vec![suspect], "a suspected master is apart");
        assert_eq!(
            *folded.last().unwrap(),
            replica,
            "replicas come after the masters"
        );
        assert_eq!(
            of(empty),
            vec![empty],
            "a master that has not failed stays apart"
        );
    }

    /// A hash of `(field, value, time)`.
    fn hash(fields: &[(&str, &str, Option<u64>)]) -> KiviDBValue {
        let mut inner = HashInner::new();
        for (field, value, time) in fields {
            inner.fields.insert_bytes(field, value.as_bytes());
            if let Some(time) = time {
                inner.expiries.insert(field, *time);
            }
        }
        KiviDBValue::HashEx(std::sync::Arc::new(parking_lot::RwLock::new(inner)))
    }

    fn payload(value: &KiviDBValue) -> Vec<u8> {
        crate::snapshot::dump_payload(value).unwrap()
    }

    /// A field a few milliseconds from its time, on one side and not the
    /// other, or with times that differ: a read between the two may have
    /// dropped it. The hash is unchanged (#332).
    #[test]
    fn a_hash_whose_field_is_about_to_expire_is_unchanged() {
        let now = crate::types::field_now();
        let later = now + 3_600_000;
        let sent = payload(&hash(&[
            ("kept", "1", None),
            ("timed", "2", Some(later)),
            ("brief", "3", Some(now - 1)),
        ]));
        let here = hash(&[
            ("kept", "1", None),
            ("timed", "2", Some(later)),
            ("brief", "3", Some(now + 3)),
        ]);
        assert!(same_hash_but_for_expired_fields(&here, &sent));
        // And the other way round: the field is gone here, and still in the
        // payload, a moment from its time.
        let sent = payload(&hash(&[("kept", "1", None), ("brief", "3", Some(now + 3))]));
        let here = hash(&[("kept", "1", None)]);
        assert!(same_hash_but_for_expired_fields(&here, &sent));
    }

    /// A field written, added, deleted or given another time, away from
    /// the edge, is a write.
    #[test]
    fn a_hash_written_while_it_travelled_is_not_the_same() {
        let later = crate::types::field_now() + 3_600_000;
        let sent = payload(&hash(&[("a", "1", None), ("b", "2", Some(later))]));
        for here in [
            hash(&[("a", "9", None), ("b", "2", Some(later))]),
            hash(&[("a", "1", None), ("b", "9", Some(later))]),
            hash(&[("a", "1", None), ("b", "2", Some(later)), ("c", "3", None)]),
            hash(&[("a", "1", None)]),
            hash(&[("a", "1", None), ("b", "2", None)]),
            hash(&[("a", "1", Some(later)), ("b", "2", Some(later))]),
            hash(&[("a", "1", None), ("b", "2", Some(later + 1_000))]),
            // Given another time a millisecond off: a write too, now that
            // both sides keep the very millisecond (#594).
            hash(&[("a", "1", None), ("b", "2", Some(later + 1))]),
        ] {
            assert!(!same_hash_but_for_expired_fields(&here, &sent));
        }
        let here = hash(&[("a", "1", None), ("b", "2", Some(later))]);
        assert!(same_hash_but_for_expired_fields(&here, &sent));
    }

    /// Run `MIGRATE` with `args` as the command is run once it has been
    /// routed, on a node with `store` and `repl_state`.
    fn migrate_after_routing(
        store: &crate::store::Store,
        repl_state: &Arc<crate::replication::ReplState>,
        args: &[&str],
    ) -> Vec<u8> {
        use crate::commands::ctx::NoopAofSender;
        let lastsave = Arc::new(parking_lot::RwLock::new(0i64));
        let (hub_tx, _hub_rx) = crate::replication::HubTx::channel();
        let config = Arc::new(crate::config::Config::default());
        let started_at = Instant::now();
        let index_store = crate::vector::new_index_store();
        let dict_store = crate::vector::new_dict_store();
        let wait_table = Arc::new(crate::wait_table::WaitTable::new());
        let ts_index = crate::store::new_ts_index();
        let pubsub = crate::pubsub::PubSubHub::new();
        let acl_store = crate::acl::new_acl_store("");
        let acl_log = crate::acl::new_acl_log();
        let slowlog = crate::slowlog::new_slowlog(u64::MAX, 0);
        let latency = crate::latency::new_latency_tracker();
        let (compaction_tx, _compaction_rx) = crate::vector::new_compaction_channel();
        let cluster = Arc::new(ClusterState::new_disabled());
        let client_registry = crate::client_registry::new_client_registry();
        let monitor_registry = crate::monitor::new_monitor_registry();
        let tracking_table = crate::tracking::new_tracking_table();
        let mut selected_db = 0usize;
        let mut ctx = Ctx {
            cmd: args.iter().map(|a| a.as_bytes()).collect(),
            store,
            lastsave: &lastsave,
            selected_db: &mut selected_db,
            aof_tx: &NoopAofSender,
            aof_enabled: false,
            config: &config,
            started_at: &started_at,
            index_store: &index_store,
            dict_store: &dict_store,
            wait_table: &wait_table,
            ts_index: &ts_index,
            pubsub: &pubsub,
            hub_tx: &hub_tx,
            repl_state,
            watch_registry: &crate::watch::NoopWatchRegistry,
            client_id: 0,
            client_registry: &client_registry,
            resp: 2,
            acl_store: &acl_store,
            acl_log: &acl_log,
            slowlog: &slowlog,
            latency: &latency,
            compaction_tx: &compaction_tx,
            cluster: &cluster,
            bypass_cluster_check: false,
            apply_replication: false,
            skip_write_side_effects: false,
            peer_addr: "127.0.0.1:1",
            peer_ipv6: false,
            monitor_registry: &monitor_registry,
            authenticated_user: "default",
            tracking_table: &tracking_table,
            blocking: None,
        };
        handle_migrate(&mut ctx, "MIGRATE").unwrap()
    }

    /// `MIGRATE` on a node that has become a replica since the command was
    /// routed is refused with `READONLY`, and sends nothing: it would have
    /// deleted, once sent, keys its master has (#348). Its keys stay. On a
    /// master it goes ahead, and reaches the destination.
    #[test]
    fn migrate_on_a_node_that_became_a_replica_after_routing_is_refused() {
        let _pause = crate::pause::TEST_LOCK.lock();
        crate::pause::clear_pause();
        let destination = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        destination.set_nonblocking(true).unwrap();
        let port = destination.local_addr().unwrap().port().to_string();
        let store = crate::store::new_store(1);
        let _ = crate::store::get_shard(&store[0], "moving")
            .write()
            .insert_str("moving", "v");
        let has_key = || {
            crate::read_lock!(crate::store::get_shard(&store[0], "moving")).contains_key("moving")
        };
        let args = ["MIGRATE", "127.0.0.1", port.as_str(), "moving", "0", "200"];

        let repl_state = Arc::new(crate::replication::ReplState::new_master());
        repl_state.become_slave();
        let reply = migrate_after_routing(&store, &repl_state, &args);
        assert!(
            reply.starts_with(b"-READONLY"),
            "{}",
            String::from_utf8_lossy(&reply)
        );
        assert!(has_key());
        assert!(
            destination.accept().is_err(),
            "a replica's MIGRATE reached the destination"
        );

        // On a master, it goes ahead: the destination does not answer, and
        // the key stays.
        let repl_state = Arc::new(crate::replication::ReplState::new_master());
        let reply = migrate_after_routing(&store, &repl_state, &args);
        assert!(
            !reply.starts_with(b"-READONLY"),
            "{}",
            String::from_utf8_lossy(&reply)
        );
        assert!(destination.accept().is_ok());
        assert!(has_key());
    }
}
