// src/cluster/start_check.rs
//
// What a master does with its slots right after it starts: nothing, until it
// knows that they are still its own.
//
// A master that was down may have been replaced, and nodes.conf does not say
// so. It hears it from the new owner's first heartbeat. A write it
// acknowledged before that would go when it follows the new owner, and a read
// would answer from a dataset others have written past. So a node that starts
// as the owner of slots serves none of them (`CLUSTERDOWN`,
// `cluster_state:fail`), sends its dataset to no replica, hands no slots over
// and takes none, and asks: it sends every node it knows a PING as the bus
// starts, and again until each has answered. A node it hears of meanwhile is
// asked too.
//
// The PING says that it asks (`NodeFlags::ASKS_SLOTS`), and the PONG, made
// after the claims in the PING have been taken in, answers
// (`ClusterState::whose_slots`):
//
// * yes (`SLOTS_YOURS`): every slot this node claims is its own there;
// * no (`SLOTS_NOT_YOURS`): another node owns some, and the gossip names it;
// * in doubt (`SLOTS_IN_DOUBT`): this node is held FAIL and has a replica to
//   take over, the peer has voted for one lately, or is one and stands;
// * nothing: a peer of a version before this one, or one that has started
//   itself since it voted.
//
// The check is over, for good, in one of two ways:
//
// * At once, when every node this one knows has said yes. One that does not
//   answer is left out only if a peer that answered holds it FAIL.
// * Else `PATIENCE` (two seconds, as in Redis) after so many of the masters
//   that own slots have answered that any majority of them includes one: a
//   replica is elected by a majority, and this node, down, was not among the
//   voters. In that time the new owner's claims come, or its name in the
//   gossip of the peers, asked over and over.
//
// In either case it goes on while
//
// * a peer says no, and the owners it names have not been heard to be
//   masters themselves (their claims are taken in with their PONG: if this
//   node owns the slots after that, the peer was behind);
// * a peer is in doubt, or, saying nothing, holds this node FAIL while it
//   has a replica to take over;
// * a peer that does not say yes names as a master, at an epoch its claims
//   win with, a node that was this one's replica, or that it did not know,
//   or that owned nothing and has taken a newer epoch since; or a replica of
//   this node, not saying yes, follows another node: until that node has
//   been heard. This is what peers of earlier versions tell.
//
// With `cluster-require-full-coverage no`, where a node serves its slots
// whether it reaches the others or not, the masters are waited for two node
// timeouts; else for as long as it takes, as the cluster is down without
// them.
//
// The nodes answer each other while they wait themselves, so a cluster that
// starts as a whole is through as soon as its nodes are up.

use crate::cluster::ClusterState;
use crate::cluster::bus::{GossipEntry, SlotClaim, dialer};
use crate::cluster::node::{ClusterNode, NodeFlags, NodeId, node_id_str};
use ahash::{AHashMap, AHashSet};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long this node waits, once enough masters have answered, when not
/// every node has said that its slots are its own.
const PATIENCE: Duration = Duration::from_secs(2);

/// How often the nodes that have not answered are asked: at first, and later.
const ASK_EVERY: Duration = Duration::from_millis(50);
const ASK_EVERY_LATER: Duration = Duration::from_millis(250);

/// How often those that have are asked again, while this node waits for the
/// others (a PONG names a few nodes only, chosen at random), and later.
const ASK_AGAIN: Duration = Duration::from_millis(200);
const ASK_AGAIN_LATER: Duration = Duration::from_secs(1);
const ASK_AGAIN_OFTEN_FOR: Duration = Duration::from_secs(10);

/// How long what a peer answered counts: a few heartbeats. A peer cut off
/// after its answer may since have voted.
const ANSWER_HOLDS: Duration = Duration::from_secs(5);

/// A PING of a peer counts as an answer once this has passed since an
/// earlier one of it: the earlier one's PONG has been taken in by then. For
/// a peer that this node cannot connect to, and that connects to this node.
const PING_AFTER: Duration = Duration::from_secs(1);

/// What a peer says of the slots this node claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Yes,
    No,
    InDoubt,
    Nothing,
}

/// What a peer says in a PING or PONG that bears on this node's slots.
pub(crate) struct Word {
    said: Said,
    /// It says it is a master.
    master: bool,
    /// The master it says it follows.
    follows: Option<NodeId>,
    /// It holds this node FAIL.
    holds_us_failed: bool,
    /// The nodes it holds FAIL.
    failed: Vec<NodeId>,
    /// The masters it names, with their config epochs.
    masters: Vec<(NodeId, u64)>,
    /// The replicas of this node it names.
    replicas: Vec<NodeId>,
    /// The nodes it names as owners of slots this node claims.
    owners: Vec<NodeId>,
}

impl Word {
    pub(crate) fn of(
        me: NodeId,
        flags: NodeFlags,
        master_id: Option<NodeId>,
        gossip: &[GossipEntry],
    ) -> Self {
        let with = |flag: NodeFlags| gossip.iter().filter(move |g| g.flags.contains(flag));
        Self {
            said: if flags.contains(NodeFlags::SLOTS_NOT_YOURS) {
                Said::No
            } else if flags.contains(NodeFlags::SLOTS_IN_DOUBT) {
                Said::InDoubt
            } else if flags.contains(NodeFlags::SLOTS_YOURS) {
                Said::Yes
            } else {
                Said::Nothing
            },
            master: flags.contains(NodeFlags::MASTER),
            follows: master_id.filter(|_| flags.contains(NodeFlags::REPLICA)),
            holds_us_failed: with(NodeFlags::FAIL).any(|g| g.id == me),
            failed: with(NodeFlags::FAIL).map(|g| g.id).collect(),
            masters: with(NodeFlags::MASTER)
                .filter(|g| g.id != me)
                .map(|g| (g.id, g.config_epoch))
                .collect(),
            replicas: gossip
                .iter()
                .filter(|g| g.master_id == Some(me))
                .map(|g| g.id)
                .collect(),
            owners: with(NodeFlags::OWNS_ASKED).map(|g| g.id).collect(),
        }
    }
}

/// The last answer of a peer.
#[derive(Clone)]
struct Answer {
    at: Instant,
    word: Arc<Word>,
}

/// A node that a peer names as a master.
#[derive(Clone, Copy)]
struct Named {
    epoch: u64,
    by: NodeId,
    /// When it was first named at that epoch.
    at: Instant,
}

#[derive(Default)]
struct Heard {
    answers: AHashMap<NodeId, Answer>,
    /// When each peer's first PING came.
    first_ping: AHashMap<NodeId, Instant>,
    /// By peers that do not say yes.
    named: AHashMap<NodeId, Named>,
    /// The nodes any peer has named as replicas of this one.
    replicas: AHashSet<NodeId>,
    /// Since when enough masters have answered.
    enough_since: Option<Instant>,
    /// When the log last said what the check waits for.
    logged: Option<Instant>,
}

/// What this node knew of another when it started.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Known {
    /// A replica of its own.
    Replica,
    /// A master without slots, at this config epoch.
    Empty(u64),
    Other,
}

/// See the top of this file.
pub(crate) struct StartCheck {
    over: AtomicBool,
    /// When the bus started, once the dataset was loaded, and this node
    /// began to ask.
    since: OnceLock<Instant>,
    /// The nodes this one knew when it started.
    known: OnceLock<AHashMap<NodeId, Known>>,
    /// Taken alone.
    heard: parking_lot::Mutex<Heard>,
    /// For the answers to others: this node's last vote to replace each
    /// master, the candidate and the epoch. Nothing is taken under it.
    votes: parking_lot::Mutex<AHashMap<NodeId, (NodeId, u64)>>,
}

impl StartCheck {
    /// `needed`: this node starts as the owner of slots, and knows others.
    pub(crate) fn new(needed: bool) -> Self {
        Self {
            over: AtomicBool::new(!needed),
            since: OnceLock::new(),
            known: OnceLock::new(),
            heard: Default::default(),
            votes: Default::default(),
        }
    }

    /// This node voted for `candidate` to replace `master` at `epoch`.
    pub(crate) fn note_vote(&self, master: NodeId, candidate: NodeId, epoch: u64) {
        self.votes.lock().insert(master, (candidate, epoch));
    }

    #[inline]
    pub(crate) fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }

    /// Ends the check. Returns whether it was going on.
    pub(crate) fn end(&self) -> bool {
        let ended = !self.over.swap(true, Ordering::Relaxed);
        if ended {
            *self.heard.lock() = Heard::default();
        }
        ended
    }

    /// How long ago the bus started.
    fn waited(&self) -> Duration {
        self.since.get().map_or(Duration::ZERO, Instant::elapsed)
    }
}

impl ClusterState {
    /// Whether this node started as the owner of slots and does not know yet
    /// that they are still its own. See the top of this file.
    #[inline]
    pub fn checking_its_slots(&self) -> bool {
        !self.start_check.is_over()
    }

    /// The answer to member `from`, which has just started and asks whether
    /// the slots it claims (`claims`, taken in already) are its own, and the
    /// nodes that own them here if they are not. No flag if this node cannot
    /// tell. See the top of this file.
    pub(crate) fn whose_slots(
        &self,
        from: NodeId,
        claims: &[SlotClaim],
    ) -> (NodeFlags, Vec<NodeId>) {
        let mut owners: Vec<NodeId> = Vec::new();
        let mut unowned = false;
        {
            let slots = self.slots.read();
            for claim in claims {
                let end = (claim.end as usize).min(slots.len() - 1);
                for owner in slots.iter().take(end + 1).skip(claim.start as usize) {
                    match owner {
                        Some(id) if *id == from => {}
                        Some(id) if owners.contains(id) => {}
                        Some(id) => owners.push(*id),
                        None => unowned = true,
                    }
                }
            }
        }
        if !owners.is_empty() {
            return (NodeFlags::SLOTS_NOT_YOURS, owners);
        }
        let me = self.myself();
        let vote = self.start_check.votes.lock().get(&from).copied();
        let (failed, replica_up, i_follow, newest_epoch, vote_settled) = {
            let nodes = self.nodes.read();
            let epoch_of = |id: &NodeId| nodes.get(id).map_or(0, |n| n.config_epoch);
            (
                nodes
                    .get(&from)
                    .is_some_and(|n| n.flags.contains(NodeFlags::FAIL)),
                nodes.values().any(|n| {
                    n.master_id == Some(from)
                        && !n.flags.intersects(NodeFlags::FAIL | NodeFlags::HANDSHAKE)
                }),
                nodes.get(&me).is_some_and(|n| n.master_id == Some(from)),
                nodes.values().map(|n| n.config_epoch).max().unwrap_or(0),
                // The candidate has been heard as the winner, or the master
                // has taken a newer epoch than the vote's since.
                vote.is_some_and(|(candidate, epoch)| {
                    epoch_of(&from) > epoch
                        || (epoch_of(&candidate) >= epoch
                            && nodes
                                .get(&candidate)
                                .is_some_and(|n| n.flags.contains(NodeFlags::MASTER)))
                }),
            )
        };
        let standing = i_follow
            && (self.election_pending.load(Ordering::SeqCst)
                || self.promoting.load(Ordering::SeqCst)
                || self.election.lock().is_some());
        // The winner of an election this node voted in is heard of within
        // that time.
        let window = self.vote_withholds_reports();
        let voted = self
            .last_vote_for
            .lock()
            .get(&from)
            .is_some_and(|at| at.elapsed() < window);
        if (failed && replica_up) || standing || (voted && !vote_settled) {
            return (NodeFlags::SLOTS_IN_DOUBT, owners);
        }
        // Which master it voted to replace, a node knows since it started
        // only. The epoch of the vote is saved: that of an election whose
        // winner it has not heard of may be about this master.
        let forgot = self.start_check.waited() < window
            && self.last_vote_epoch.load(Ordering::SeqCst) > newest_epoch;
        if unowned || forgot {
            return (NodeFlags::empty(), owners);
        }
        (NodeFlags::SLOTS_YOURS, owners)
    }

    /// Note the nodes this one knows, as it begins to ask.
    fn note_known_at_start(&self) {
        let me = self.myself();
        let nodes: Vec<ClusterNode> = self.nodes.read().values().cloned().collect();
        let owners: AHashSet<NodeId> = self.slots.read().iter().flatten().copied().collect();
        let known = nodes
            .iter()
            .map(|n| {
                let known = if n.master_id == Some(me) {
                    Known::Replica
                } else if n.flags.contains(NodeFlags::MASTER) && !owners.contains(&n.id) {
                    Known::Empty(n.config_epoch)
                } else {
                    Known::Other
                };
                (n.id, known)
            })
            .collect();
        let _ = self.start_check.known.set(known);
    }

    /// Take in what member `from` said in a PONG, or in a PING of its own,
    /// after the rest of the message has been taken in.
    pub(crate) fn note_word_at_start(&self, from: NodeId, pong: bool, word: Word) {
        if self.start_check.is_over() {
            return;
        }
        let now = Instant::now();
        {
            let mut heard = self.start_check.heard.lock();
            heard.replicas.extend(&word.replicas);
            if word.said != Said::Yes {
                for &(id, epoch) in &word.masters {
                    let new = Named {
                        epoch,
                        by: from,
                        at: now,
                    };
                    let named = heard.named.entry(id).or_insert(new);
                    if named.epoch < epoch {
                        *named = new;
                    }
                }
            }
            let answers = pong || {
                let first = *heard.first_ping.entry(from).or_insert(now);
                self.start_check.waited() >= PATIENCE
                    && now.duration_since(first) >= PING_AFTER
                    && heard
                        .answers
                        .get(&from)
                        .is_none_or(|a| now.duration_since(a.at) > ANSWER_HOLDS)
            };
            if answers {
                let word = Arc::new(word);
                heard.answers.insert(from, Answer { at: now, word });
            }
        }
        self.look_at_start_check();
    }

    /// End the check if this node knows by now that its slots are its own,
    /// or has none.
    pub(crate) fn look_at_start_check(&self) {
        if self.start_check.is_over() {
            return;
        }
        match self.knows_its_slots() {
            Ok(how) => {
                if self.start_check.end() {
                    log_info!(
                        "Cluster: The check of this node's slots after its start is over after \
                         {} ms: {how}",
                        self.start_check.waited().as_millis()
                    );
                    self.refresh_state();
                }
            }
            Err(why) => {
                if self.start_check.waited() < PATIENCE {
                    return;
                }
                {
                    let mut heard = self.start_check.heard.lock();
                    if heard
                        .logged
                        .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
                    {
                        return;
                    }
                    heard.logged = Some(Instant::now());
                }
                log_warn!(
                    "Cluster: This node does not know yet whether its slots are still its own \
                     after its start, and serves none of them (CLUSTERDOWN): {why}"
                );
            }
        }
    }

    /// `Ok` with how, if what the peers answered says that this node's slots
    /// are its own, or it has none; or else what it waits for. See the top
    /// of this file.
    fn knows_its_slots(&self) -> Result<String, String> {
        let me = self.myself();
        let now = Instant::now();
        let (answers, named, named_replicas) = {
            let heard = self.start_check.heard.lock();
            let mut answers = heard.answers.clone();
            answers.retain(|_, a| now.duration_since(a.at) <= ANSWER_HOLDS);
            (answers, heard.named.clone(), heard.replicas.clone())
        };
        let mut owners: AHashSet<NodeId> = AHashSet::new();
        let mut last = None;
        for owner in self.slots.read().iter().flatten() {
            if last != Some(*owner) {
                owners.insert(*owner);
                last = Some(*owner);
            }
        }
        if !owners.contains(&me) {
            return Ok("it owns no slots".into());
        }
        let (my_epoch, others) = {
            let nodes = self.nodes.read();
            let others: Vec<(NodeId, bool)> = nodes
                .values()
                .filter(|n| n.id != me && !n.flags.contains(NodeFlags::HANDSHAKE))
                .map(|n| (n.id, n.master_id == Some(me)))
                .collect();
            (nodes.get(&me).map_or(0, |n| n.config_epoch), others)
        };
        if others.is_empty() {
            return Ok("it knows no other node".into());
        }
        // Held FAIL by a peer that answered, and silent itself. Not one that
        // only this node holds FAIL: it may have been told that before what
        // the node owns.
        let failed: AHashSet<NodeId> = answers
            .values()
            .flat_map(|a| a.word.failed.iter().copied())
            .filter(|id| !answers.contains_key(id))
            .collect();
        let known = self.start_check.known.get();
        let was = |id: &NodeId| known.and_then(|k| k.get(id)).copied();
        let replica_up = others.iter().any(|(id, replica)| {
            (*replica || was(id) == Some(Known::Replica) || named_replicas.contains(id))
                && !failed.contains(id)
        });
        let master_heard = |id: &NodeId| answers.get(id).is_some_and(|a| a.word.master);

        for (from, a) in &answers {
            let from = node_id_str(from);
            match a.word.said {
                Said::No => {
                    if let Some(owner) = a.word.owners.iter().find(|id| !master_heard(id)) {
                        return Err(format!(
                            "{from} says that {} owns slots of its, and that node has not been \
                             heard as a master",
                            node_id_str(owner)
                        ));
                    }
                }
                Said::InDoubt => {
                    return Err(format!(
                        "{from} says that a replica of it may be taking over"
                    ));
                }
                Said::Nothing if a.word.holds_us_failed && replica_up => {
                    return Err(format!(
                        "{from} holds it FAIL, and a replica of it may be taking over"
                    ));
                }
                _ => {}
            }
        }
        for (id, _) in &others {
            let was = was(id);
            if let Some(said) = named.get(id)
                && said.epoch >= my_epoch
                && match was {
                    Some(Known::Replica) | None => true,
                    Some(Known::Empty(epoch)) => said.epoch > epoch,
                    Some(Known::Other) => false,
                }
                && answers.get(id).is_none_or(|a| a.at <= said.at)
            {
                return Err(format!(
                    "{} names {} as a master at config epoch {}, and that node has not been \
                     heard since",
                    node_id_str(&said.by),
                    node_id_str(id),
                    said.epoch
                ));
            }
            if was == Some(Known::Replica)
                && let Some(a) = answers.get(id)
                && a.word.said != Said::Yes
                && let Some(master) = a.word.follows
                && master != me
                && !answers.contains_key(&master)
            {
                return Err(format!(
                    "its replica {} follows {} now, which has not been heard",
                    node_id_str(id),
                    node_id_str(&master)
                ));
            }
        }

        let silent: Vec<NodeId> = others
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| !answers.contains_key(id) && !failed.contains(id))
            .collect();
        let needed = owners.len() - (owners.len() / 2 + 1);
        let answered = answers.keys().filter(|id| owners.contains(*id)).count();
        let enough = answered >= needed;
        if enough && silent.is_empty() && answers.values().all(|a| a.word.said == Said::Yes) {
            return Ok("every other node says that its slots are its own".into());
        }

        let waited = self.start_check.waited();
        let enough_for = {
            let mut heard = self.start_check.heard.lock();
            heard.enough_since = match heard.enough_since {
                _ if !enough => None,
                None if needed == 0 => self.start_check.since.get().copied(),
                since => since.or(Some(now)),
            };
            heard.enough_since.map(|since| now.duration_since(since))
        };
        if enough_for.is_some_and(|e| e >= PATIENCE) {
            return Ok(format!(
                "its slots are its own, as far as the nodes that answered know{}",
                if silent.is_empty() {
                    String::new()
                } else {
                    format!(" ({} did not)", names(&silent))
                }
            ));
        }
        let two_timeouts = Duration::from_millis(self.node_timeout_ms.saturating_mul(2));
        if !self.require_full_coverage.load(Ordering::Relaxed)
            && waited >= two_timeouts.max(PATIENCE)
        {
            return Ok(format!(
                "{answered} of the {needed} other masters it needs answered, and \
                 cluster-require-full-coverage is no: it serves its slots without them"
            ));
        }
        Err(if !enough {
            format!("{answered} of the {needed} other masters it needs have answered")
        } else if silent.is_empty() {
            "not every node can tell, and a new owner, if there is one, is given time to be heard"
                .into()
        } else {
            format!("{} has not answered", names(&silent))
        })
    }

    /// The addresses of the nodes to ask now: those that have not answered,
    /// or not lately, or that may soon answer otherwise.
    fn to_ask_at_start(&self) -> Vec<(String, u16)> {
        let me = self.myself();
        let again = if self.start_check.waited() < ASK_AGAIN_OFTEN_FOR {
            ASK_AGAIN
        } else {
            ASK_AGAIN_LATER
        };
        let answered: AHashSet<NodeId> = self
            .start_check
            .heard
            .lock()
            .answers
            .iter()
            .filter(|(_, a)| {
                let settled =
                    matches!(a.word.said, Said::Yes | Said::Nothing) && !a.word.holds_us_failed;
                a.at.elapsed() < if settled { again } else { ASK_EVERY }
            })
            .map(|(id, _)| *id)
            .collect();
        self.nodes
            .read()
            .values()
            .filter(|n| {
                n.id != me
                    && !n.flags.contains(NodeFlags::HANDSHAKE)
                    && !n.ip.is_empty()
                    && n.cluster_port != 0
                    && !answered.contains(&n.id)
            })
            .map(|n| (n.ip.clone(), n.cluster_port))
            .collect()
    }
}

fn names(ids: &[NodeId]) -> String {
    let mut text: Vec<&str> = ids.iter().take(3).map(node_id_str).collect();
    if ids.len() > text.len() {
        text.push("...");
    }
    text.join(", ")
}

/// Ask the other nodes until the check is over. Spawned as the bus starts;
/// their answers are taken in as any heartbeat's are.
pub(crate) async fn ask_until_over(state: Arc<ClusterState>) {
    crate::cluster::bus::heartbeat::apply_test_bus_control();
    let _ = state.start_check.since.set(Instant::now());
    if state.start_check.is_over() {
        return;
    }
    state.note_known_at_start();
    log_info!(
        "Cluster: This node starts as the owner of slots: it serves them once it knows that no \
         other node has taken them over"
    );
    loop {
        state.look_at_start_check();
        if state.start_check.is_over() {
            return;
        }
        if !crate::cluster::bus::heartbeat::test_bus_muted() {
            for (ip, port) in state.to_ask_at_start() {
                // Not answered, it is asked again: why does not matter.
                tokio::spawn(dialer::send_ping(Arc::clone(&state), ip, port));
            }
        }
        tokio::time::sleep(if state.start_check.waited() < ASK_AGAIN_OFTEN_FOR {
            ASK_EVERY
        } else {
            ASK_EVERY_LATER
        })
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cluster::node::generate_node_id;

    const TIMEOUT_MS: u64 = 2_000;
    /// Longer than any wait of the check.
    const LONG: Duration = Duration::from_secs(10);
    const YES: NodeFlags = NodeFlags::SLOTS_YOURS;
    const NO: NodeFlags = NodeFlags::SLOTS_NOT_YOURS;
    const DOUBT: NodeFlags = NodeFlags::SLOTS_IN_DOUBT;
    /// What a peer of an earlier version says.
    const NOTHING: NodeFlags = NodeFlags::empty();

    /// A node back as the first of some masters, each with one replica.
    struct Back {
        cs: ClusterState,
        masters: Vec<NodeId>,
        /// One for each master, in order.
        replicas: Vec<NodeId>,
    }

    /// One of `masters` masters, which has been asking for `asked`.
    fn back(masters: usize, asked: Duration) -> Back {
        back_with(masters, asked, None)
    }

    /// The same; it knew its replica as a master without slots, at `empty`.
    fn back_with(masters: usize, asked: Duration, empty: Option<u64>) -> Back {
        let mut cs = ClusterState::new_enabled(None, TIMEOUT_MS);
        let me = cs.myself();
        let mut ids = vec![me];
        let mut replicas = Vec::new();
        {
            let mut nodes = cs.nodes.write();
            nodes.get_mut(&me).unwrap().config_epoch = 1;
            for i in 1..masters {
                let id = generate_node_id();
                let mut n = ClusterNode::new(id, "10.0.0.1".into(), 7000 + i as u16, 17000);
                n.flags = NodeFlags::MASTER;
                n.config_epoch = 1 + i as u64;
                nodes.insert(id, n);
                ids.push(id);
            }
            for master in &ids {
                let id = generate_node_id();
                let mut n = ClusterNode::new(id, "10.0.0.2".into(), 7100, 17100);
                n.flags = NodeFlags::REPLICA;
                n.master_id = Some(*master);
                if *master == me
                    && let Some(epoch) = empty
                {
                    n.flags = NodeFlags::MASTER;
                    n.master_id = None;
                    n.config_epoch = epoch;
                }
                nodes.insert(id, n);
                replicas.push(id);
            }
            let mut slots = cs.slots.write();
            for (i, owner) in slots.iter_mut().enumerate() {
                *owner = Some(ids[i * masters / crate::cluster::CLUSTER_SLOTS]);
            }
        }
        cs.start_check = StartCheck::new(true);
        cs.note_known_at_start();
        let since = Instant::now().checked_sub(asked).unwrap();
        cs.start_check.since.set(since).unwrap();
        cs.refresh_state();
        assert!(!cs.is_serving());
        Back {
            cs,
            masters: ids,
            replicas,
        }
    }

    impl Back {
        fn pong(&self, from: NodeId, said: NodeFlags, gossip: &[GossipEntry]) {
            let (flags, master_id) = {
                let nodes = self.cs.nodes.read();
                (nodes[&from].flags, nodes[&from].master_id)
            };
            let word = Word::of(self.cs.myself(), flags | said, master_id, gossip);
            self.cs.note_word_at_start(from, true, word);
        }

        /// Every node but those in `but` answers `said`.
        fn all_but(&self, but: &[NodeId], said: NodeFlags, gossip: &[GossipEntry]) {
            for id in self.masters[1..].iter().chain(&self.replicas) {
                if !but.contains(id) {
                    self.pong(*id, said, gossip);
                }
            }
        }

        fn serves(&self) -> bool {
            self.cs.look_at_start_check();
            self.cs.is_serving()
        }

        /// As if enough masters, if they have answered, had long ago.
        fn long_after(&self) {
            self.cs.look_at_start_check();
            let mut heard = self.cs.start_check.heard.lock();
            if heard.enough_since.is_some() {
                heard.enough_since = Instant::now().checked_sub(LONG);
            }
        }
    }

    fn says(id: NodeId, flags: NodeFlags, epoch: u64, master_id: Option<NodeId>) -> GossipEntry {
        GossipEntry {
            id,
            ip: "10.0.0.3".into(),
            client_port: 7200,
            cluster_port: 17200,
            config_epoch: epoch,
            flags,
            master_id,
            hostname: String::new(),
            announced_client_port: 0,
        }
    }

    #[test]
    fn a_master_serves_at_once_when_every_node_says_yes() {
        let b = back(3, Duration::ZERO);
        let last = b.replicas[2];
        b.all_but(&[last], YES, &[]);
        assert!(!b.serves(), "a replica of another master has not answered");
        b.pong(last, YES, &[]);
        assert!(b.cs.is_serving());
        assert!(!b.cs.checking_its_slots());
    }

    /// One peer of an earlier version, or one that does not answer: two
    /// seconds from when enough masters have answered, however long this
    /// node has been up.
    #[test]
    fn else_it_serves_two_seconds_after_enough_masters_have_answered() {
        for silent in [false, true] {
            let b = back(3, LONG);
            let last = b.replicas[2];
            b.all_but(&[last], YES, &[]);
            if !silent {
                b.pong(last, NOTHING, &[]);
            }
            assert!(!b.serves(), "silent {silent}");
            b.long_after();
            assert!(b.serves(), "silent {silent}");
        }
    }

    /// The masters without which no majority can have voted: 0 of the other
    /// masters in a cluster of 1 or 2, 1 of 3 or 4, 2 of 5 or 6.
    #[test]
    fn enough_masters_are_waited_for_as_long_as_it_takes() {
        for (n, needed) in [(1, 0), (2, 0), (3, 1), (4, 1), (5, 2), (6, 2), (7, 3)] {
            let b = back(n, LONG);
            for i in 0..needed {
                b.long_after();
                assert!(!b.serves(), "{n} masters, {i} answered");
                b.pong(b.masters[1 + i], NOTHING, &[]);
            }
            b.long_after();
            assert!(b.serves(), "{n} masters, {needed} answered");
        }
    }

    #[test]
    fn without_full_coverage_the_masters_are_waited_for_two_node_timeouts() {
        let two = Duration::from_millis(2 * TIMEOUT_MS);
        for (asked, serves) in [(two - Duration::from_secs(1), false), (two, true)] {
            let b = back(3, asked);
            b.cs.set_require_full_coverage(false);
            assert_eq!(b.serves(), serves, "{asked:?}");
        }
    }

    /// A node that a peer holds FAIL is not waited for; one that only this
    /// node holds FAIL is.
    #[test]
    fn a_node_that_is_gone_is_not_waited_for() {
        for told in [false, true] {
            let b = back(3, Duration::ZERO);
            let gone = b.replicas[0];
            b.cs.mark_node_failed(gone);
            let flags = NodeFlags::REPLICA | NodeFlags::FAIL;
            let gossip = [says(gone, flags, 1, Some(b.cs.myself()))];
            b.all_but(&[gone], YES, if told { &gossip } else { &[] });
            assert_eq!(b.serves(), told);
        }
    }

    /// Any node that says that a replica may be taking over, or, of an
    /// earlier version, holds this node FAIL, keeps the check going, however
    /// many others have answered and however long ago.
    #[test]
    fn a_node_in_doubt_keeps_the_check_going() {
        for (said, held) in [(DOUBT, false), (NOTHING, true)] {
            let b = back(3, LONG);
            let me = b.cs.myself();
            let gossip = [says(me, NodeFlags::MASTER | NodeFlags::FAIL, 1, None)];
            let other = b.replicas[2];
            b.pong(other, said, if held { &gossip } else { &[] });
            b.all_but(&[other], YES, &[]);
            b.long_after();
            assert!(!b.serves(), "{said:?}");
            b.pong(other, YES, &[]);
            assert!(b.serves(), "{said:?}");
        }
        // So it does if this node knew of no replica, and a peer names one.
        let b = back_with(3, LONG, Some(0));
        let me = b.cs.myself();
        let held = NodeFlags::MASTER | NodeFlags::FAIL;
        let its = says(b.replicas[0], NodeFlags::REPLICA, 1, Some(me));
        b.pong(b.masters[1], NOTHING, &[says(me, held, 1, None), its]);
        b.long_after();
        assert!(!b.serves());
        // No replica is there to take over: the verdict changes nothing.
        let b = back(3, LONG);
        let me = b.cs.myself();
        let gone = NodeFlags::REPLICA | NodeFlags::FAIL;
        let gossip = [
            says(me, NodeFlags::MASTER | NodeFlags::FAIL, 1, None),
            says(b.replicas[0], gone, 1, Some(me)),
        ];
        b.all_but(&[b.replicas[0]], NOTHING, &gossip);
        b.long_after();
        assert!(b.serves());
    }

    /// A peer says that another node owns the slots: nothing ends the check
    /// until that node has been heard as a master, whatever the setting.
    #[test]
    fn a_new_owner_is_waited_for_until_it_is_heard() {
        let b = back(3, LONG);
        b.cs.set_require_full_coverage(false);
        let (owner, told_by) = (b.replicas[1], b.masters[2]);
        let flags = NodeFlags::REPLICA | NodeFlags::OWNS_ASKED;
        b.pong(told_by, NO, &[says(owner, flags, 9, None)]);
        b.all_but(&[told_by, owner], YES, &[]);
        b.long_after();
        assert!(!b.serves());
        // It says it is a replica: it may not know yet what it owns.
        b.pong(owner, YES, &[]);
        assert!(!b.serves());
        // As a master its claims are taken in, and are not of these slots.
        {
            let mut nodes = b.cs.nodes.write();
            let n = nodes.get_mut(&owner).unwrap();
            n.flags = NodeFlags::MASTER;
            n.master_id = None;
        }
        b.pong(owner, YES, &[]);
        assert!(b.serves());
    }

    /// What peers of earlier versions tell of a new owner: its name as a
    /// master, at an epoch its claims win with, if this node knew it as its
    /// replica or not at all; and that a replica of this node follows it.
    #[test]
    fn a_new_owner_earlier_versions_name_is_waited_for() {
        let unknown = |b: &Back| {
            let id = generate_node_id();
            let mut n = ClusterNode::new(id, "10.0.0.4".into(), 7300, 17300);
            n.flags = NodeFlags::MASTER;
            b.cs.nodes.write().insert(id, n);
            id
        };
        for (which, epoch, held) in [
            ("replica", 9, true),
            ("replica", 1, true),
            ("replica", 0, false),
            ("unknown", 9, true),
            ("unknown", 0, false),
            ("another's replica", 9, false),
            ("empty", 9, true),
            ("empty", 3, false),
        ] {
            let b = back_with(3, LONG, (which == "empty").then_some(3));
            let id = match which {
                "replica" | "empty" => b.replicas[0],
                "unknown" => unknown(&b),
                _ => b.replicas[1],
            };
            let gossip = [says(id, NodeFlags::MASTER, epoch, None)];
            b.pong(b.masters[1], NOTHING, &gossip);
            b.long_after();
            assert_eq!(b.serves(), !held, "{which} at {epoch}");
            if held {
                std::thread::sleep(Duration::from_millis(2));
                b.pong(id, NOTHING, &[]);
                b.long_after();
                assert!(b.serves(), "{which} at {epoch}: its own word");
            }
        }

        let b = back(3, LONG);
        let (new, follower) = (unknown(&b), b.replicas[0]);
        b.cs.nodes.write().get_mut(&follower).unwrap().master_id = Some(new);
        b.pong(follower, NOTHING, &[]);
        b.pong(b.masters[1], NOTHING, &[]);
        b.long_after();
        assert!(!b.serves(), "it follows a node not heard");
        b.pong(new, NOTHING, &[]);
        b.long_after();
        assert!(b.serves());
    }

    /// The new owner's PONG makes this node its replica, which ends the
    /// check: it redirects its clients then.
    #[test]
    fn a_node_that_was_replaced_follows_its_replica() {
        let b = back(3, Duration::ZERO);
        let (cs, new) = (&b.cs, b.replicas[0]);
        cs.nodes.write().get_mut(&new).unwrap().config_epoch = 9;
        let claims: Vec<SlotClaim> = cs
            .my_slot_claims()
            .into_iter()
            .map(|c| SlotClaim { epoch: 9, ..c })
            .collect();
        cs.apply_peer_slot_claims(new, &claims);
        b.pong(new, NOTHING, &[]);
        assert!(!cs.checking_its_slots());
        assert_eq!(cs.my_master_id(), Some(new));
        assert!(!cs.owns_any_slot(cs.myself()));
    }

    /// A PING of a peer is its answer only if it came well after an earlier
    /// one, and the nodes asked have had the time to answer.
    #[test]
    fn a_peer_that_only_connects_here_counts_in_the_end() {
        let b = back(3, LONG);
        let from = b.masters[1];
        let ping = || {
            let word = Word::of(b.cs.myself(), NodeFlags::MASTER, None, &[]);
            b.cs.note_word_at_start(from, false, word);
            b.long_after();
        };
        ping();
        ping();
        assert!(!b.serves(), "its first PINGs");
        let earlier = Instant::now().checked_sub(PING_AFTER).unwrap();
        let heard = &b.cs.start_check.heard;
        heard.lock().first_ping.insert(from, earlier);
        ping();
        assert!(b.serves());
    }

    /// What a peer answers of the slots a node claims after its start.
    #[test]
    fn a_peer_says_whose_the_slots_are() {
        // `cs` is the peer here, and `from` the node that asks.
        let b = back(3, LONG);
        let (cs, from) = (&b.cs, b.masters[1]);
        let claims = cs.slot_claims_of(from);
        let word = || cs.whose_slots(from, &claims).0;
        let set_failed = |id: NodeId| cs.nodes.write().get_mut(&id).unwrap().mark_failed(1);
        assert_eq!(word(), YES);
        // Held FAIL, with a replica to take over, and without.
        set_failed(from);
        assert_eq!(word(), DOUBT);
        let its = b.replicas[1];
        set_failed(its);
        assert_eq!(word(), YES);
        cs.nodes.write().get_mut(&from).unwrap().clear_failed();
        // Its vote for a replacement.
        cs.last_vote_for.lock().insert(from, Instant::now());
        cs.start_check.note_vote(from, its, 9);
        assert_eq!(word(), DOUBT);
        // The election is over: the master has its slots at a newer epoch,
        // or the candidate has been heard as a master at the vote's.
        let set_epoch = |id: NodeId, epoch: u64| {
            cs.nodes.write().get_mut(&id).unwrap().config_epoch = epoch;
        };
        set_epoch(from, 10);
        assert_eq!(word(), YES);
        set_epoch(from, 2);
        set_epoch(its, 9);
        assert_eq!(word(), DOUBT, "its epoch, heard from others");
        cs.nodes.write().get_mut(&its).unwrap().flags = NodeFlags::MASTER;
        assert_eq!(word(), YES);
        cs.last_vote_for.lock().clear();
        // A vote it does not remember the object of, having just started.
        cs.last_vote_epoch.store(99, Ordering::SeqCst);
        assert_eq!(word(), NOTHING);
        cs.last_vote_epoch.store(9, Ordering::SeqCst);
        assert_eq!(word(), YES);
        // One of the slots is another's.
        cs.slots.write()[claims[0].start as usize] = Some(its);
        assert_eq!(cs.whose_slots(from, &claims), (NO, vec![its]));
    }

    #[test]
    fn a_reset_ends_the_check() {
        let b = back(3, Duration::ZERO);
        b.cs.soft_reset();
        assert!(!b.cs.checking_its_slots());
        b.cs.claim_slot_range(0, 16383).unwrap();
        b.cs.refresh_state();
        assert!(b.cs.is_serving());
    }
}
