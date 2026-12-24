// src/cluster/bus/message.rs
//
// Wire format for cluster bus messages. RESP-based for simplicity.
//
// Message types:
//   MEET <sender_id> <sender_endpoint>
//     "I don't know you yet, please add me to your routing table."
//
//   PING <sender_id> <sender_endpoint> <gossip_array>
//     "I'm alive. Here are some peers I know about, in case you don't."
//
//   PONG <sender_id> <sender_endpoint> <gossip_array> [... <held_as_owner>]
//     "Reply to your PING/MEET. Same gossip payload as PING."
//     A PONG to a node that the sender holds as the owner of slots, while
//     that node's own heartbeats say it is a replica, has an eighth field:
//     a 2-element array of the number of masters that own slots in the
//     sender's view and those slots, at that node's config epoch in the
//     sender's view, in the form of the slot claims (an [`OwnerReport`]). A
//     node of an earlier version reads no further than the seventh field.
//     See `ClusterState::promotion_to_complete`.
//
//   FAILOVER_AUTH_REQUEST <sender_id> <endpoint> <master_id> [force | <slot_claims>]
//   FAILOVER_AUTH_REQUEST <sender_id> <endpoint> <master_id> force <slot_claims>
//   FAILOVER_AUTH_ACK <sender_id> <epoch>
//     Replica election. `force` marks a manual failover. An automatic one
//     carries instead the slots the candidate's master owns in its view, at
//     that master's config epoch, as a PING's are (#524). A node of an
//     earlier version takes any fifth field that is not `force` for an
//     automatic failover, and reads no further. A manual one carries them
//     after `force`, in a sixth field (#742), only to a node that says it
//     reads them (`vote-claims` in its own PING/PONG flags): a node of an
//     earlier version refuses a request of six fields. A field that should
//     be claims and does not read as valid ones has the vote refused.
//
//   UPDATE <sender_id> <owner_id> <owner_endpoint> <slot_claims> [<owner_id> ...]
//     The answer of a voter that refused a candidate because it knows a
//     newer owner of slots the candidate claimed: each such owner, its
//     address and config epoch, and its slots at that epoch, as its own
//     PING would claim them (Redis's UPDATE, #742). The candidate takes
//     them in as it takes a PING's claims, and asks again. Sent only in
//     answer to a request that carried claims, which no earlier version
//     sends: a node of an earlier version, which drops a connection on a
//     message type it does not know, is never sent one.
//
//   FAIL <sender_id> <failed_id>
//     "A majority of masters agree this node is down."
//
//   PUBLISH <sender_id> <channel> <payload> <c|s>
//     A message published on another node, for local subscribers.
//
//   MFSTART <sender_id>  /  MFACK <sender_id> <offset>
//     Manual-failover handshake between a replica and its master.
//
//   OFFSET <sender_id>  /  OFFSET_ACK <sender_id> <offset>
//     A replica whose master failed asks its fellow replicas how far each has
//     read, to rank itself before it stands for election. A node that does not
//     know OFFSET drops the connection: the asker counts it as unknown.
//
// <sender_endpoint> is a colon-packed string:
//     "<ip>:<client_port>:<cluster_port>:<config_epoch>"
// Yes, this means an IPv6 address would break the parser. We use IPv4 only
// for now — adding [::1]-style bracketing is a one-line fix when needed.
//
// <gossip_array> is a RESP array of 4-element subarrays:
//     [node_id, endpoint, flags_string, master_id_or_empty]
//
// A node's hostname (`cluster-announce-hostname`) travels in its flags
// string, as a `host=<name>` token: nodes that do not know it ignore an
// unknown token, where a new field would have them drop the message. The
// sender's own `cluster-announce-client-ipv4` / `-ipv6` travel the same way
// in its PING and PONG, as `cip4=<address>` and `cip6=<address>` (#847), and
// never in gossip, as in Valkey: only a node's own word is taken. An IPv6
// address has colons but no commas, and the flags string is split on commas
// only. A
// hostname has no commas (see `valid_hostname`). Decoders take at least the
// fields they know and skip any after them, so that a later version can add
// some.
// Up to 3 entries per heartbeat; receiver merges them into its routing table.

use crate::cluster::node::{ClientIps, NodeFlags, NodeId, parse_node_id};
use crate::resp::write::{resp_array, resp_bulk, resp_bulk_str};

/// One node's entry inside a gossip payload.
#[derive(Debug, Clone)]
pub struct GossipEntry {
    pub id: NodeId,
    pub ip: String,
    pub client_port: u16,
    pub cluster_port: u16,
    pub config_epoch: u64,
    pub flags: NodeFlags,
    pub master_id: Option<NodeId>,
    /// Empty when the node announces none, or the sender does not know it.
    pub hostname: String,
    /// The node's `cluster-announce-client-port`; 0 when none, or unknown.
    /// Travels in the flags string as `cport=<port>`, as the hostname does.
    pub announced_client_port: u16,
}

/// One slot range the sender claims to own, with the epoch at which the
/// claim was made. Receivers compare against their own ownership and
/// keep the higher epoch's claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotClaim {
    pub start: u16,
    pub end: u16,
    pub epoch: u64,
}

/// What a PONG's sender says of the node it answers, when it holds that
/// node as the owner of slots while that node says it is a replica: the
/// eighth field of the PONG. See `ClusterState::promotion_to_complete`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerReport {
    /// How many masters own slots in the sender's view.
    pub masters: usize,
    /// The slots it holds the node as the owner of, each range at that
    /// node's config epoch in the sender's view.
    pub claims: Vec<SlotClaim>,
}

impl OwnerReport {
    /// A report as it may be taken in: at least one range and at most one
    /// per slot, each within the slots and not reversed, and a count of
    /// masters between 1 and the number of slots (each owns one at least).
    /// Anything else is taken for no report.
    pub fn valid(masters: usize, claims: Vec<SlotClaim>) -> Option<Self> {
        let slots = crate::cluster::CLUSTER_SLOTS;
        let ranges_fit = !claims.is_empty()
            && claims.len() <= slots
            && claims
                .iter()
                .all(|c| c.start <= c.end && (c.end as usize) < slots);
        (ranges_fit && (1..=slots).contains(&masters)).then_some(Self { masters, claims })
    }
}

/// One newer owner an `UPDATE` names: see [`BusMessage::Update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerUpdate {
    pub id: NodeId,
    pub ip: String,
    pub client_port: u16,
    pub cluster_port: u16,
    /// Its config epoch in the sender's view.
    pub config_epoch: u64,
    /// Its slots in the sender's view, at that epoch.
    pub claims: Vec<SlotClaim>,
}

/// Claims as a voter may decide on them: at most one range per slot, each
/// within the slots and not reversed. A request whose claims are anything
/// else has its vote refused (#742).
pub fn valid_claims(claims: &[SlotClaim]) -> bool {
    let slots = crate::cluster::CLUSTER_SLOTS;
    claims.len() <= slots
        && claims
            .iter()
            .all(|c| c.start <= c.end && (c.end as usize) < slots)
}

#[derive(Debug, Clone)]
pub enum BusMessage {
    Meet {
        sender_id: NodeId,
        sender_ip: String,
        sender_client_port: u16,
        sender_cluster_port: u16,
        sender_config_epoch: u64,
    },
    Ping {
        sender_id: NodeId,
        sender_ip: String,
        sender_client_port: u16,
        sender_cluster_port: u16,
        sender_config_epoch: u64,
        sender_flags: NodeFlags,
        sender_master_id: Option<NodeId>,
        /// Empty when the sender announces none.
        sender_hostname: String,
        /// Its `cluster-announce-client-port`; 0 when it announces none.
        sender_announced_client_port: u16,
        /// Its `cluster-announce-client-ipv4` / `-ipv6`; empty when it
        /// announces none, or is of an earlier version (#847).
        sender_client_ips: ClientIps,
        /// Its shard id (`CLUSTER MYSHARDID`), as a `shard=` token of its
        /// flags string; `None` from a node of an earlier version (#563).
        sender_shard_id: Option<NodeId>,
        gossip: Vec<GossipEntry>,
        slot_claims: Vec<SlotClaim>,
    },
    Pong {
        sender_id: NodeId,
        sender_ip: String,
        sender_client_port: u16,
        sender_cluster_port: u16,
        sender_config_epoch: u64,
        sender_flags: NodeFlags,
        sender_master_id: Option<NodeId>,
        /// Empty when the sender announces none.
        sender_hostname: String,
        /// Its `cluster-announce-client-port`; 0 when it announces none.
        sender_announced_client_port: u16,
        /// Its `cluster-announce-client-ipv4` / `-ipv6`; empty when it
        /// announces none, or is of an earlier version (#847).
        sender_client_ips: ClientIps,
        /// Its shard id (`CLUSTER MYSHARDID`), as a `shard=` token of its
        /// flags string; `None` from a node of an earlier version (#563).
        sender_shard_id: Option<NodeId>,
        gossip: Vec<GossipEntry>,
        slot_claims: Vec<SlotClaim>,
        /// The slots the sender holds the node it answers as the owner of,
        /// at that node's config epoch in the sender's view, and how many
        /// masters own slots there, when that node says it is a replica;
        /// `None` otherwise, from a node of an earlier version, and for a
        /// field that is not a valid report ([`OwnerReport::valid`]). See
        /// `ClusterState::promotion_to_complete`.
        held_as_owner: Option<OwnerReport>,
    },
    /// "I'm a replica of a FAIL'd master, and I want your vote to take over."
    /// Sent by a replica during election. The receiver (a master) replies
    /// with FailoverAuthAck if it agrees.
    FailoverAuthRequest {
        sender_id: NodeId,
        sender_ip: String,
        sender_client_port: u16,
        sender_cluster_port: u16,
        /// The epoch the replica is claiming for itself.
        request_epoch: u64,
        /// The replica's master, currently FAIL'd.
        master_id: NodeId,
        /// A manual failover: grant the vote although the master is healthy.
        force: bool,
        /// The slots the candidate would take over: its master's, in its
        /// view, at the master's config epoch. Sent with an automatic
        /// failover, and with a manual one to a voter that says it reads
        /// them (#742); `None` from a node of an earlier version, and with
        /// `force` to a voter that does not say so. See
        /// `ClusterState::cast_vote`.
        claims: Option<Vec<SlotClaim>>,
        /// The field that should hold the claims holds something that does
        /// not read as valid ones ([`valid_claims`]): the vote is refused,
        /// rather than decided as if there were none (#742).
        claims_unreadable: bool,
    },

    /// The newer owners of slots a candidate claimed, from a voter that
    /// refused it for that reason: see the module comment.
    Update {
        sender_id: NodeId,
        owners: Vec<OwnerUpdate>,
    },

    /// An [`BusMessage::Update`] that also says which of the slots the
    /// candidate claimed for its master came to the master after the epoch
    /// it claimed them at, each at the epoch it came at (`came_at`): those
    /// the sender knows the coming of (`moved`), and those it takes to have
    /// come at their owner's epoch (`fallback`). On the wire, `UPDATE` with
    /// one field more after the owners (`moved`), or two when `fallback` has
    /// any; a node that does not know them leaves them over.
    UpdateMoved {
        sender_id: NodeId,
        owners: Vec<OwnerUpdate>,
        moved: Vec<SlotClaim>,
        fallback: Vec<SlotClaim>,
    },

    /// "Yes, you can take over." Sent by a master in response to a valid
    /// FailoverAuthRequest. The replying master records the epoch as its
    /// last_vote_epoch to prevent voting twice in the same epoch.
    FailoverAuthAck {
        sender_id: NodeId,
        request_epoch: u64,
    },

    /// "A majority of masters agree `failed_id` is down." Sent to every node
    /// by whichever one reaches quorum, so the verdict does not have to
    /// trickle out three gossip entries at a time while replicas wait on it.
    Fail {
        sender_id: NodeId,
        failed_id: NodeId,
    },

    /// A `PUBLISH` (or `SPUBLISH`, when `sharded`) issued on another node,
    /// forwarded so subscribers connected to this one receive it.
    Publish {
        sender_id: NodeId,
        channel: Vec<u8>,
        payload: Vec<u8>,
        sharded: bool,
    },

    /// Manual failover, step one: a replica asks its master to stop taking
    /// writes and say how far the replica has to catch up.
    MfStart { sender_id: NodeId },

    /// The master's answer: writes are paused, and the replica is caught up
    /// once its replication offset reaches `target_offset`.
    MfAck {
        sender_id: NodeId,
        target_offset: u64,
    },

    /// A replica asks another replica of the same master for its replication
    /// offset, to rank itself before an election.
    OffsetQuery { sender_id: NodeId },

    /// The answer: the replica's replication offset.
    OffsetAck { sender_id: NodeId, offset: u64 },
}

impl BusMessage {
    pub fn sender_id(&self) -> &NodeId {
        match self {
            BusMessage::Meet { sender_id, .. }
            | BusMessage::Ping { sender_id, .. }
            | BusMessage::Pong { sender_id, .. }
            | BusMessage::FailoverAuthRequest { sender_id, .. }
            | BusMessage::Update { sender_id, .. }
            | BusMessage::UpdateMoved { sender_id, .. }
            | BusMessage::FailoverAuthAck { sender_id, .. }
            | BusMessage::Fail { sender_id, .. }
            | BusMessage::Publish { sender_id, .. }
            | BusMessage::MfStart { sender_id }
            | BusMessage::MfAck { sender_id, .. }
            | BusMessage::OffsetQuery { sender_id }
            | BusMessage::OffsetAck { sender_id, .. } => sender_id,
        }
    }
}

// ── Encoding ──────────────────────────────────────────────────────────────────

pub fn encode(msg: &BusMessage) -> Vec<u8> {
    match msg {
        BusMessage::Meet {
            sender_id,
            sender_ip,
            sender_client_port,
            sender_cluster_port,
            sender_config_epoch,
        } => resp_array(vec![
            resp_bulk_str("MEET"),
            resp_bulk(sender_id),
            resp_bulk_str(&format_endpoint(
                sender_ip,
                *sender_client_port,
                *sender_cluster_port,
                *sender_config_epoch,
            )),
        ]),
        BusMessage::Ping {
            sender_id,
            sender_ip,
            sender_client_port,
            sender_cluster_port,
            sender_config_epoch,
            sender_flags,
            sender_master_id,
            sender_hostname,
            sender_announced_client_port,
            sender_client_ips,
            sender_shard_id,
            gossip,
            slot_claims,
        } => resp_array(vec![
            resp_bulk_str("PING"),
            resp_bulk(sender_id),
            resp_bulk_str(&format_endpoint(
                sender_ip,
                *sender_client_port,
                *sender_cluster_port,
                *sender_config_epoch,
            )),
            resp_bulk_str(&with_shard(
                flags_with_host(
                    *sender_flags,
                    sender_hostname,
                    *sender_announced_client_port,
                    sender_client_ips,
                ),
                sender_shard_id.as_ref(),
            )),
            match sender_master_id {
                Some(m) => resp_bulk(m),
                None => resp_bulk(b""),
            },
            encode_gossip(gossip),
            encode_slot_claims(slot_claims),
        ]),
        BusMessage::Pong {
            sender_id,
            sender_ip,
            sender_client_port,
            sender_cluster_port,
            sender_config_epoch,
            sender_flags,
            sender_master_id,
            sender_hostname,
            sender_announced_client_port,
            sender_client_ips,
            sender_shard_id,
            gossip,
            slot_claims,
            held_as_owner,
        } => {
            let mut fields = vec![
                resp_bulk_str("PONG"),
                resp_bulk(sender_id),
                resp_bulk_str(&format_endpoint(
                    sender_ip,
                    *sender_client_port,
                    *sender_cluster_port,
                    *sender_config_epoch,
                )),
                resp_bulk_str(&with_shard(
                    flags_with_host(
                        *sender_flags,
                        sender_hostname,
                        *sender_announced_client_port,
                        sender_client_ips,
                    ),
                    sender_shard_id.as_ref(),
                )),
                match sender_master_id {
                    Some(m) => resp_bulk(m),
                    None => resp_bulk(b""),
                },
                encode_gossip(gossip),
                encode_slot_claims(slot_claims),
            ];
            // Only when there is something in it: every other PONG keeps
            // the seven fields it had.
            if let Some(report) = held_as_owner {
                fields.push(resp_array(vec![
                    resp_bulk_str(&report.masters.to_string()),
                    encode_slot_claims(&report.claims),
                ]));
            }
            resp_array(fields)
        }
        BusMessage::FailoverAuthRequest {
            sender_id,
            sender_ip,
            sender_client_port,
            sender_cluster_port,
            request_epoch,
            master_id,
            force,
            claims,
            claims_unreadable: _,
        } => {
            let mut fields = vec![
                resp_bulk_str("FAILOVER_AUTH_REQUEST"),
                resp_bulk(sender_id),
                resp_bulk_str(&format_endpoint(
                    sender_ip,
                    *sender_client_port,
                    *sender_cluster_port,
                    *request_epoch,
                )),
                resp_bulk(master_id),
            ];
            // Only present when set, so an ordinary request stays in the
            // four-field form that nodes running an older build accept. A
            // manual failover's claims follow `force`: the sender gives
            // them only to a voter that reads six fields (#742).
            if *force {
                fields.push(resp_bulk_str("force"));
            }
            if let Some(claims) = claims {
                fields.push(encode_slot_claims(claims));
            }
            resp_array(fields)
        }
        // Flat, three fields an owner: the parser allows four levels of
        // arrays, and the claims take two.
        BusMessage::Update { sender_id, owners } => resp_array(update_fields(sender_id, owners)),
        BusMessage::UpdateMoved {
            sender_id,
            owners,
            moved,
            fallback,
        } => {
            let mut fields = update_fields(sender_id, owners);
            fields.push(encode_slot_claims(moved));
            if !fallback.is_empty() {
                fields.push(encode_slot_claims(fallback));
            }
            resp_array(fields)
        }
        BusMessage::FailoverAuthAck {
            sender_id,
            request_epoch,
        } => resp_array(vec![
            resp_bulk_str("FAILOVER_AUTH_ACK"),
            resp_bulk(sender_id),
            resp_bulk_str(&request_epoch.to_string()),
        ]),
        BusMessage::Fail {
            sender_id,
            failed_id,
        } => resp_array(vec![
            resp_bulk_str("FAIL"),
            resp_bulk(sender_id),
            resp_bulk(failed_id),
        ]),
        BusMessage::Publish {
            sender_id,
            channel,
            payload,
            sharded,
        } => resp_array(vec![
            resp_bulk_str("PUBLISH"),
            resp_bulk(sender_id),
            resp_bulk(channel),
            resp_bulk(payload),
            resp_bulk_str(if *sharded { "s" } else { "c" }),
        ]),
        BusMessage::MfStart { sender_id } => {
            resp_array(vec![resp_bulk_str("MFSTART"), resp_bulk(sender_id)])
        }
        BusMessage::MfAck {
            sender_id,
            target_offset,
        } => resp_array(vec![
            resp_bulk_str("MFACK"),
            resp_bulk(sender_id),
            resp_bulk_str(&target_offset.to_string()),
        ]),
        BusMessage::OffsetQuery { sender_id } => {
            resp_array(vec![resp_bulk_str("OFFSET"), resp_bulk(sender_id)])
        }
        BusMessage::OffsetAck { sender_id, offset } => resp_array(vec![
            resp_bulk_str("OFFSET_ACK"),
            resp_bulk(sender_id),
            resp_bulk_str(&offset.to_string()),
        ]),
    }
}

fn encode_slot_claims(claims: &[SlotClaim]) -> Vec<u8> {
    let entries: Vec<Vec<u8>> = claims
        .iter()
        .map(|c| {
            // Each claim is a 3-element array: [start, end, epoch] as bulks.
            // Yes, integers as bulks — keeps the parser uniform.
            resp_array(vec![
                resp_bulk_str(&c.start.to_string()),
                resp_bulk_str(&c.end.to_string()),
                resp_bulk_str(&c.epoch.to_string()),
            ])
        })
        .collect();
    resp_array(entries)
}

fn format_endpoint(ip: &str, client_port: u16, cluster_port: u16, epoch: u64) -> String {
    format!("{ip}:{client_port}:{cluster_port}:{epoch}")
}

fn encode_gossip(gossip: &[GossipEntry]) -> Vec<u8> {
    let entries: Vec<Vec<u8>> = gossip
        .iter()
        .map(|g| {
            resp_array(vec![
                resp_bulk(&g.id),
                resp_bulk_str(&format_endpoint(
                    &g.ip,
                    g.client_port,
                    g.cluster_port,
                    g.config_epoch,
                )),
                resp_bulk_str(&flags_with_host(
                    g.flags,
                    &g.hostname,
                    g.announced_client_port,
                    &ClientIps::default(),
                )),
                match g.master_id {
                    Some(m) => resp_bulk(&m),
                    None => resp_bulk(b""),
                },
            ])
        })
        .collect();
    resp_array(entries)
}

/// The tokens of a node that asks after its start whether its slots are its
/// own, and of the answer (`cluster::start_check`). An earlier version skips
/// them.
const SLOTS_TOKENS: [(NodeFlags, &str); 5] = [
    (NodeFlags::ASKS_SLOTS, "asks-slots"),
    (NodeFlags::SLOTS_YOURS, "slots-yours"),
    (NodeFlags::SLOTS_NOT_YOURS, "slots-not-yours"),
    (NodeFlags::SLOTS_IN_DOUBT, "slots-in-doubt"),
    (NodeFlags::OWNS_ASKED, "owns-asked"),
];

fn format_flags(f: NodeFlags) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if f.contains(NodeFlags::MASTER) {
        parts.push("master");
    }
    if f.contains(NodeFlags::REPLICA) {
        parts.push("replica");
    }
    if f.contains(NodeFlags::PFAIL) {
        parts.push("pfail");
    }
    if f.contains(NodeFlags::FAIL) {
        parts.push("fail");
    }
    // A token an earlier version skips, as it does `host=` (#742).
    if f.contains(NodeFlags::VOTE_CLAIMS) {
        parts.push("vote-claims");
    }
    for (flag, token) in SLOTS_TOKENS {
        if f.contains(flag) {
            parts.push(token);
        }
    }
    parts.join(",")
}

/// The flags string with the node's hostname, announced client port and
/// client addresses in it, where it has them.
fn flags_with_host(
    flags: NodeFlags,
    hostname: &str,
    client_port: u16,
    client_ips: &ClientIps,
) -> String {
    let mut s = format_flags(flags);
    if !hostname.is_empty() {
        if !s.is_empty() {
            s.push(',');
        }
        s.push_str("host=");
        s.push_str(hostname);
    }
    if client_port != 0 {
        if !s.is_empty() {
            s.push(',');
        }
        s.push_str("cport=");
        s.push_str(&client_port.to_string());
    }
    for (token, ip) in [("cip4=", &client_ips.v4), ("cip6=", &client_ips.v6)] {
        if !ip.is_empty() {
            if !s.is_empty() {
                s.push(',');
            }
            s.push_str(token);
            s.push_str(ip);
        }
    }
    s
}

/// The client addresses in a flags string, each only if it is an address
/// of its family (as Valkey loads them from its ping extensions); empty
/// where there is none.
fn client_ips_of(flags: &str) -> ClientIps {
    let find = |token: &str, ipv6: bool| {
        flags
            .split(',')
            .find_map(|tok| tok.strip_prefix(token))
            .filter(|ip| !ip.is_empty() && crate::config::client_ip_error(ip, ipv6).is_none())
            .unwrap_or("")
            .to_string()
    };
    ClientIps {
        v4: find("cip4=", false),
        v6: find("cip6=", true),
    }
}

/// `flags` with a `shard=<id>` token for the sender's shard id. A node of an
/// earlier version ignores the token, as it does `host=` and `cport=`.
fn with_shard(mut flags: String, shard_id: Option<&NodeId>) -> String {
    if let Some(id) = shard_id {
        if !flags.is_empty() {
            flags.push(',');
        }
        flags.push_str("shard=");
        flags.push_str(crate::cluster::node::node_id_str(id));
    }
    flags
}

/// The shard id in a flags string; `None` if there is none (a node of an
/// earlier version), or it is not a node id.
fn shard_of(flags: &str) -> Option<NodeId> {
    flags
        .split(',')
        .find_map(|tok| tok.strip_prefix("shard="))
        .and_then(|id| parse_node_id(id.as_bytes()))
}

/// The announced client port in a flags string; 0 if there is none.
fn cport_of(flags: &str) -> u16 {
    flags
        .split(',')
        .find_map(|tok| tok.strip_prefix("cport="))
        .and_then(|p| p.parse().ok())
        .unwrap_or(0)
}

/// The hostname in a flags string; empty if there is none.
fn host_of(flags: &str) -> String {
    flags
        .split(',')
        .find_map(|tok| tok.strip_prefix("host="))
        .unwrap_or("")
        .to_string()
}

fn parse_flags(s: &str) -> NodeFlags {
    let mut f = NodeFlags::empty();
    for tok in s.split(',') {
        match tok {
            "master" => f |= NodeFlags::MASTER,
            "replica" | "slave" => f |= NodeFlags::REPLICA,
            "pfail" | "fail?" => f |= NodeFlags::PFAIL,
            "fail" => f |= NodeFlags::FAIL,
            "vote-claims" => f |= NodeFlags::VOTE_CLAIMS,
            _ => {
                if let Some((flag, _)) = SLOTS_TOKENS.iter().find(|(_, token)| *token == tok) {
                    f |= *flag;
                }
            }
        }
    }
    f
}

// ── Decoding ──────────────────────────────────────────────────────────────────

/// Parse a single bus message. Returns None if the buffer doesn't yet
/// contain a complete message — callers should read more and retry.
/// Returns Err if the buffer contains malformed data — callers should
/// drop the connection.
pub fn decode(buf: &[u8]) -> Result<Option<(BusMessage, usize)>, String> {
    let (parts, consumed) = match parse_resp_array(buf) {
        Ok(Some(v)) => v,
        Ok(None) => return Ok(None),
        Err(e) => return Err(e),
    };
    if parts.is_empty() {
        return Err("empty bus message".into());
    }

    let msg_type = std::str::from_utf8(&parts[0]).map_err(|_| "bad msg type")?;
    match msg_type {
        "MEET" => {
            if parts.len() != 3 {
                return Err(format!("MEET expects 3 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let endpoint = std::str::from_utf8(&parts[2]).map_err(|_| "bad endpoint utf8")?;
            let (ip, cp, busp, ep) = parse_endpoint(endpoint)?;
            Ok(Some((
                BusMessage::Meet {
                    sender_id,
                    sender_ip: ip,
                    sender_client_port: cp,
                    sender_cluster_port: busp,
                    sender_config_epoch: ep,
                },
                consumed,
            )))
        }
        "PING" | "PONG" => {
            if parts.len() < 7 {
                return Err(format!("{msg_type} expects 7 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let endpoint = std::str::from_utf8(&parts[2]).map_err(|_| "bad endpoint utf8")?;
            let (sender_ip, sender_client_port, sender_cluster_port, sender_config_epoch) =
                parse_endpoint(endpoint)?;
            let flags_str = std::str::from_utf8(&parts[3]).map_err(|_| "bad flags utf8")?;
            let sender_flags = parse_flags(flags_str);
            let sender_hostname = host_of(flags_str);
            let sender_announced_client_port = cport_of(flags_str);
            let sender_client_ips = client_ips_of(flags_str);
            let sender_shard_id = shard_of(flags_str);
            let sender_master_id = if parts[4].is_empty() {
                None
            } else {
                parse_node_id(&parts[4])
            };
            let gossip = parse_gossip(&parts[5])?;
            let slot_claims = parse_slot_claims(&parts[6])?;
            let msg = if msg_type == "PING" {
                BusMessage::Ping {
                    sender_id,
                    sender_ip,
                    sender_client_port,
                    sender_cluster_port,
                    sender_config_epoch,
                    sender_flags,
                    sender_master_id,
                    sender_hostname,
                    sender_announced_client_port,
                    sender_client_ips,
                    sender_shard_id,
                    gossip,
                    slot_claims,
                }
            } else {
                // The eighth field, if there is one that reads as a valid
                // report; one that does not is left out, as an earlier
                // version leaves it.
                let held_as_owner = parts.get(7).and_then(|f| parse_owner_report(f));
                BusMessage::Pong {
                    sender_id,
                    sender_ip,
                    sender_client_port,
                    sender_cluster_port,
                    sender_config_epoch,
                    sender_flags,
                    sender_master_id,
                    sender_hostname,
                    sender_announced_client_port,
                    sender_client_ips,
                    sender_shard_id,
                    gossip,
                    slot_claims,
                    held_as_owner,
                }
            };
            Ok(Some((msg, consumed)))
        }
        "FAILOVER_AUTH_REQUEST" => {
            if !(4..=6).contains(&parts.len()) {
                return Err(format!(
                    "FAILOVER_AUTH_REQUEST expects 4 to 6 fields, got {}",
                    parts.len()
                ));
            }
            let force = parts.get(4).is_some_and(|f| f.as_slice() == b"force");
            // Anything else in the fifth field is the candidate's claims, as
            // is the sixth after `force` (#742). A field that should be them
            // and does not read as valid ones has the vote refused: it used
            // to be left out, and the vote decided with no check at all.
            let claims_field = match (parts.len(), force) {
                (5, false) => parts.get(4),
                (6, true) => parts.get(5),
                (6, false) => return Err("FAILOVER_AUTH_REQUEST: six fields without force".into()),
                _ => None,
            };
            let mut claims_unreadable = false;
            let claims = claims_field.and_then(|f| {
                let read = (f.first() == Some(&b'*'))
                    .then(|| parse_slot_claims(f).ok())
                    .flatten()
                    .filter(|c| valid_claims(c));
                claims_unreadable = read.is_none();
                read
            });
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let endpoint = std::str::from_utf8(&parts[2]).map_err(|_| "bad endpoint utf8")?;
            let (ip, cp, busp, ep) = parse_endpoint(endpoint)?;
            let master_id = parse_node_id(&parts[3]).ok_or("bad master id")?;
            Ok(Some((
                BusMessage::FailoverAuthRequest {
                    sender_id,
                    sender_ip: ip,
                    sender_client_port: cp,
                    sender_cluster_port: busp,
                    request_epoch: ep,
                    master_id,
                    force,
                    claims,
                    claims_unreadable,
                },
                consumed,
            )))
        }
        "UPDATE" => {
            if parts.len() < 2 {
                return Err(format!("UPDATE expects 2 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            // One or two fields more than three an owner: the slots that
            // came to the candidate's master after its claim (`UpdateMoved`).
            let rest = &parts[2..];
            let extra = rest.len() % 3;
            let claims_of = |field: &[u8]| {
                (field.first() == Some(&b'*'))
                    .then(|| parse_slot_claims(field).ok())
                    .flatten()
                    .filter(|c| valid_claims(c))
            };
            if extra >= 1
                && let Some(moved) = claims_of(&rest[rest.len() - extra])
                && let Some(fallback) = if extra == 2 {
                    claims_of(&rest[rest.len() - 1])
                } else {
                    Some(Vec::new())
                }
                && !(moved.is_empty() && fallback.is_empty())
            {
                return Ok(Some((
                    BusMessage::UpdateMoved {
                        sender_id,
                        owners: parse_owner_updates(&rest[..rest.len() - extra]),
                        moved,
                        fallback,
                    },
                    consumed,
                )));
            }
            Ok(Some((
                BusMessage::Update {
                    sender_id,
                    owners: parse_owner_updates(rest),
                },
                consumed,
            )))
        }
        "FAILOVER_AUTH_ACK" => {
            if parts.len() != 3 {
                return Err(format!(
                    "FAILOVER_AUTH_ACK expects 3 fields, got {}",
                    parts.len()
                ));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let request_epoch: u64 = std::str::from_utf8(&parts[2])
                .map_err(|_| "bad epoch utf8")?
                .parse()
                .map_err(|_| "bad epoch parse")?;
            Ok(Some((
                BusMessage::FailoverAuthAck {
                    sender_id,
                    request_epoch,
                },
                consumed,
            )))
        }
        "FAIL" => {
            if parts.len() != 3 {
                return Err(format!("FAIL expects 3 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let failed_id = parse_node_id(&parts[2]).ok_or("bad failed id")?;
            Ok(Some((
                BusMessage::Fail {
                    sender_id,
                    failed_id,
                },
                consumed,
            )))
        }
        "PUBLISH" => {
            if parts.len() != 5 {
                return Err(format!("PUBLISH expects 5 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let sharded = match parts[4].as_slice() {
                b"s" => true,
                b"c" => false,
                _ => return Err("bad PUBLISH kind".into()),
            };
            let mut parts = parts;
            let payload = std::mem::take(&mut parts[3]);
            let channel = std::mem::take(&mut parts[2]);
            Ok(Some((
                BusMessage::Publish {
                    sender_id,
                    channel,
                    payload,
                    sharded,
                },
                consumed,
            )))
        }
        "MFSTART" => {
            if parts.len() != 2 {
                return Err(format!("MFSTART expects 2 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            Ok(Some((BusMessage::MfStart { sender_id }, consumed)))
        }
        "MFACK" => {
            if parts.len() != 3 {
                return Err(format!("MFACK expects 3 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let target_offset: u64 = std::str::from_utf8(&parts[2])
                .map_err(|_| "bad offset utf8")?
                .parse()
                .map_err(|_| "bad offset parse")?;
            Ok(Some((
                BusMessage::MfAck {
                    sender_id,
                    target_offset,
                },
                consumed,
            )))
        }
        "OFFSET" => {
            if parts.len() < 2 {
                return Err(format!("OFFSET expects 2 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            Ok(Some((BusMessage::OffsetQuery { sender_id }, consumed)))
        }
        "OFFSET_ACK" => {
            if parts.len() < 3 {
                return Err(format!("OFFSET_ACK expects 3 fields, got {}", parts.len()));
            }
            let sender_id = parse_node_id(&parts[1]).ok_or("bad sender id")?;
            let offset: u64 = std::str::from_utf8(&parts[2])
                .map_err(|_| "bad offset utf8")?
                .parse()
                .map_err(|_| "bad offset parse")?;
            Ok(Some((
                BusMessage::OffsetAck { sender_id, offset },
                consumed,
            )))
        }
        other => Err(format!("unknown bus message type: {other}")),
    }
}

fn parse_endpoint(s: &str) -> Result<(String, u16, u16, u64), String> {
    // Format: "ip:client_port:cluster_port:config_epoch", the IP as it is
    // written bare (`::1` for IPv6): split from the right, as only the IP
    // can hold a colon.
    let mut parts: Vec<&str> = s.rsplitn(4, ':').collect();
    if parts.len() != 4 {
        return Err(format!("bad endpoint: {s}"));
    }
    parts.reverse();
    let ip = parts[0].to_string();
    let cp: u16 = parts[1]
        .parse()
        .map_err(|_| format!("bad client port: {}", parts[1]))?;
    let busp: u16 = parts[2]
        .parse()
        .map_err(|_| format!("bad cluster port: {}", parts[2]))?;
    let ep: u64 = parts[3]
        .parse()
        .map_err(|_| format!("bad epoch: {}", parts[3]))?;
    Ok((ip, cp, busp, ep))
}

fn parse_gossip(buf: &[u8]) -> Result<Vec<GossipEntry>, String> {
    // The outer array contains N nested 4-element arrays. parse_resp_array
    // returned each nested array as a single raw blob — we now re-parse
    // each blob to get its four fields out.
    let (raw_entries, _) = parse_resp_array(buf)
        .map_err(|e| format!("gossip array: {e}"))?
        .ok_or_else(|| "gossip array incomplete".to_string())?;

    let mut out = Vec::with_capacity(raw_entries.len());
    for raw in raw_entries {
        let (fields, _) = parse_resp_array(&raw)
            .map_err(|e| format!("gossip entry: {e}"))?
            .ok_or_else(|| "gossip entry incomplete".to_string())?;
        if fields.len() < 4 {
            return Err(format!(
                "gossip entry expects 4 fields, got {}",
                fields.len()
            ));
        }
        let id = parse_node_id(&fields[0]).ok_or("bad gossip node id")?;
        let endpoint = std::str::from_utf8(&fields[1]).map_err(|_| "bad gossip endpoint utf8")?;
        let (ip, cp, busp, ep) = parse_endpoint(endpoint)?;
        let flags_str = std::str::from_utf8(&fields[2]).map_err(|_| "bad flags utf8")?;
        let flags = parse_flags(flags_str);
        let master_id = if fields[3].is_empty() {
            None
        } else {
            parse_node_id(&fields[3])
        };
        out.push(GossipEntry {
            id,
            ip,
            client_port: cp,
            cluster_port: busp,
            config_epoch: ep,
            flags,
            master_id,
            hostname: host_of(flags_str),
            announced_client_port: cport_of(flags_str),
        });
    }
    Ok(out)
}

/// The eighth field of a PONG ([`OwnerReport`]): `[masters, claims]`.
/// `None` for anything that is not that, or is not a valid report: more
/// ranges than there are slots, a range reversed or past the last slot, a
/// count of masters of 0 or above the number of slots.
fn parse_owner_report(buf: &[u8]) -> Option<OwnerReport> {
    if buf.first() != Some(&b'*') {
        return None;
    }
    let (fields, _) = parse_resp_array(buf).ok()??;
    let [masters, claims] = fields.as_slice() else {
        return None;
    };
    let masters: usize = std::str::from_utf8(masters).ok()?.parse().ok()?;
    if claims.first() != Some(&b'*') {
        return None;
    }
    // The count of ranges, before any is read.
    let (entries, _) = parse_resp_array(claims).ok()??;
    if entries.is_empty() || entries.len() > crate::cluster::CLUSTER_SLOTS {
        return None;
    }
    OwnerReport::valid(masters, parse_slot_claims(claims).ok()?)
}

/// The fields of an `UPDATE`: its name, the sender, and three an owner.
/// Flat: the parser allows four levels of arrays, and the claims take two.
fn update_fields(sender_id: &NodeId, owners: &[OwnerUpdate]) -> Vec<Vec<u8>> {
    let mut fields = vec![resp_bulk_str("UPDATE"), resp_bulk(sender_id)];
    for o in owners {
        fields.push(resp_bulk(&o.id));
        fields.push(resp_bulk_str(&format_endpoint(
            &o.ip,
            o.client_port,
            o.cluster_port,
            o.config_epoch,
        )));
        fields.push(encode_slot_claims(&o.claims));
    }
    fields
}

/// The owners of an `UPDATE`, from its fields after the sender's id: three
/// for each owner, `owner_id endpoint claims`. One that is not that, or whose
/// claims are not valid ([`valid_claims`], and at least one), is left out,
/// as are fields left over.
fn parse_owner_updates(fields: &[Vec<u8>]) -> Vec<OwnerUpdate> {
    fields
        .chunks(3)
        .filter_map(|owner| {
            let [id, endpoint, claims] = owner else {
                return None;
            };
            let id = parse_node_id(id)?;
            let (ip, client_port, cluster_port, config_epoch) =
                parse_endpoint(std::str::from_utf8(endpoint).ok()?).ok()?;
            if claims.first() != Some(&b'*') {
                return None;
            }
            let claims = parse_slot_claims(claims)
                .ok()
                .filter(|c| !c.is_empty() && valid_claims(c))?;
            Some(OwnerUpdate {
                id,
                ip,
                client_port,
                cluster_port,
                config_epoch,
                claims,
            })
        })
        .collect()
}

fn parse_slot_claims(buf: &[u8]) -> Result<Vec<SlotClaim>, String> {
    let (raw_entries, _) = parse_resp_array(buf)
        .map_err(|e| format!("slot_claims array: {e}"))?
        .ok_or_else(|| "slot_claims array incomplete".to_string())?;

    let mut out = Vec::with_capacity(raw_entries.len());
    for raw in raw_entries {
        let (fields, _) = parse_resp_array(&raw)
            .map_err(|e| format!("slot_claim entry: {e}"))?
            .ok_or_else(|| "slot_claim entry incomplete".to_string())?;
        if fields.len() != 3 {
            return Err(format!("slot_claim expects 3 fields, got {}", fields.len()));
        }
        let start: u16 = std::str::from_utf8(&fields[0])
            .map_err(|_| "slot_claim start utf8")?
            .parse()
            .map_err(|_| "slot_claim start parse")?;
        let end: u16 = std::str::from_utf8(&fields[1])
            .map_err(|_| "slot_claim end utf8")?
            .parse()
            .map_err(|_| "slot_claim end parse")?;
        let epoch: u64 = std::str::from_utf8(&fields[2])
            .map_err(|_| "slot_claim epoch utf8")?
            .parse()
            .map_err(|_| "slot_claim epoch parse")?;
        out.push(SlotClaim { start, end, epoch });
    }
    Ok(out)
}

// ── Minimal RESP array parser ─────────────────────────────────────────────────
//
// We need RESP parsing here. The full RESP parser in src/resp/read.rs is
// async and works against an AsyncRead. The bus uses simple framed reads:
// we accumulate bytes until we have a complete message, then decode. So we
// roll a tiny synchronous parser tailored to the bus.

type RespArrayResponse = Result<Option<(Vec<Vec<u8>>, usize)>, String>;

// The bus port is unauthenticated, so this parser is fed by whoever can reach
// it. Each of these bounds closes a way one small hostile message could take
// the node down:
//
//   * An element count is a promise, not a fact. It used to size an
//     allocation directly — `*4000000000` asked for tens of gigabytes before
//     a single element had arrived.
//   * A bulk length was added to an offset unchecked; a length near
//     `usize::MAX` wrapped the sum and indexed out of bounds.
//   * Arrays nest by recursion. `*1\r\n*1\r\n*1\r\n...` recursed once per
//     level until the stack ran out, which is not a catchable error.
//
// The limits are far above anything a real message contains: the widest array
// is a node's slot ranges (at most 8192, if it owns every other slot), and
// the deepest nesting is message → section → entry.

/// Most elements any one array may declare.
const MAX_ARRAY_ELEMENTS: usize = 20_000;
/// Deepest array nesting accepted.
const MAX_ARRAY_DEPTH: usize = 4;
/// Largest single bulk string: a forwarded PUBLISH payload is the only large
/// one, and this is the bus's cap on it.
pub const MAX_BULK_LEN: usize = 64 * 1024 * 1024;

pub(super) fn parse_resp_array(buf: &[u8]) -> RespArrayResponse {
    parse_resp_array_at_depth(buf, 0)
}

fn parse_resp_array_at_depth(buf: &[u8], depth: usize) -> RespArrayResponse {
    if depth >= MAX_ARRAY_DEPTH {
        return Err("bus message nests too deeply".into());
    }
    if buf.is_empty() {
        return Ok(None);
    }
    if buf[0] != b'*' {
        return Err(format!("expected '*', got {:?}", buf[0] as char));
    }
    let line_end = match find_crlf(buf, 1) {
        Some(p) => p,
        None => return Ok(None),
    };
    let count: usize = std::str::from_utf8(&buf[1..line_end])
        .map_err(|_| "array count utf8")?
        .parse()
        .map_err(|_| "array count parse")?;
    if count > MAX_ARRAY_ELEMENTS {
        return Err(format!("array of {count} elements exceeds the bus limit"));
    }
    let mut pos = line_end + 2;
    // Sized by what has arrived, not by what was announced.
    let mut out: Vec<Vec<u8>> = Vec::with_capacity(count.min(64));

    for _ in 0..count {
        if pos >= buf.len() {
            return Ok(None);
        }
        match buf[pos] {
            b'$' => {
                let len_end = match find_crlf(buf, pos + 1) {
                    Some(p) => p,
                    None => return Ok(None),
                };
                let len: usize = std::str::from_utf8(&buf[pos + 1..len_end])
                    .map_err(|_| "bulk len utf8")?
                    .parse()
                    .map_err(|_| "bulk len parse")?;
                if len > MAX_BULK_LEN {
                    return Err(format!("bulk of {len} bytes exceeds the bus limit"));
                }
                let body_start = len_end + 2;
                let body_end = body_start + len;
                if buf.len() < body_end + 2 {
                    return Ok(None);
                }
                out.push(buf[body_start..body_end].to_vec());
                pos = body_end + 2;
            }
            b'*' => {
                // Nested array — return its raw bytes as a single "bulk"
                // so the caller can re-parse it. This is how we handle
                // the gossip subarray inside PING/PONG.
                let nested_start = pos;
                let (_, nested_consumed) = match parse_resp_array_at_depth(&buf[pos..], depth + 1)?
                {
                    Some(v) => v,
                    None => return Ok(None),
                };
                let nested_end = nested_start + nested_consumed;
                out.push(buf[nested_start..nested_end].to_vec());
                pos = nested_end;
            }
            other => {
                return Err(format!(
                    "expected '$' or '*' at element start, got {:?}",
                    other as char
                ));
            }
        }
    }

    Ok(Some((out, pos)))
}

fn find_crlf(buf: &[u8], start: usize) -> Option<usize> {
    (start..buf.len().saturating_sub(1)).find(|&i| buf[i] == b'\r' && buf[i + 1] == b'\n')
}

/// Whether `buf` can still become a valid message with more bytes. A sender
/// that never completes one — an endless header line, say — would otherwise
/// have its bytes buffered without limit while `decode` keeps answering "need
/// more".
pub fn exceeds_buffer_limit(buf: &[u8]) -> bool {
    // A header line is a few digits; anything long with no line break is not
    // a bus message.
    if buf.len() > 64 && !buf[..64].contains(&b'\n') {
        return true;
    }
    buf.len() > MAX_BULK_LEN + 1024 * 1024
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cluster::node::{generate_node_id, node_id_str};

    #[test]
    fn meet_round_trip() {
        let id = generate_node_id();
        let msg = BusMessage::Meet {
            sender_id: id,
            sender_ip: "127.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 5,
        };
        let bytes = encode(&msg);
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        match decoded {
            BusMessage::Meet {
                sender_id,
                sender_ip,
                sender_client_port,
                ..
            } => {
                assert_eq!(sender_id, id);
                assert_eq!(sender_ip, "127.0.0.1");
                assert_eq!(sender_client_port, 6380);
            }
            other => panic!("expected Meet, got {:?}", other),
        }
    }

    /// An IPv6 address in an endpoint is written bare and read back whole.
    #[test]
    fn an_ipv6_endpoint_round_trips() {
        let id = generate_node_id();
        for ip in [
            "::1",
            "fe80::20d:3aff:fef0:9a66",
            "2001:db8::7",
            "10.0.0.1",
            "",
        ] {
            let msg = BusMessage::Meet {
                sender_id: id,
                sender_ip: ip.into(),
                sender_client_port: 6380,
                sender_cluster_port: 16380,
                sender_config_epoch: 9,
            };
            let (decoded, _) = decode(&encode(&msg)).unwrap().unwrap();
            let BusMessage::Meet {
                sender_ip,
                sender_client_port,
                sender_cluster_port,
                sender_config_epoch,
                ..
            } = decoded
            else {
                panic!("expected Meet");
            };
            assert_eq!(
                (
                    sender_ip.as_str(),
                    sender_client_port,
                    sender_cluster_port,
                    sender_config_epoch
                ),
                (ip, 6380, 16380, 9)
            );
        }
        assert_eq!(
            parse_endpoint("::1:7000:17000:3").unwrap(),
            ("::1".to_string(), 7000, 17000, 3)
        );
        assert!(parse_endpoint("7000:17000:3").is_err());
    }

    #[test]
    fn ping_with_empty_gossip() {
        let id = generate_node_id();
        let msg = BusMessage::Ping {
            sender_id: id,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 0,
            gossip: vec![],
            slot_claims: vec![],
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: String::new(),
            sender_announced_client_port: 0,
            sender_client_ips: ClientIps::default(),
            sender_shard_id: None,
        };
        let bytes = encode(&msg);
        let (decoded, consumed) = decode(&bytes).unwrap().unwrap();
        assert_eq!(consumed, bytes.len());
        match decoded {
            BusMessage::Ping { gossip, .. } => assert!(gossip.is_empty()),
            other => panic!("expected Ping, got {:?}", other),
        }
    }

    #[test]
    fn ping_with_gossip_entries() {
        let me = generate_node_id();
        let other = generate_node_id();
        let msg = BusMessage::Ping {
            sender_id: me,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 0,
            gossip: vec![GossipEntry {
                hostname: String::new(),
                announced_client_port: 0,
                id: other,
                ip: "10.0.0.2".into(),
                client_port: 6381,
                cluster_port: 16381,
                config_epoch: 0,
                flags: NodeFlags::MASTER,
                master_id: None,
            }],
            slot_claims: vec![],
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: String::new(),
            sender_announced_client_port: 0,
            sender_client_ips: ClientIps::default(),
            sender_shard_id: None,
        };
        let bytes = encode(&msg);
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        match decoded {
            BusMessage::Ping { gossip, .. } => {
                assert_eq!(gossip.len(), 1);
                assert_eq!(gossip[0].id, other);
                assert_eq!(gossip[0].ip, "10.0.0.2");
            }
            other => panic!("expected Ping, got {:?}", other),
        }
    }

    /// An announced client port goes in the flags string too (#110), as
    /// `cport=<port>`: the sender's own, and each gossiped node's. A node
    /// that does not know the token skips it, and reads the flags as before.
    #[test]
    fn announced_client_ports_travel_in_the_flags() {
        let me = generate_node_id();
        let other = generate_node_id();
        let msg = BusMessage::Ping {
            sender_id: me,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 3,
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: "a.example".into(),
            sender_announced_client_port: 30001,
            sender_client_ips: ClientIps::default(),
            sender_shard_id: None,
            gossip: vec![GossipEntry {
                id: other,
                ip: "10.0.0.2".into(),
                client_port: 6380,
                cluster_port: 16380,
                config_epoch: 2,
                flags: NodeFlags::REPLICA,
                master_id: Some(me),
                hostname: String::new(),
                announced_client_port: 30002,
            }],
            slot_claims: vec![],
        };
        let (decoded, _) = decode(&encode(&msg)).unwrap().unwrap();
        match decoded {
            BusMessage::Ping {
                sender_hostname,
                sender_announced_client_port,
                sender_flags,
                gossip,
                ..
            } => {
                assert_eq!(sender_hostname, "a.example");
                assert_eq!(sender_announced_client_port, 30001);
                assert_eq!(sender_flags, NodeFlags::MASTER);
                assert_eq!(gossip[0].announced_client_port, 30002);
                assert_eq!(gossip[0].flags, NodeFlags::REPLICA);
            }
            other => panic!("expected Ping, got {:?}", other),
        }
        // What an older node's parser makes of it: the flags, and nothing else.
        assert_eq!(
            parse_flags("master,host=a.example,cport=30001"),
            NodeFlags::MASTER
        );
        assert_eq!(cport_of("master,host=a.example,cport=30001"), 30001);
        assert_eq!(cport_of("master,host=a.example"), 0);
        assert_eq!(cport_of("master,cport=nonsense"), 0);
    }

    /// A node's client addresses go in its own flags string too (#847), as
    /// `cip4=<address>` and `cip6=<address>`, and not in its gossip of other
    /// nodes. An IPv6 address keeps its colons (the string is split on
    /// commas). One that is not an address of its family is dropped, as
    /// Valkey drops it. A node of an earlier version skips both tokens.
    #[test]
    fn client_addresses_travel_in_the_flags() {
        let me = generate_node_id();
        let other = generate_node_id();
        let ips = |v4: &str, v6: &str| ClientIps {
            v4: v4.into(),
            v6: v6.into(),
        };
        let msg = BusMessage::Pong {
            sender_id: me,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 3,
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: "a.example".into(),
            sender_announced_client_port: 30001,
            sender_client_ips: ips("203.0.113.7", "2001:db8::7"),
            sender_shard_id: Some(me),
            gossip: vec![GossipEntry {
                id: other,
                ip: "10.0.0.2".into(),
                client_port: 6380,
                cluster_port: 16380,
                config_epoch: 2,
                flags: NodeFlags::REPLICA,
                master_id: Some(me),
                hostname: String::new(),
                announced_client_port: 0,
            }],
            slot_claims: vec![],
            held_as_owner: None,
        };
        let (decoded, _) = decode(&encode(&msg)).unwrap().unwrap();
        match decoded {
            BusMessage::Pong {
                sender_hostname,
                sender_announced_client_port,
                sender_client_ips,
                sender_shard_id,
                sender_flags,
                gossip,
                ..
            } => {
                assert_eq!(sender_client_ips, ips("203.0.113.7", "2001:db8::7"));
                assert_eq!(sender_hostname, "a.example");
                assert_eq!(sender_announced_client_port, 30001);
                assert_eq!(sender_shard_id, Some(me));
                assert_eq!(sender_flags, NodeFlags::MASTER);
                assert_eq!(gossip[0].flags, NodeFlags::REPLICA);
            }
            other => panic!("expected Pong, got {:?}", other),
        }
        let flags = "master,host=a.example,cip4=203.0.113.7,cip6=2001:db8::7";
        // What an older node's parser makes of it: the flags, and its hostname.
        assert_eq!(parse_flags(flags), NodeFlags::MASTER);
        assert_eq!(host_of(flags), "a.example");
        // Of the wrong family, or no address: dropped.
        assert_eq!(
            client_ips_of("master,cip4=2001:db8::7,cip6=10.0.0.1"),
            ClientIps::default()
        );
        assert_eq!(
            client_ips_of("master,cip4=a.example,cip6="),
            ClientIps::default()
        );
        assert_eq!(client_ips_of("master"), ClientIps::default());
    }

    /// The sender's shard id goes in its flags string, as `shard=<id>`
    /// (#563): a node of an earlier version skips the token, and one sent
    /// by such a node has none.
    #[test]
    fn shard_ids_travel_in_the_flags() {
        let me = generate_node_id();
        let shard = generate_node_id();
        let pong = |sender_shard_id| BusMessage::Pong {
            sender_id: me,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 3,
            sender_flags: NodeFlags::REPLICA,
            sender_master_id: Some(generate_node_id()),
            sender_hostname: "a.example".into(),
            sender_announced_client_port: 30001,
            sender_client_ips: ClientIps::default(),
            sender_shard_id,
            gossip: vec![],
            slot_claims: vec![],
            held_as_owner: None,
        };
        for said in [Some(shard), None] {
            let (decoded, _) = decode(&encode(&pong(said))).unwrap().unwrap();
            match decoded {
                BusMessage::Pong {
                    sender_shard_id,
                    sender_flags,
                    sender_hostname,
                    sender_announced_client_port,
                    ..
                } => {
                    assert_eq!(sender_shard_id, said);
                    assert_eq!(sender_flags, NodeFlags::REPLICA);
                    assert_eq!(sender_hostname, "a.example");
                    assert_eq!(sender_announced_client_port, 30001);
                }
                other => panic!("expected Pong, got {:?}", other),
            }
        }
        // What an older node's parser makes of it: the flags, and nothing else.
        let flags = format!("slave,host=a.example,shard={}", node_id_str(&shard));
        assert_eq!(parse_flags(&flags), NodeFlags::REPLICA);
        assert_eq!(host_of(&flags), "a.example");
        assert_eq!(shard_of(&flags), Some(shard));
        assert_eq!(shard_of("master,shard=nonsense"), None);
    }

    /// Hostnames go in the flags strings, where a node that does not know
    /// them finds only a token it skips; and a field added after the ones a
    /// node knows does not make it drop the message.
    #[test]
    fn hostnames_travel_where_older_nodes_ignore_them() {
        let me = generate_node_id();
        let other = generate_node_id();
        let msg = BusMessage::Pong {
            sender_id: me,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 3,
            gossip: vec![GossipEntry {
                id: other,
                ip: "10.0.0.2".into(),
                client_port: 6381,
                cluster_port: 16381,
                config_epoch: 0,
                flags: NodeFlags::REPLICA,
                master_id: Some(me),
                hostname: "shard-1b.db.example".into(),
                announced_client_port: 0,
            }],
            slot_claims: vec![],
            held_as_owner: None,
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: "shard-1a.db.example".into(),
            sender_announced_client_port: 0,
            sender_client_ips: ClientIps::default(),
            sender_shard_id: None,
        };
        let bytes = encode(&msg);
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        let BusMessage::Pong {
            sender_hostname,
            sender_flags,
            gossip,
            ..
        } = decoded
        else {
            panic!("expected Pong");
        };
        assert_eq!(sender_hostname, "shard-1a.db.example");
        assert_eq!(sender_flags, NodeFlags::MASTER);
        assert_eq!(gossip[0].hostname, "shard-1b.db.example");
        assert_eq!(gossip[0].flags, NodeFlags::REPLICA);
        // What a node without hostnames makes of those flags.
        assert_eq!(
            parse_flags("master,host=shard-1a.db.example"),
            NodeFlags::MASTER
        );

        // One more field at the end, as a later version might send. The
        // parser hands nested arrays (gossip, claims) back raw.
        let (parts, _) = parse_resp_array(&bytes).unwrap().unwrap();
        let mut longer = format!("*{}\r\n", parts.len() + 1).into_bytes();
        for (i, part) in parts.iter().enumerate() {
            if i == 5 || i == 6 {
                longer.extend_from_slice(part);
            } else {
                longer.extend_from_slice(&resp_bulk(part));
            }
        }
        longer.extend_from_slice(&resp_bulk(b"later"));
        assert!(matches!(
            decode(&longer),
            Ok(Some((BusMessage::Pong { .. }, _)))
        ));
    }

    fn report_pong(held_as_owner: Option<OwnerReport>) -> BusMessage {
        let me = generate_node_id();
        BusMessage::Pong {
            sender_id: me,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 3,
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: String::new(),
            sender_announced_client_port: 0,
            sender_client_ips: ClientIps::default(),
            sender_shard_id: Some(me),
            gossip: vec![],
            slot_claims: vec![SlotClaim {
                start: 0,
                end: 99,
                epoch: 3,
            }],
            held_as_owner,
        }
    }

    /// A PONG of seven fields, as `report_pong(None)` encodes it, with
    /// `eighth` (raw RESP) as its eighth field.
    fn pong_with_eighth(eighth: &[u8]) -> Vec<u8> {
        let bytes = encode(&report_pong(None));
        let (parts, _) = parse_resp_array(&bytes).unwrap().unwrap();
        assert_eq!(parts.len(), 7);
        let mut out = format!("*{}\r\n", parts.len() + 1).into_bytes();
        for (i, part) in parts.iter().enumerate() {
            if i == 5 || i == 6 {
                out.extend_from_slice(part);
            } else {
                out.extend_from_slice(&resp_bulk(part));
            }
        }
        out.extend_from_slice(eighth);
        out
    }

    fn decoded_report(bytes: &[u8]) -> Option<OwnerReport> {
        let (decoded, _) = decode(bytes).unwrap().unwrap();
        let BusMessage::Pong { held_as_owner, .. } = decoded else {
            panic!("expected Pong");
        };
        held_as_owner
    }

    /// The slots a PONG's sender holds its addressee as the owner of, and
    /// how many masters own slots in its view, travel as an eighth field,
    /// only when there are some: a PONG without them is the seven fields it
    /// was, and a node that reads seven (an earlier version) reads the rest
    /// of the PONG as before. A field that does not read as a report is
    /// taken for none.
    #[test]
    fn slots_held_as_owner_travel_as_an_eighth_field() {
        let report = OwnerReport {
            masters: 3,
            claims: vec![
                SlotClaim {
                    start: 100,
                    end: 199,
                    epoch: 7,
                },
                SlotClaim {
                    start: 300,
                    end: 300,
                    epoch: 7,
                },
            ],
        };
        let bytes = encode(&report_pong(Some(report.clone())));
        let (parts, _) = parse_resp_array(&bytes).unwrap().unwrap();
        assert_eq!(parts.len(), 8);
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        let BusMessage::Pong {
            held_as_owner,
            slot_claims,
            ..
        } = decoded
        else {
            panic!("expected Pong");
        };
        assert_eq!(held_as_owner, Some(report));
        assert_eq!(slot_claims.len(), 1);

        let bytes = encode(&report_pong(None));
        let (parts, _) = parse_resp_array(&bytes).unwrap().unwrap();
        assert_eq!(parts.len(), 7);
        assert_eq!(decoded_report(&bytes), None);

        // An eighth field that is not a report: none.
        assert_eq!(
            decoded_report(&pong_with_eighth(&resp_bulk(b"later"))),
            None
        );
    }

    /// A report is taken in only as it can be: one that has no range, more
    /// ranges than there are slots, a range reversed or past the last slot,
    /// or a count of masters of 0 or above the number of slots, is taken for
    /// none, and the rest of the PONG is read as usual.
    #[test]
    fn a_report_out_of_bounds_is_taken_for_none() {
        let field = |masters: &str, ranges: &[(u32, u32)]| {
            let claims: Vec<Vec<u8>> = ranges
                .iter()
                .map(|(s, e)| {
                    resp_array(vec![
                        resp_bulk_str(&s.to_string()),
                        resp_bulk_str(&e.to_string()),
                        resp_bulk_str("7"),
                    ])
                })
                .collect();
            resp_array(vec![resp_bulk_str(masters), resp_array(claims)])
        };
        let good = decoded_report(&pong_with_eighth(&field("3", &[(0, 99), (16383, 16383)])));
        assert_eq!(good.map(|r| (r.masters, r.claims.len())), Some((3, 2)));

        let too_many: Vec<(u32, u32)> = (0..=crate::cluster::CLUSTER_SLOTS as u32)
            .map(|i| (i % 16384, i % 16384))
            .collect();
        for (masters, ranges) in [
            ("3", vec![]),
            ("3", too_many),
            ("3", vec![(10, 9)]),
            ("3", vec![(0, 16384)]),
            ("3", vec![(16384, 16384)]),
            ("3", vec![(0, 70000)]),
            ("0", vec![(0, 99)]),
            ("16385", vec![(0, 99)]),
            ("18446744073709551616", vec![(0, 99)]),
            ("-1", vec![(0, 99)]),
            ("x", vec![(0, 99)]),
        ] {
            let bytes = pong_with_eighth(&field(masters, &ranges));
            assert_eq!(
                decoded_report(&bytes),
                None,
                "{masters} masters, {} ranges",
                ranges.len()
            );
        }
        // Not a pair, or the claims not an array.
        let one = resp_array(vec![resp_bulk_str("3")]);
        let flat = resp_array(vec![resp_bulk_str("3"), resp_bulk_str("0")]);
        for eighth in [one, flat] {
            assert_eq!(decoded_report(&pong_with_eighth(&eighth)), None);
        }
    }

    #[test]
    fn partial_buffer_returns_none() {
        let msg = BusMessage::Meet {
            sender_id: generate_node_id(),
            sender_ip: "127.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 0,
        };
        let bytes = encode(&msg);
        // Truncated buffer: should return None (need more data), not Err.
        for cut in 0..bytes.len() {
            assert!(
                decode(&bytes[..cut]).unwrap().is_none(),
                "cut={cut} should be incomplete",
            );
        }
        // Full buffer: should decode.
        assert!(decode(&bytes).unwrap().is_some());
    }

    #[test]
    fn ping_with_multiple_gossip_entries() {
        let me = generate_node_id();
        let other1 = generate_node_id();
        let other2 = generate_node_id();
        let other3 = generate_node_id();
        let msg = BusMessage::Ping {
            sender_id: me,
            sender_ip: "10.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 0,
            gossip: vec![
                GossipEntry {
                    hostname: String::new(),
                    announced_client_port: 0,
                    id: other1,
                    ip: "10.0.0.2".into(),
                    client_port: 6381,
                    cluster_port: 16381,
                    config_epoch: 1,
                    flags: NodeFlags::MASTER,
                    master_id: None,
                },
                GossipEntry {
                    hostname: String::new(),
                    announced_client_port: 0,
                    id: other2,
                    ip: "10.0.0.3".into(),
                    client_port: 6382,
                    cluster_port: 16382,
                    config_epoch: 2,
                    flags: NodeFlags::REPLICA,
                    master_id: Some(other1),
                },
                GossipEntry {
                    hostname: String::new(),
                    announced_client_port: 0,
                    id: other3,
                    ip: "10.0.0.4".into(),
                    client_port: 6383,
                    cluster_port: 16383,
                    config_epoch: 3,
                    flags: NodeFlags::MASTER | NodeFlags::PFAIL,
                    master_id: None,
                },
            ],
            slot_claims: vec![],
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: String::new(),
            sender_announced_client_port: 0,
            sender_client_ips: ClientIps::default(),
            sender_shard_id: None,
        };
        let bytes = encode(&msg);
        let (decoded, consumed) = decode(&bytes).unwrap().unwrap();
        assert_eq!(consumed, bytes.len(), "must consume entire buffer");
        match decoded {
            BusMessage::Ping {
                gossip, sender_id, ..
            } => {
                assert_eq!(sender_id, me);
                assert_eq!(gossip.len(), 3);
                assert_eq!(gossip[0].id, other1);
                assert_eq!(gossip[0].config_epoch, 1);
                assert!(gossip[0].flags.contains(NodeFlags::MASTER));
                assert_eq!(gossip[1].id, other2);
                assert_eq!(gossip[1].master_id, Some(other1));
                assert!(gossip[1].flags.contains(NodeFlags::REPLICA));
                assert_eq!(gossip[2].id, other3);
                assert!(gossip[2].flags.contains(NodeFlags::PFAIL));
            }
            other => panic!("expected Ping, got {:?}", other),
        }
    }

    #[test]
    fn ping_with_slot_claims_round_trip() {
        let me = generate_node_id();
        let msg = BusMessage::Ping {
            sender_id: me,
            sender_ip: "127.0.0.1".into(),
            sender_client_port: 6380,
            sender_cluster_port: 16380,
            sender_config_epoch: 7,
            gossip: vec![],
            slot_claims: vec![
                SlotClaim {
                    start: 0,
                    end: 8191,
                    epoch: 7,
                },
                SlotClaim {
                    start: 9000,
                    end: 9000,
                    epoch: 7,
                },
            ],
            sender_flags: NodeFlags::MASTER,
            sender_master_id: None,
            sender_hostname: String::new(),
            sender_announced_client_port: 0,
            sender_client_ips: ClientIps::default(),
            sender_shard_id: None,
        };
        let bytes = encode(&msg);
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        match decoded {
            BusMessage::Ping { slot_claims, .. } => {
                assert_eq!(slot_claims.len(), 2);
                assert_eq!(slot_claims[0].start, 0);
                assert_eq!(slot_claims[0].end, 8191);
                assert_eq!(slot_claims[0].epoch, 7);
                assert_eq!(slot_claims[1].start, 9000);
                assert_eq!(slot_claims[1].end, 9000);
            }
            other => panic!("expected Ping, got {:?}", other),
        }
    }
    #[test]
    fn failover_auth_request_round_trip() {
        let me = generate_node_id();
        let master = generate_node_id();
        let msg = BusMessage::FailoverAuthRequest {
            sender_id: me,
            sender_ip: "127.0.0.1".into(),
            sender_client_port: 6390,
            sender_cluster_port: 16390,
            request_epoch: 7,
            master_id: master,
            force: false,
            claims: None,
            claims_unreadable: false,
        };
        let bytes = encode(&msg);
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        match decoded {
            BusMessage::FailoverAuthRequest {
                sender_id,
                request_epoch,
                master_id: m,
                force,
                ..
            } => {
                assert_eq!(sender_id, me);
                assert_eq!(request_epoch, 7);
                assert_eq!(m, master);
                assert!(!force);
            }
            other => panic!("expected FailoverAuthRequest, got {:?}", other),
        }
    }

    /// A manual failover's request without claims, as it is sent to a voter
    /// that does not say it reads them, keeps the five fields with `force`
    /// that 1.2 reads. With them (#742), they follow `force` in a sixth.
    #[test]
    fn forced_auth_request_round_trip() {
        let forced = |claims: Option<Vec<SlotClaim>>| BusMessage::FailoverAuthRequest {
            sender_id: generate_node_id(),
            sender_ip: "127.0.0.1".into(),
            sender_client_port: 6390,
            sender_cluster_port: 16390,
            request_epoch: 9,
            master_id: generate_node_id(),
            force: true,
            claims,
            claims_unreadable: false,
        };
        let bytes = encode(&forced(None));
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        assert!(matches!(
            decoded,
            BusMessage::FailoverAuthRequest {
                force: true,
                request_epoch: 9,
                claims: None,
                claims_unreadable: false,
                ..
            }
        ));
        let (parts, _) = parse_resp_array(&bytes).unwrap().unwrap();
        assert_eq!(parts.len(), 5);
        assert_eq!(parts[4], b"force");

        let bytes = encode(&forced(Some(vec![SlotClaim {
            start: 0,
            end: 1,
            epoch: 1,
        }])));
        match decode(&bytes).unwrap().unwrap().0 {
            BusMessage::FailoverAuthRequest {
                force: true,
                claims: Some(got),
                claims_unreadable: false,
                ..
            } => assert_eq!(
                got,
                vec![SlotClaim {
                    start: 0,
                    end: 1,
                    epoch: 1
                }]
            ),
            other => panic!("expected a forced request with claims, got {other:?}"),
        }
        let (parts, _) = parse_resp_array(&bytes).unwrap().unwrap();
        assert_eq!(parts.len(), 6);
        assert_eq!(parts[4], b"force");
    }

    /// A request whose claims field does not read as valid claims is marked
    /// so, and its vote refused (`listener`), rather than read as a request
    /// without claims and decided with no check (#742). The same for
    /// the sixth field of a manual failover. Six fields without `force` is
    /// no request.
    #[test]
    fn unreadable_claims_are_marked_not_dropped() {
        let raw = |fields: &[&[u8]]| {
            resp_array(
                fields
                    .iter()
                    .map(|f| {
                        if f.first() == Some(&b'*') {
                            f.to_vec()
                        } else {
                            resp_bulk(f)
                        }
                    })
                    .collect(),
            )
        };
        let id = generate_node_id();
        let master = generate_node_id();
        let claim = |s: &str, e: &str| {
            resp_array(vec![resp_array(vec![
                resp_bulk_str(s),
                resp_bulk_str(e),
                resp_bulk_str("3"),
            ])])
        };
        let reversed = claim("10", "5");
        let past_end = claim("0", "16384");
        let not_number = claim("x", "5");
        let good = claim("0", "5");
        let unreadable = |msg: Vec<u8>| match decode(&msg).unwrap().unwrap().0 {
            BusMessage::FailoverAuthRequest {
                claims,
                claims_unreadable,
                ..
            } => claims.is_none() && claims_unreadable,
            other => panic!("{other:?}"),
        };
        let head: [&[u8]; 4] = [
            b"FAILOVER_AUTH_REQUEST",
            &id,
            b"127.0.0.1:6390:16390:9",
            &master,
        ];
        for bad in [&reversed, &past_end, &not_number] {
            let mut five = head.to_vec();
            five.push(bad);
            assert!(unreadable(raw(&five)));
            let mut six = head.to_vec();
            six.push(b"force");
            six.push(bad);
            assert!(unreadable(raw(&six)));
        }
        let mut text = head.to_vec();
        text.push(b"claims");
        assert!(unreadable(raw(&text)));
        let mut six = head.to_vec();
        six.push(b"force");
        six.push(&good);
        assert!(!unreadable(raw(&six)));
        let mut wrong = head.to_vec();
        wrong.push(&good);
        wrong.push(&good);
        assert!(decode(&raw(&wrong)).is_err());
    }

    /// An `UPDATE` round-trips; an entry that is not one, or has no valid
    /// claims, is left out (#742).
    #[test]
    fn update_round_trip_leaves_bad_entries_out() {
        let owner = OwnerUpdate {
            id: generate_node_id(),
            ip: "10.0.0.2".into(),
            client_port: 7001,
            cluster_port: 17001,
            config_epoch: 12,
            claims: vec![
                SlotClaim {
                    start: 0,
                    end: 100,
                    epoch: 12,
                },
                SlotClaim {
                    start: 5000,
                    end: 5460,
                    epoch: 12,
                },
            ],
        };
        let sender = generate_node_id();
        let bytes = encode(&BusMessage::Update {
            sender_id: sender,
            owners: vec![owner.clone()],
        });
        match decode(&bytes).unwrap().unwrap().0 {
            BusMessage::Update { sender_id, owners } => {
                assert_eq!(sender_id, sender);
                assert_eq!(owners, vec![owner.clone()]);
            }
            other => panic!("{other:?}"),
        }
        let mut no_claims = owner.clone();
        no_claims.claims.clear();
        let mut reversed = owner.clone();
        reversed.claims[0].start = 200;
        let bytes = encode(&BusMessage::Update {
            sender_id: sender,
            owners: vec![no_claims, reversed, owner.clone()],
        });
        match decode(&bytes).unwrap().unwrap().0 {
            BusMessage::Update { owners, .. } => assert_eq!(owners, vec![owner]),
            other => panic!("{other:?}"),
        }
    }

    /// An `UPDATE` that says when the slots it refuses came round-trips,
    /// with the slots whose coming the sender knows and those it takes to
    /// have come at their owner's epoch apart (one field more, or two); one
    /// with neither reads as a plain `UPDATE`.
    #[test]
    fn an_update_with_the_slots_that_came_round_trips() {
        let owner = OwnerUpdate {
            id: generate_node_id(),
            ip: "10.0.0.2".into(),
            client_port: 7001,
            cluster_port: 17001,
            config_epoch: 12,
            claims: vec![SlotClaim {
                start: 0,
                end: 100,
                epoch: 12,
            }],
        };
        let sender = generate_node_id();
        let claim = |start, end, epoch| SlotClaim { start, end, epoch };
        for (moved, fallback) in [
            (vec![claim(0, 10, 9)], vec![]),
            (vec![claim(0, 10, 9)], vec![claim(20, 30, 7)]),
            (vec![], vec![claim(20, 30, 7)]),
        ] {
            let bytes = encode(&BusMessage::UpdateMoved {
                sender_id: sender,
                owners: vec![owner.clone()],
                moved: moved.clone(),
                fallback: fallback.clone(),
            });
            match decode(&bytes).unwrap().unwrap().0 {
                BusMessage::UpdateMoved {
                    sender_id,
                    owners,
                    moved: m,
                    fallback: f,
                } => {
                    assert_eq!(sender_id, sender);
                    assert_eq!(owners, vec![owner.clone()]);
                    assert_eq!((m, f), (moved, fallback));
                }
                other => panic!("{other:?}"),
            }
        }
        let bytes = encode(&BusMessage::UpdateMoved {
            sender_id: sender,
            owners: vec![owner.clone()],
            moved: vec![],
            fallback: vec![],
        });
        assert!(matches!(
            decode(&bytes).unwrap().unwrap().0,
            BusMessage::Update { .. }
        ));
    }

    /// The `vote-claims` token travels in a PING's flags and is skipped by
    /// the parsers an earlier version has for the rest of the string, as
    /// `host=` is (#742).
    #[test]
    fn the_tokens_of_a_start_travel() {
        for (flag, token) in SLOTS_TOKENS {
            let s = format_flags(NodeFlags::MASTER | flag);
            assert_eq!(s, format!("master,{token}"));
            assert_eq!(parse_flags(&s), NodeFlags::MASTER | flag);
        }
    }

    #[test]
    fn the_vote_claims_token_travels_and_is_skipped() {
        let s = flags_with_host(
            NodeFlags::MASTER | NodeFlags::VOTE_CLAIMS,
            "h",
            7000,
            &ClientIps::default(),
        );
        assert_eq!(parse_flags(&s), NodeFlags::MASTER | NodeFlags::VOTE_CLAIMS);
        assert_eq!(host_of(&s), "h");
        assert_eq!(cport_of(&s), 7000);
        assert_eq!(
            parse_flags("master,vote-claims") & !NodeFlags::VOTE_CLAIMS,
            NodeFlags::MASTER
        );
    }

    /// An automatic failover's request carries the candidate's claims in
    /// its fifth field (#524). A node of an earlier version, which takes a
    /// fifth field that is not `force` for an automatic failover and reads
    /// nothing else of it, reads it as it reads the four-field form; a
    /// request without the field, as such a node sends it, decodes with no
    /// claims.
    #[test]
    fn auth_request_claims_round_trip_and_read_as_before() {
        let claims = vec![
            SlotClaim {
                start: 0,
                end: 100,
                epoch: 4,
            },
            SlotClaim {
                start: 7000,
                end: 7000,
                epoch: 4,
            },
        ];
        let msg = BusMessage::FailoverAuthRequest {
            sender_id: generate_node_id(),
            sender_ip: "127.0.0.1".into(),
            sender_client_port: 6390,
            sender_cluster_port: 16390,
            request_epoch: 11,
            master_id: generate_node_id(),
            force: false,
            claims: Some(claims),
            claims_unreadable: false,
        };
        let bytes = encode(&msg);
        match decode(&bytes).unwrap().unwrap().0 {
            BusMessage::FailoverAuthRequest {
                force: false,
                request_epoch: 11,
                claims: Some(got),
                ..
            } => {
                let got: Vec<(u16, u16, u64)> =
                    got.iter().map(|c| (c.start, c.end, c.epoch)).collect();
                assert_eq!(got, vec![(0, 100, 4), (7000, 7000, 4)]);
            }
            other => panic!("expected FailoverAuthRequest with claims, got {other:?}"),
        }
        // What a 1.2 node checks of it: four or five fields, the fifth not
        // `force`.
        let (parts, _) = parse_resp_array(&bytes).unwrap().unwrap();
        assert_eq!(parts.len(), 5);
        assert_ne!(parts[4].as_slice(), b"force");

        let without = BusMessage::FailoverAuthRequest {
            sender_id: generate_node_id(),
            sender_ip: "127.0.0.1".into(),
            sender_client_port: 6390,
            sender_cluster_port: 16390,
            request_epoch: 12,
            master_id: generate_node_id(),
            force: false,
            claims: None,
            claims_unreadable: false,
        };
        let bytes = encode(&without);
        assert_eq!(parse_resp_array(&bytes).unwrap().unwrap().0.len(), 4);
        assert!(matches!(
            decode(&bytes).unwrap().unwrap().0,
            BusMessage::FailoverAuthRequest {
                force: false,
                claims: None,
                ..
            }
        ));
    }

    #[test]
    fn fail_round_trip() {
        let (me, dead) = (generate_node_id(), generate_node_id());
        let msg = BusMessage::Fail {
            sender_id: me,
            failed_id: dead,
        };
        let (decoded, consumed) = decode(&encode(&msg)).unwrap().unwrap();
        assert_eq!(consumed, encode(&msg).len());
        assert!(matches!(
            decoded,
            BusMessage::Fail { sender_id, failed_id } if sender_id == me && failed_id == dead
        ));
    }

    /// Channels and payloads are arbitrary bytes, CRLF included.
    #[test]
    fn publish_round_trip_is_binary_safe() {
        let msg = BusMessage::Publish {
            sender_id: generate_node_id(),
            channel: b"news\r\n.\x00x".to_vec(),
            payload: vec![0, 1, 2, b'\r', b'\n', 255],
            sharded: true,
        };
        let (decoded, _) = decode(&encode(&msg)).unwrap().unwrap();
        match decoded {
            BusMessage::Publish {
                channel,
                payload,
                sharded,
                ..
            } => {
                assert_eq!(channel, b"news\r\n.\x00x");
                assert_eq!(payload, vec![0, 1, 2, b'\r', b'\n', 255]);
                assert!(sharded);
            }
            other => panic!("expected Publish, got {:?}", other),
        }
    }

    #[test]
    fn manual_failover_handshake_round_trip() {
        let me = generate_node_id();
        let (decoded, _) = decode(&encode(&BusMessage::MfStart { sender_id: me }))
            .unwrap()
            .unwrap();
        assert!(matches!(decoded, BusMessage::MfStart { sender_id } if sender_id == me));

        let ack = BusMessage::MfAck {
            sender_id: me,
            target_offset: 123_456,
        };
        let (decoded, _) = decode(&encode(&ack)).unwrap().unwrap();
        assert!(matches!(
            decoded,
            BusMessage::MfAck {
                target_offset: 123_456,
                ..
            }
        ));
    }

    // ── Hostile input ────────────────────────────────────────────────────
    //
    // The bus port has no authentication. None of these may panic, allocate
    // by the attacker's say-so, or recurse without bound.

    #[test]
    fn an_absurd_element_count_is_rejected_not_allocated() {
        assert!(decode(b"*4000000000\r\n").is_err());
        assert!(decode(b"*18446744073709551615\r\n").is_err());
    }

    #[test]
    fn an_absurd_bulk_length_is_rejected_without_overflow() {
        assert!(decode(b"*1\r\n$18446744073709551615\r\nx").is_err());
        assert!(decode(b"*1\r\n$99999999999\r\nx").is_err());
    }

    #[test]
    fn deep_nesting_is_rejected_without_recursing() {
        let mut bomb = Vec::new();
        for _ in 0..100_000 {
            bomb.extend_from_slice(b"*1\r\n");
        }
        assert!(decode(&bomb).is_err());
    }

    #[test]
    fn garbage_is_an_error_and_never_a_panic() {
        for input in [
            &b"hello\r\n"[..],
            b"*-1\r\n",
            b"*x\r\n",
            b"*1\r\n$-5\r\n",
            b"*1\r\n:5\r\n",
            b"*2\r\n$4\r\nPING\r\n$2\r\nxx\r\n",
            b"*3\r\n$4\r\nMEET\r\n$1\r\nx\r\n$1\r\ny\r\n",
        ] {
            assert!(
                decode(input).is_err(),
                "{:?}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn a_header_line_that_never_ends_trips_the_buffer_limit() {
        assert!(exceeds_buffer_limit(&[b'*'; 100]));
        assert!(exceeds_buffer_limit(&[b'9'; 4096]));
        // A real message's prefix does not.
        let msg = encode(&BusMessage::MfStart {
            sender_id: generate_node_id(),
        });
        assert!(!exceeds_buffer_limit(&msg));
        assert!(!exceeds_buffer_limit(&msg[..10]));
    }

    #[test]
    fn failover_auth_ack_round_trip() {
        let me = generate_node_id();
        let msg = BusMessage::FailoverAuthAck {
            sender_id: me,
            request_epoch: 11,
        };
        let bytes = encode(&msg);
        let (decoded, _) = decode(&bytes).unwrap().unwrap();
        match decoded {
            BusMessage::FailoverAuthAck {
                sender_id,
                request_epoch,
            } => {
                assert_eq!(sender_id, me);
                assert_eq!(request_epoch, 11);
            }
            other => panic!("expected FailoverAuthAck, got {:?}", other),
        }
    }

    #[test]
    fn offset_query_and_answer_round_trip() {
        let me = generate_node_id();
        let ask = BusMessage::OffsetQuery { sender_id: me };
        let (decoded, consumed) = decode(&encode(&ask)).unwrap().unwrap();
        assert_eq!(consumed, encode(&ask).len());
        assert!(matches!(decoded, BusMessage::OffsetQuery { sender_id } if sender_id == me));

        let ack = BusMessage::OffsetAck {
            sender_id: me,
            offset: u64::MAX - 1,
        };
        let (decoded, _) = decode(&encode(&ack)).unwrap().unwrap();
        assert!(matches!(
            decoded,
            BusMessage::OffsetAck { sender_id, offset } if sender_id == me && offset == u64::MAX - 1
        ));
    }
}
