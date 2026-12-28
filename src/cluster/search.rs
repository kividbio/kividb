// src/cluster/search.rs
//
// Searching a whole cluster.
//
// Each master indexes the keys it holds. FT.SEARCH and FT.AGGREGATE sent to
// a node of a cluster are answered from all of them: the node that receives
// the command (the coordinator) sends it on to every other master, over the
// connections and with the credentials replication uses, marked so that the
// receiving node answers from its own keys rather than sending it on again.
// It asks them first, on threads of their own, while its client's command is
// parked and holds nothing (`lanes`, which says why no two nodes wait for each
// other; `Pending`), and reads its own part once theirs are in. A search
// inside a transaction or a script, which hold the server's gates, is answered
// from its node's keys alone.
//
// The coordinator merges what comes back:
//
//   FT.SEARCH     each master is asked for the first offset+count matches,
//                 with their scores and sort keys; the coordinator orders
//                 them all as one node would, and takes the page asked for.
//                 The total is the sum of the masters' totals. A master's
//                 reply says whether its scan ran out of time; the
//                 coordinator ORs those flags and applies ON_TIMEOUT.
//   FT.AGGREGATE  each master sends the rows that match the query, before
//                 any step, and whether it timed out; the coordinator runs
//                 the steps (GROUPBY, REDUCE, APPLY, FILTER, SORTBY, LIMIT)
//                 over all of them, so every reducer is exact, then applies
//                 ON_TIMEOUT. WITHCURSOR keeps the cursor on the coordinator.
//
// Whether a master's part timed out travels only when the coordinator asks
// for it (see `ask_for_timeout_flag`), so that during a rolling upgrade
// each side gets the reply it understands: a master from before the flag
// does not know the question and answers as it always did, and a
// coordinator from before it never asks.
//
// Relevance (BM25) is computed by each master over its own documents, as in
// RediSearch's coordinator. A node answers only for the slots it serves, so
// keys part-way through a migration are not counted twice.
//
// The parts are read at different moments, and a slot can move to another
// master in between: both nodes, or neither, then answer for it. So each part
// comes with what its node served as it was read (`Around`): the coordinator
// sends `CLUSTER SYNCSLOTS SERVED` ahead of the search and behind it, in one
// write. The answer is given once every slot was answered for by one node,
// which served it from the beginning of its part to the end. If not, and it is
// a slot that moved lately, by the word of a node it moved from or to, the
// client waits until both know (asked with `SERVED` alone, which costs no
// search), and the search is run again, `MAX_RERUNS` times and for
// `SETTLE_MAX` at most. A slot map that does not fit for another reason
// (`DELSLOTS` on an owner that the others still name, slots left with a master
// that is one no more) holds no search up: it is answered from the parts there
// are. A node that does not say what it serves (an earlier release, or one
// whose ACL refuses the command to `masteruser`) is taken at its word.

use crate::cluster::ClusterState;
use crate::cluster::Moved;
use crate::cluster::lanes::{At, Held};
use crate::cluster::node::{NodeFlags, NodeId};
use crate::commands::blocking::BlockState;
use crate::commands::ctx::Ctx;
use std::io::{BufRead, BufReader, Write};
use std::net::ToSocketAddrs;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The client name a coordinator's requests are sent under.
pub const FORWARDED: &str = "kividb-cluster-search";

const TIMEOUT: Duration = Duration::from_secs(10);

/// A reply as read off the wire.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Int(i64),
    Bulk(Option<Vec<u8>>),
    Simple(String),
    Error(String),
    Array(Vec<Reply>),
}

impl Reply {
    pub fn text(&self) -> Option<String> {
        match self {
            Reply::Bulk(Some(b)) => Some(String::from_utf8_lossy(b).into_owned()),
            Reply::Simple(s) => Some(s.clone()),
            Reply::Int(n) => Some(n.to_string()),
            _ => None,
        }
    }
}

/// Read one reply. RESP2, as a coordinator's connections speak it.
pub fn read_reply(reader: &mut impl BufRead) -> Result<Reply, String> {
    read_reply_within(reader, 0)
}

/// The deepest a reply from another node may nest, and the longest string
/// in it: what a search or an index's definition can come to, with room.
const REPLY_DEPTH_MAX: u32 = 32;
const REPLY_BULK_MAX: i64 = 512 * 1024 * 1024;

fn read_reply_within(reader: &mut impl BufRead, depth: u32) -> Result<Reply, String> {
    if depth > REPLY_DEPTH_MAX {
        return Err("a reply nested too deep".into());
    }
    let mut line = String::new();
    if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
        return Err("connection closed".into());
    }
    let line = line.trim_end_matches(['\r', '\n']);
    let (kind, rest) = line.split_at(line.len().min(1));
    let number = || {
        rest.parse::<i64>()
            .map_err(|_| format!("bad reply: {line}"))
    };
    match kind {
        "+" => Ok(Reply::Simple(rest.to_string())),
        "-" => Ok(Reply::Error(rest.to_string())),
        ":" => Ok(Reply::Int(number()?)),
        "$" => {
            let len = number()?;
            if len < 0 {
                return Ok(Reply::Bulk(None));
            }
            if len > REPLY_BULK_MAX {
                return Err(format!("bad reply: {line}"));
            }
            let mut body = vec![0u8; len as usize + 2];
            reader.read_exact(&mut body).map_err(|e| e.to_string())?;
            body.truncate(len as usize);
            Ok(Reply::Bulk(Some(body)))
        }
        "*" => {
            let n = number()?;
            if n < 0 {
                return Ok(Reply::Bulk(None));
            }
            // As many as the other node says, but room made only for some.
            let mut items = Vec::with_capacity((n as usize).min(1024));
            for _ in 0..n {
                items.push(read_reply_within(reader, depth + 1)?);
            }
            Ok(Reply::Array(items))
        }
        _ => Err(format!("unexpected reply: {line}")),
    }
}

/// Parse a reply this node produced itself.
pub fn parse_reply(bytes: &[u8]) -> Result<Reply, String> {
    read_reply(&mut BufReader::new(bytes))
}

/// The slots this node answers for, as [`serves`] has them: one bit each,
/// read off the slot table at once. A query that filters many keys looks
/// each one's slot up here instead of taking three locks for it.
pub fn served_slots(cluster: &ClusterState) -> Vec<u64> {
    let me = cluster.myself();
    let master = cluster.my_master_id();
    let slots = cluster.slots.read();
    let mut served = vec![0u64; slots.len().div_ceil(64)];
    for (slot, owner) in slots.iter().enumerate() {
        if owner.is_some() && (*owner == Some(me) || *owner == master) {
            served[slot / 64] |= 1 << (slot % 64);
        }
    }
    served
}

/// Whether this node answers for `key`: its slot is this node's, or, on a
/// replica, its master's.
///
/// It reads the slot table: never with a shard locked (see `ClusterState`).
/// A walk of the keyspace takes [`served_slots`] before, and asks
/// [`in_served`].
pub fn serves(cluster: &ClusterState, key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    let owner = cluster.slot_owner(crate::cluster::key_hash_slot(key.as_ref()));
    owner.is_some() && (owner == Some(cluster.myself()) || owner == cluster.my_master_id())
}

/// Whether `key`'s slot is one of `served` ([`served_slots`]).
pub fn in_served(served: &[u64], key: &(impl AsRef<[u8]> + ?Sized)) -> bool {
    let slot = crate::cluster::key_hash_slot(key.as_ref()) as usize;
    served[slot / 64] & (1 << (slot % 64)) != 0
}

/// The slots a node served at one moment, and how many times slots had come to
/// it, or gone with it to a new master, by then: the same before a part of a
/// search is read and after it, the node served those slots, and held all their
/// keys, throughout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// One bit each.
    slots: Arc<Vec<u64>>,
    /// [`crate::cluster::SlotTable::gains`].
    gains: u64,
}

/// What a node serves, worked out from its slot table.
struct ServedTable {
    /// What it was worked out for: this node, its master, and the table
    /// ([`crate::cluster::SlotTable::changes`]).
    of: (NodeId, Option<NodeId>, u64),
    slots: Arc<Vec<u64>>,
    /// `slots` as ranges, each with a space ahead of it: ` 0-99 200-200`.
    text: String,
    /// The slots that have an owner, one bit each.
    assigned: Vec<u64>,
}

/// [`ServedTable`] as last worked out. Every search across the cluster asks
/// each master for it twice, and the table seldom changes.
#[derive(Default)]
pub struct ServedLast(parking_lot::Mutex<Option<Arc<ServedTable>>>);

impl ServedTable {
    fn now(cluster: &ClusterState) -> Arc<Self> {
        let me = cluster.myself();
        let master = cluster.my_master_id();
        let last = cluster.served_last.0.lock().clone();
        if let Some(last) = last
            && last.of == (me, master, cluster.slots.changes())
        {
            return last;
        }
        let table = {
            let owners = cluster.slots.read();
            let changes = cluster.slots.changes();
            let mut slots = vec![0u64; owners.len().div_ceil(64)];
            let mut assigned = slots.clone();
            for (slot, owner) in owners.iter().enumerate() {
                if owner.is_some() {
                    assigned[slot / 64] |= 1 << (slot % 64);
                    if *owner == Some(me) || *owner == master {
                        slots[slot / 64] |= 1 << (slot % 64);
                    }
                }
            }
            drop(owners);
            let served = (0..crate::cluster::CLUSTER_SLOTS as u16)
                .filter(|&slot| slots[slot as usize / 64] & (1 << (slot % 64)) != 0);
            let mut text = String::new();
            for (start, end) in crate::cluster::migration::slot_runs(served) {
                text.push_str(&format!(" {start}-{end}"));
            }
            Arc::new(Self {
                of: (me, master, changes),
                slots: Arc::new(slots),
                text,
                assigned,
            })
        };
        *cluster.served_last.0.lock() = Some(Arc::clone(&table));
        table
    }

    /// The table now, and [`crate::cluster::SlotTable::gains`] by it.
    fn now_and_gains(cluster: &ClusterState) -> (Arc<Self>, u64) {
        // The table between two equal counts: a gain is counted with the
        // slot table locked, so one is in both, or the counts differ.
        let mut gains = cluster.slots.gains();
        loop {
            let table = Self::now(cluster);
            let after = cluster.slots.gains();
            if after == gains {
                return (table, gains);
            }
            gains = after;
        }
    }
}

fn bits(slots: impl IntoIterator<Item = u16>) -> Vec<u64> {
    let mut bits = vec![0u64; crate::cluster::CLUSTER_SLOTS.div_ceil(64)];
    for slot in slots {
        bits[slot as usize / 64] |= 1 << (slot % 64);
    }
    bits
}

impl Served {
    /// What this node serves now. Read with no shard or index locked, as
    /// [`served_slots`] is.
    pub fn now(cluster: &ClusterState) -> Self {
        let (table, gains) = ServedTable::now_and_gains(cluster);
        Self {
            slots: Arc::clone(&table.slots),
            gains,
        }
    }

    /// The reply to `CLUSTER SYNCSLOTS SERVED`: `<gains> <start>-<end> ...`,
    /// then, if any slots moved in the last while, `moved` and for each lot how
    /// many milliseconds ago: `<ms>:<start>-<end>,...`.
    pub fn answer(cluster: &ClusterState) -> String {
        let (table, gains) = ServedTable::now_and_gains(cluster);
        let mut text = format!("{gains}{}", table.text);
        // Read after the table: a move is noted with it locked.
        let moved = cluster.slots.moved();
        if !moved.is_empty() {
            text.push_str(" moved");
            for (ago, slots) in moved {
                let slots: Vec<String> = slots.iter().map(|(a, b)| format!("{a}-{b}")).collect();
                text.push_str(&format!(" {}:{}", ago.as_millis(), slots.join(",")));
            }
        }
        text
    }

    /// What [`Self::answer`] says: what the node serves, and the slots that
    /// moved.
    fn decode(text: &str) -> Option<(Self, Moved)> {
        fn range(word: &str) -> Option<(u16, u16)> {
            let (start, end) = word.split_once('-')?;
            let (start, end) = (start.parse().ok()?, end.parse().ok()?);
            (start <= end && usize::from(end) < crate::cluster::CLUSTER_SLOTS)
                .then_some((start, end))
        }
        let (served, moved) = match text.split_once(" moved ") {
            Some((served, moved)) => (served, Some(moved)),
            None => (text, None),
        };
        let mut words = served.split(' ');
        let gains = words.next()?.parse().ok()?;
        let ranges: Vec<(u16, u16)> = words.map(range).collect::<Option<_>>()?;
        let served = Self {
            slots: Arc::new(bits(ranges.iter().flat_map(|&(start, end)| start..=end))),
            gains,
        };
        let moved = moved
            .into_iter()
            .flat_map(|moved| moved.split(' '))
            .map(|lot| {
                let (ago, slots) = lot.split_once(':')?;
                let slots = slots.split(',').map(range).collect::<Option<_>>()?;
                Some((Duration::from_millis(ago.parse().ok()?), slots))
            })
            .collect::<Option<_>>()?;
        Some((served, moved))
    }
}

/// What a node served before its part of a search was read, and after, and the
/// slots that had moved from it or to it: each lot with how long ago.
struct Around {
    before: Served,
    after: Served,
    moved: Moved,
}

impl Around {
    /// Of a master that serves no slot.
    fn nothing() -> Self {
        let served = Served {
            slots: Arc::new(bits([])),
            gains: 0,
        };
        Self {
            before: served.clone(),
            after: served,
            moved: Vec::new(),
        }
    }
}

/// Whether the parts of a search make one answer.
#[derive(Debug, PartialEq)]
enum Parts {
    /// They do; or they do not, and running the search again changes
    /// nothing: no slot they disagree about is on the move.
    Whole,
    /// A slot moved while they were read, or both its nodes do not know yet
    /// that it has.
    Moving,
}

/// See [`Parts`]. Each node is to have served the same slots throughout its
/// part, no slot to be answered for by two of them, and, where every node says
/// what it served, each of `assigned` (the slots that have an owner) by one.
/// `over` is how long it took to read them all: a slot that moved
/// [`MOVED_LATELY`] ago or less when the first was read has moved lately.
fn judge(parts: &[Option<Around>], assigned: &[u64], over: Duration) -> Parts {
    let mut answered = AnsweredFor::default();
    for part in parts.iter().flatten() {
        if part.before != part.after {
            return Parts::Moving;
        }
        answered.add(&part.before);
    }
    let all_say = parts.iter().all(Option::is_some);
    let disputed = |slot: u16| {
        let (i, bit) = (slot as usize / 64, 1 << (slot % 64));
        let none = all_say && assigned[i] & !answered.once[i] & bit != 0;
        none || answered.twice[i] & bit != 0
    };
    let lately = MOVED_LATELY.saturating_add(over);
    let moving = parts
        .iter()
        .flatten()
        .flat_map(|part| &part.moved)
        .filter(|(ago, _)| *ago <= lately)
        .flat_map(|(_, slots)| slots)
        .any(|&(start, end)| (start..=end).any(disputed));
    if moving { Parts::Moving } else { Parts::Whole }
}

/// Whether one of `assigned` was answered for by no node throughout its part. If
/// not every node says what it served, whether slots are on the move (`moving`).
fn may_lack_a_slot(parts: &[Option<Around>], assigned: &[u64], moving: bool) -> bool {
    if parts.iter().any(Option::is_none) {
        return moving;
    }
    assigned.iter().enumerate().any(|(i, assigned)| {
        let answered = parts.iter().flatten().fold(0, |bits, part| {
            bits | part.before.slots[i] & part.after.slots[i]
        });
        assigned & !answered != 0
    })
}

/// The parts to leave out of an answer: those of a node that owns no slot as
/// this one knows it (`owns`), and whose every slot another part answers for.
/// A replica not heard yet to be one gives its master's part, and so does a
/// master back with its data, until it hears that its replica replaced it.
/// Only once no slot is on the move ([`judge`]): the node may be a slot's new
/// owner. The first part is this node's own, which stays, and those of `nodes`
/// follow.
fn repeated(parts: &[Option<Around>], nodes: &[At], owns: impl Fn(&At) -> bool) -> Vec<usize> {
    let mut times = AnsweredFor::default();
    for part in parts.iter().flatten() {
        times.add(&part.before);
    }
    let mut out = Vec::new();
    if !times.twice.iter().any(|&bits| bits != 0) {
        return out;
    }
    for (i, part) in parts.iter().enumerate() {
        let Some(part) = part else { continue };
        let slots = &part.before.slots;
        let all_twice = slots.iter().zip(&times.twice).all(|(s, t)| s & !t == 0);
        if !all_twice || slots.iter().all(|&bits| bits == 0) {
            continue;
        }
        if i > 0 && nodes.get(i - 1).is_some_and(|at| !owns(at)) {
            out.push(i);
            // The parts that stay, for the next one.
            times = AnsweredFor::default();
            for (j, part) in parts.iter().enumerate() {
                if let Some(part) = part
                    && !out.contains(&j)
                {
                    times.add(&part.before);
                }
            }
        }
    }
    out
}

/// The slots that parts answer for, one bit each: by one, and by two or more.
struct AnsweredFor {
    once: Vec<u64>,
    twice: Vec<u64>,
}

impl Default for AnsweredFor {
    fn default() -> Self {
        Self {
            once: bits([]),
            twice: bits([]),
        }
    }
}

impl AnsweredFor {
    fn add(&mut self, served: &Served) {
        for (i, served) in served.slots.iter().enumerate() {
            self.twice[i] |= self.once[i] & served;
            self.once[i] |= served;
        }
    }
}

/// How long ago a slot moved, at most, for its two nodes not to both know: by
/// then the new owner's answer has reached the old one, or its next heartbeat
/// has (they go once a second).
const MOVED_LATELY: Duration = Duration::from_secs(3);
/// How long a search waits, from when its parts first did not make one
/// answer, for the nodes a slot moved between to both know: milliseconds,
/// once the new owner's answer reaches the old one, or, should that answer
/// not arrive, until the new owner's next heartbeat.
const SETTLE_MAX: Duration = Duration::from_secs(3);
/// The first wait, doubled each time up to the longest.
const SETTLE_FIRST: Duration = Duration::from_millis(1);
const SETTLE_LONGEST: Duration = Duration::from_millis(100);
/// How many times a search is run again. A search that takes longer than it
/// takes the next slot to move, in a long reshard, finds one moved each time:
/// it is answered from the parts of its last run, and no search is run again
/// here for [`NO_RERUN_FACTOR`] times as long as that one was tried for, but
/// [`NO_RERUN_MAX`] at most, so that a reshard adds a fraction to the work of
/// searches, not a multiple.
const MAX_RERUNS: u32 = 2;
const NO_RERUN_FACTOR: u32 = 10;
const NO_RERUN_MAX: Duration = Duration::from_secs(5);
/// What a handler is told of a command that is parked to be run again, or
/// whose client has gone: see [`refused`].
const PARKED: &str = "the other masters are being asked";

/// What one node gives a search: its part, and what it served around it. An
/// error is the part of a node that owns no slot, and gave none.
type Answer = (Reply, Option<Around>);

/// Where a search across the cluster has got to, kept while its client's
/// command is parked (`BlockState::Search`).
///
/// The other masters are asked first, by the lanes' threads ([`lanes`]), and
/// this node's part is read once their answers are in, by the dispatch that
/// replies. So a search waits for other nodes holding nothing, and holds the
/// gates only while it reads its own node's keys.
///
/// [`lanes`]: crate::cluster::lanes
pub struct Pending {
    step: Step,
    began: Instant,
    /// When the query's own `TIMEOUT` runs out, if it has one: counted from
    /// when it was first run.
    deadline: Option<Instant>,
    /// How long it was parked for, when the dispatch that replies began.
    waited: Duration,
    /// When its parts first did not make one answer, if they have not.
    unsettled: Option<Unsettled>,
}

struct Unsettled {
    began: Instant,
    until: Instant,
    waited: Duration,
    reruns: u32,
}

enum Step {
    /// The other masters are asked for their parts.
    Asking(Gathering),
    /// Their parts are in, and this node's is being read.
    Reading {
        asked: Instant,
        parts: Gathered,
        /// The nodes they are of, in order.
        nodes: Vec<At>,
        _held: Option<Held>,
    },
    /// A slot is on the move: a moment goes by. The sender keeps the wait's
    /// receiver open, so that its time ends it.
    Waiting(#[allow(dead_code)] tokio::sync::oneshot::Sender<crate::wait_table::Value>),
    /// The masters are asked whether it still is.
    Looking(Gathering),
}

type Gathered = Vec<Result<Answer, String>>;

struct Gathering {
    asking: crate::cluster::lanes::Asking<Answer>,
    since: Instant,
    answers: Arc<parking_lot::Mutex<Answers>>,
}

/// The two kinds of question, whose answers differ in size: rows, all that
/// match, and the rest, a page of them or a few numbers.
const ROWS: usize = 0;
const PAGE: usize = 1;

/// About what an answer takes in memory.
fn weight((reply, _): &Answer) -> usize {
    fn of(reply: &Reply) -> usize {
        std::mem::size_of::<Reply>()
            + match reply {
                Reply::Array(items) => items.iter().map(of).sum(),
                Reply::Bulk(Some(bytes)) => bytes.len() + 16,
                Reply::Error(text) => text.len() + 16,
                _ => 0,
            }
    }
    of(reply)
}

/// The answers, once they are all in, and what wakes the command until then.
#[derive(Default)]
struct Answers {
    gathered: Option<Gathered>,
    /// Their share of what all searches may hold, until they are read.
    held: Option<Held>,
    wake: Option<tokio::sync::oneshot::Sender<crate::wait_table::Value>>,
}

impl Gathering {
    fn take(&self) -> Option<Gathered> {
        self.answers.lock().gathered.take()
    }
}

impl Pending {
    fn take(ctx: &mut Ctx) -> Option<Box<Self>> {
        match crate::commands::blocking::take_state(ctx) {
            Some(BlockState::Search(pending)) => Some(pending),
            _ => None,
        }
    }

    /// The client has shut its side for writing: it is still sent the reply.
    pub fn client_shut(&self) {
        if let Step::Asking(gathering) | Step::Looking(gathering) = &self.step {
            gathering.asking.client_shut();
        }
    }

    /// Park the client's command, to be dispatched again when `woken` is sent
    /// something or `after` has gone by.
    fn park(
        self: Box<Self>,
        ctx: &mut Ctx,
        woken: tokio::sync::oneshot::Receiver<crate::wait_table::Value>,
        after: Duration,
    ) -> String {
        // One command, whichever dispatch replies to it.
        crate::stats::unrecord_command_processed();
        let state = Some(BlockState::Search(self));
        let _ = crate::commands::blocking::park_with_state(
            ctx,
            vec![(Vec::new(), woken)],
            Some(after),
            state,
        );
        PARKED.into()
    }

    /// Ask the other masters `cmd`, or, without one, only what they serve, and
    /// park until they have answered.
    fn ask(mut self: Box<Self>, ctx: &mut Ctx, cmd: Option<&[Vec<u8>]>) -> String {
        let answers = Arc::new(parking_lot::Mutex::new(Answers::default()));
        let asker = Asker::new(ctx, cmd);
        let targets = others(ctx.cluster);
        ctx.cluster.search_pool.keep_only(&targets, &asker.login());
        let gathered = Arc::clone(&answers);
        let weighed = cmd.map(|cmd| {
            let kind = match cmd[0].eq_ignore_ascii_case(b"FT.AGGREGATE") {
                true => ROWS,
                false => PAGE,
            };
            (kind, weight as fn(&Answer) -> usize)
        });
        let asking = ctx.cluster.search_lanes.ask_weighed(
            targets,
            weighed,
            move |at| asker.ask(at),
            move |all, held| {
                let mut answers = gathered.lock();
                answers.gathered = Some(all);
                answers.held = held;
                if let Some(wake) = answers.wake.take() {
                    let _ = wake.send(Arc::from(&b""[..]));
                }
            },
        );
        let gathering = Gathering {
            asking,
            since: Instant::now(),
            answers,
        };
        self.step = match cmd {
            Some(_) => Step::Asking(gathering),
            None => Step::Looking(gathering),
        };
        self.until_answered(ctx)
    }

    /// Park until the answers are in, or it is time to see whether they are
    /// waited for any longer.
    fn until_answered(self: Box<Self>, ctx: &mut Ctx) -> String {
        let (wake, woken) = tokio::sync::oneshot::channel();
        let mut after = Duration::ZERO;
        if let Step::Asking(gathering) | Step::Looking(gathering) = &self.step {
            let mut answers = gathering.answers.lock();
            if answers.gathered.is_none() {
                answers.wake = Some(wake);
                after = gathering.asking.look_again(self.deadline);
            }
        }
        self.park(ctx, woken, after)
    }

    /// Let a moment go by.
    fn wait(mut self: Box<Self>, ctx: &mut Ctx, moment: Duration) -> String {
        let (open, never) = tokio::sync::oneshot::channel();
        self.step = Step::Waiting(open);
        self.park(ctx, never, moment)
    }
}

/// The reply of a command that [`begin`] or [`fan_out`] ended with `error`. Of
/// one that is parked, or whose client has gone, no reply is sent, and it is
/// no error: it is counted as none.
pub fn refused(error: &str) -> Vec<u8> {
    if error == PARKED {
        return Vec::new();
    }
    crate::resp::write::resp_error(error)
}

/// `CLUSTERDOWN`, as for a key, if a master says that of its slots
/// ([`ClusterState::search_refusal`]).
fn could_not_be_answered(failed: &[String]) -> String {
    let down = failed.iter().any(|why| why.contains(": CLUSTERDOWN "));
    let kind = if down { "CLUSTERDOWN" } else { "ERR" };
    format!(
        "{kind} the search could not be answered by {} of the cluster's masters: {}",
        failed.len(),
        failed.join("; ")
    )
}

/// For a command that is answered from the whole cluster, before it reads this
/// node's part. `cmd` is what the other masters are asked, and `deadline` when
/// its own `TIMEOUT` runs out, if it has one.
///
/// `None` on a node that answers for itself ([`coordinates`]). Otherwise the
/// other masters are asked first, and the command is dispatched again when
/// they have answered: only then is this what the node serves, for
/// [`fan_out`], and the command goes on to read its part.
///
/// An error is what the handler is to return at once. It is the client's reply
/// if a master could not be asked in time; else the command is parked, or its
/// client has gone, and nobody is sent it.
pub fn begin(
    ctx: &mut Ctx,
    cmd: &[Vec<u8>],
    deadline: Option<Instant>,
) -> Result<Option<Served>, String> {
    if crate::commands::blocking::client_gone(ctx) {
        return Err(PARKED.into());
    }
    let Some(mut pending) = Pending::take(ctx) else {
        if !coordinates(ctx) {
            return Ok(None);
        }
        if !ctx.blocking.as_ref().is_some_and(|b| b.awaitable) {
            // No connection's own command, outside a transaction and a script:
            // there is none such. It is not waited for here.
            return Err("ERR a search across the cluster cannot be run here".into());
        }
        let pending = Box::new(Pending {
            step: Step::Waiting(tokio::sync::oneshot::channel().0),
            began: Instant::now(),
            deadline,
            waited: Duration::ZERO,
            unsettled: None,
        });
        return Err(pending.ask(ctx, Some(cmd)));
    };
    let settling = pending
        .unsettled
        .as_ref()
        .is_some_and(|u| Instant::now() < u.until);
    match &pending.step {
        Step::Asking(gathering) => {
            let asked = gathering.since;
            if let Some(parts) = gathering.take() {
                let nodes = gathering.asking.nodes().to_vec();
                let held = gathering.answers.lock().held.take();
                pending.step = Step::Reading {
                    asked,
                    parts,
                    nodes,
                    _held: held,
                };
                pending.waited = pending.began.elapsed();
                if let Some(blocking) = ctx.blocking.as_mut() {
                    blocking.state = Some(BlockState::Search(pending));
                }
                let before = Served::now(ctx.cluster);
                // Tests: held here, before this node's part is read.
                crate::aof::failpoint("search-part-begins");
                return Ok(Some(before));
            }
            match gathering.asking.late(pending.deadline) {
                Some(late) => Err(could_not_be_answered(&late)),
                None => Err(pending.until_answered(ctx)),
            }
        }
        Step::Waiting(_) if settling => Err(pending.ask(ctx, None)),
        Step::Looking(gathering) if settling => {
            let asked = gathering.since;
            let Some(said) = gathering.take() else {
                // A master that is not asked in time: the search says so.
                return Err(match gathering.asking.late(pending.deadline) {
                    Some(_) => pending.ask(ctx, Some(cmd)),
                    None => pending.until_answered(ctx),
                });
            };
            if !still_moving(ctx, said, asked) {
                return Err(pending.ask(ctx, Some(cmd)));
            }
            let mut moment = SETTLE_FIRST;
            if let Some(unsettled) = pending.unsettled.as_mut() {
                unsettled.waited = (unsettled.waited * 2).min(SETTLE_LONGEST);
                moment = unsettled.waited;
            }
            Err(pending.wait(ctx, moment))
        }
        _ => Err(pending.ask(ctx, Some(cmd))),
    }
}

/// Whether the masters disagree, now, about a slot that moved lately, by what
/// each says it serves.
fn still_moving(ctx: &Ctx, said: Gathered, asked: Instant) -> bool {
    let around = |text: &str| {
        let (served, moved) = Served::decode(text)?;
        Some(Around {
            before: served.clone(),
            after: served,
            moved,
        })
    };
    let mut parts = vec![around(&Served::answer(ctx.cluster))];
    for reply in said {
        match reply {
            Ok((reply, _)) => parts.push(reply.text().as_deref().and_then(around)),
            // The search says why it cannot be answered.
            Err(_) => return false,
        }
    }
    let assigned = &ServedTable::now(ctx.cluster).assigned;
    judge(&parts, assigned, asked.elapsed()) == Parts::Moving
}

/// A slot moved while the parts of a search were read: the client's command
/// parked to be run again, or `None` if it is not to be. Not past the query's
/// own `TIMEOUT`.
fn ask_again(ctx: &mut Ctx, mut pending: Box<Pending>) -> Option<String> {
    let now = Instant::now();
    let deadline = pending.deadline;
    let unsettled = pending.unsettled.get_or_insert_with(|| {
        let most = now + SETTLE_MAX;
        Unsettled {
            began: now,
            until: deadline.map_or(most, |d| d.min(most)),
            waited: SETTLE_FIRST,
            reruns: 0,
        }
    });
    let no_rerun = &ctx.cluster.search_no_rerun_until;
    if no_rerun.lock().is_some_and(|until| now < until) {
        return None;
    }
    if unsettled.reruns >= MAX_RERUNS || now >= unsettled.until {
        if unsettled.reruns >= MAX_RERUNS {
            let tried = now - unsettled.began;
            *no_rerun.lock() = Some(now + (tried * NO_RERUN_FACTOR).min(NO_RERUN_MAX));
        }
        return None;
    }
    unsettled.reruns += 1;
    unsettled.waited = SETTLE_FIRST;
    Some(pending.wait(ctx, SETTLE_FIRST))
}

/// Said at most once in ten seconds.
fn say_answered_while_moving() {
    static SAID: parking_lot::Mutex<Option<Instant>> = parking_lot::Mutex::new(None);
    let mut said = SAID.lock();
    if said.is_none_or(|at| at.elapsed() >= Duration::from_secs(10)) {
        *said = Some(Instant::now());
        log_warn!(
            "Cluster: a search was answered while slots were moving: documents of those \
             slots may be counted twice in it, or left out"
        );
    }
}

/// Whether every owner of a slot, as this node knows them now, is one of
/// `answered`, this node, or its master.
fn every_owner_asked(cluster: &ClusterState, answered: &[&At]) -> bool {
    let (me, mine) = (cluster.myself(), cluster.my_master_id());
    let mut owners: Vec<NodeId> = Vec::new();
    for owner in cluster.slots.read().iter().flatten() {
        if owners.last() != Some(owner) && !owners.contains(owner) {
            owners.push(*owner);
        }
    }
    let nodes = cluster.nodes.read();
    owners.into_iter().all(|id| {
        id == me
            || Some(id) == mine
            || nodes.get(&id).is_none_or(|n| {
                answered
                    .iter()
                    .any(|(host, port)| *host == n.ip && *port == n.client_port)
            })
    })
}

/// Whether this command came from a coordinator.
pub fn is_forwarded(ctx: &Ctx) -> bool {
    ctx.cluster.enabled
        && ctx
            .client_registry
            .get(ctx.client_id)
            .is_some_and(|c| c.name == FORWARDED)
}

/// The masters, other than the one whose data this node holds, that a
/// coordinator asks. Each address once: a master started afresh on another's
/// address is known under both ids until the old one is forgotten. Not one
/// marked failed that owns no slot: its replica has taken them over, and it
/// has no part to give.
fn others(cluster: &ClusterState) -> Vec<(String, u16)> {
    let me = cluster.myself();
    let mine = cluster.my_master_id().unwrap_or(me);
    let nodes = cluster.nodes.read();
    let here = nodes
        .get(&me)
        .map(|n| (n.ip.clone(), n.client_port))
        .unwrap_or_default();
    let mut targets: Vec<(String, u16)> = nodes
        .values()
        .filter(|n| {
            n.id != me
                && n.id != mine
                && n.flags.contains(NodeFlags::MASTER)
                && !n.flags.contains(NodeFlags::HANDSHAKE)
                && !n.ip.is_empty()
                && n.client_port != 0
                && (!n.flags.contains(NodeFlags::FAIL) || cluster.owns_any_slot(n.id))
        })
        .map(|n| (n.ip.clone(), n.client_port))
        .filter(|at| *at != here)
        .collect();
    targets.sort_unstable();
    targets.dedup();
    targets
}

/// Whether this node coordinates a search: in a cluster with other masters,
/// for a client (not a coordinator), and not inside a transaction or a
/// script, which hold the server's gates (a search there answers from this
/// node, and waits for no other: see `lanes`).
pub fn coordinates(ctx: &Ctx) -> bool {
    ctx.cluster.enabled
        && !crate::write_gate::held_by_this_thread()
        && !crate::command_gate::alone_on_this_thread()
        && !is_forwarded(ctx)
        && !others(ctx.cluster).is_empty()
}

fn encode(parts: &[&[u8]]) -> Vec<u8> {
    let owned: Vec<Vec<u8>> = parts.iter().map(|p| p.to_vec()).collect();
    crate::resp::write::encode_resp_command(&owned)
}

// ── The connections a coordinator asks the other masters over ────────────────
//
// A search used to dial each other master afresh, log in, and close the
// connection when the reply was in. The coordinator closed first, so every
// search left a socket per master in TIME_WAIT on the coordinator, and a few
// thousand searches a second used up its ephemeral ports (#723). They are
// kept open now, logged in, and reused.

/// How many idle connections to one master, opened as one login, are kept
/// for the next search, at least: as many as the node has command threads,
/// if that is more (see [`Pool::size_for`]). A burst of searches may open
/// more at once; those beyond this are closed when their search is done.
pub(crate) const POOL_IDLE_MAX: usize = 16;

/// What a kept connection was opened as: to where, logged in as whom, in
/// which database, over which setup of TLS between nodes. A connection is
/// reused only for the same key, so one logged in with `masteruser` and
/// `masterauth` as they were, or made with TLS files since replaced, is
/// never used once they change.
#[derive(Clone, PartialEq, Eq, Hash)]
struct PoolKey {
    host: String,
    port: u16,
    user: String,
    /// The password's SHA-256, not the password: a password no longer in
    /// use is not kept in memory for the pool's sake.
    password: [u8; 32],
    db: usize,
    /// [`crate::node_tls::generation`], when TLS between nodes is on.
    tls: Option<u64>,
}

impl PoolKey {
    fn new(host: &str, port: u16, credentials: &(String, String), db: usize) -> Self {
        use sha2::Digest;
        Self {
            host: host.to_string(),
            port,
            user: credentials.0.clone(),
            password: sha2::Sha256::digest(credentials.1.as_bytes()).into(),
            db,
            tls: crate::node_tls::cluster().then(crate::node_tls::generation),
        }
    }

    /// Whether `self` was logged in as `other` is: the same user, password
    /// and TLS setup, whatever the address and database.
    fn same_login(&self, other: &PoolKey) -> bool {
        self.user == other.user && self.password == other.password && self.tls == other.tls
    }
}

struct Conn {
    reader: BufReader<Box<dyn crate::node_tls::ReadWrite>>,
    /// The socket under `reader`, for its timeouts.
    socket: std::net::TcpStream,
    /// Whether the node is asked what it serves around each command: until
    /// it says it never answers that ([`never_says`]).
    says_served: bool,
}

/// Idle connections to the other masters, by what they were opened as. See
/// [`ask_once`] for when one is kept and when it is closed.
pub struct Pool {
    idle: parking_lot::Mutex<ahash::AHashMap<PoolKey, Vec<Conn>>>,
    /// How many idle connections are kept for one key.
    most: std::sync::atomic::AtomicUsize,
}

impl Default for Pool {
    fn default() -> Self {
        Self {
            idle: Default::default(),
            most: std::sync::atomic::AtomicUsize::new(POOL_IDLE_MAX),
        }
    }
}

impl Pool {
    /// Keep as many idle connections to a master as the node has command
    /// threads, each of which may be searching at once, or
    /// [`POOL_IDLE_MAX`] if that is more. Fewer, and a burst on a large
    /// host would open and close the difference every time.
    pub(crate) fn size_for(&self, threads: usize) {
        self.most.store(
            threads.max(POOL_IDLE_MAX),
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    fn most(&self) -> usize {
        self.most.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn take(&self, key: &PoolKey) -> Option<Conn> {
        self.idle.lock().get_mut(key).and_then(Vec::pop)
    }

    /// Keep `conn` for the next search, unless as many are kept already.
    fn put(&self, key: &PoolKey, conn: Conn) {
        let most = self.most();
        let extra = {
            let mut idle = self.idle.lock();
            let conns = idle.entry(key.clone()).or_default();
            if conns.len() < most {
                conns.push(conn);
                None
            } else {
                Some(conn)
            }
        };
        // Closed outside the lock.
        drop(extra);
    }

    /// Close the connections that are not to one of `targets`, or not
    /// logged in as `login` is: to a master forgotten, moved, or no longer
    /// a master, or opened with credentials or TLS files since changed. So
    /// what is kept never grows past [`Pool::size_for`] for each master
    /// there is now, and each database searched.
    fn keep_only(&self, targets: &[(String, u16)], login: &PoolKey) {
        let mut gone = Vec::new();
        {
            let mut idle = self.idle.lock();
            let stale: Vec<PoolKey> = idle
                .keys()
                .filter(|k| {
                    !k.same_login(login)
                        || !targets.iter().any(|(h, p)| *h == k.host && *p == k.port)
                })
                .cloned()
                .collect();
            for key in stale {
                gone.extend(idle.remove(&key));
            }
        }
        drop(gone);
    }

    /// How many connections are kept, to all masters.
    #[cfg(test)]
    fn idle(&self) -> usize {
        self.idle.lock().values().map(Vec::len).sum()
    }
}

/// How an exchange on a connection failed.
enum Failed {
    /// No byte of the reply came: the connection was found closed (a kept
    /// one, by the other node's restart, its `timeout`, or `CLIENT KILL`).
    /// The command did not run, or ran and said nothing; a search changes
    /// nothing, so it may be sent again.
    BeforeReply(String),
    /// Anything else: a timeout, an error after part of the reply, a reply
    /// that could not be read, a refused login.
    Other(String),
}

fn is_timeout(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// What a node is asked for what it serves. The word `-` where the other
/// `SYNCSLOTS` take a task's id.
const SERVED: [&[u8]; 4] = [b"CLUSTER", b"SYNCSLOTS", b"SERVED", b"-"];

/// Whether `reply` to [`SERVED`] says that the node will not answer it
/// whenever it is asked: it does not know it, or the user may not run it.
fn never_says(reply: &Reply) -> bool {
    matches!(reply, Reply::Error(e)
        if e.starts_with("NOPERM") || e.to_ascii_lowercase().contains("unknown"))
}

/// Send `out`, then `command`, on `conn`, and read the replies to the
/// `preamble` commands of `out`, which must not be errors, then the reply to
/// `command`, with what the node served around it if `around` asks for it and
/// the node says.
fn exchange(
    conn: &mut Conn,
    mut out: Vec<u8>,
    preamble: usize,
    command: &[u8],
    around: bool,
) -> Result<(Reply, Option<Around>), Failed> {
    let asked = around && conn.says_served;
    let served = encode(&SERVED);
    if asked {
        out.extend_from_slice(&served);
    }
    out.extend_from_slice(command);
    if asked {
        out.extend_from_slice(&served);
    }
    // The timeouts of every request, whichever connection it goes on.
    let _ = conn.socket.set_read_timeout(Some(TIMEOUT));
    let _ = conn.socket.set_write_timeout(Some(TIMEOUT));
    let writer = conn.reader.get_mut();
    if let Err(e) = writer.write_all(&out).and_then(|()| writer.flush()) {
        return Err(if is_timeout(&e) {
            Failed::Other(e.to_string())
        } else {
            Failed::BeforeReply(e.to_string())
        });
    }
    match conn.reader.fill_buf() {
        Ok([]) => return Err(Failed::BeforeReply("connection closed".into())),
        Ok(_) => {}
        Err(e) if is_timeout(&e) => return Err(Failed::Other(e.to_string())),
        Err(e) => return Err(Failed::BeforeReply(e.to_string())),
    }
    for _ in 0..preamble {
        if let Reply::Error(e) = read_reply(&mut conn.reader).map_err(Failed::Other)? {
            return Err(Failed::Other(e));
        }
    }
    let mut read = || read_reply(&mut conn.reader).map_err(Failed::Other);
    if !asked {
        return Ok((read()?, None));
    }
    let before = read()?;
    let reply = read()?;
    let after = read()?;
    if never_says(&before) || never_says(&after) {
        conn.says_served = false;
    }
    let around = before.text().zip(after.text()).and_then(|(before, after)| {
        let (served, _) = Served::decode(&before)?;
        let (still, moved) = Served::decode(&after)?;
        Some(Around {
            before: served,
            after: still,
            moved,
        })
    });
    Ok((reply, around))
}

/// A new connection to `host:port`, and what to send on it first: the
/// login, the name, and the database, before the command.
fn dial(
    host: &str,
    port: u16,
    credentials: &(String, String),
    db: usize,
) -> Result<(Conn, Vec<u8>, usize), String> {
    let addr = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut it| it.next())
        .ok_or("could not resolve")?;
    let (stream, socket) =
        crate::node_tls::connect_node(host, &addr, TIMEOUT).map_err(|e| e.to_string())?;
    let (user, password) = credentials;
    let mut out = Vec::new();
    let mut preamble = 0;
    if !password.is_empty() {
        out.extend(if user.is_empty() {
            // As the default user, by name: `AUTH <password>` is refused by a
            // node that has no password (#135), and with the name it logs in as
            // before.
            encode(&[b"AUTH", b"default", password.as_bytes()])
        } else {
            encode(&[b"AUTH", user.as_bytes(), password.as_bytes()])
        });
        preamble += 1;
    }
    out.extend(encode(&[b"CLIENT", b"SETNAME", FORWARDED.as_bytes()]));
    preamble += 1;
    // A cluster has database 0 only; SELECT would be one more command the
    // user these connections log in as must be allowed.
    if db != 0 {
        out.extend(encode(&[b"SELECT", db.to_string().as_bytes()]));
        preamble += 1;
    }
    let conn = Conn {
        reader: BufReader::new(stream),
        socket,
        says_served: true,
    };
    Ok((conn, out, preamble))
}

/// [`ask_once`]; and a master that does not have the index (added to the
/// cluster after it was created) is given it, and asked again.
#[allow(clippy::too_many_arguments)]
fn ask(
    pool: &Pool,
    host: &str,
    port: u16,
    credentials: &(String, String),
    db: usize,
    cmd: &[Vec<u8>],
    around: bool,
    definition: impl Fn() -> Option<Definition>,
) -> Result<(Reply, Option<Around>), String> {
    match ask_once(pool, host, port, credentials, db, cmd, around) {
        Err(e) if crate::commands::search::is_no_such_index(&e) => {
            // As it is here now: it may have been dropped, or dropped and
            // created anew, while the search waited for its turn.
            let Some((create, heard)) = definition() else {
                return Err(e);
            };
            crate::cluster::ddl::give(host, port, credentials, &create, &heard)?;
            log_info!("Cluster: gave {host}:{port} the definition of an index it lacked");
            ask_once(pool, host, port, credentials, db, cmd, around)
        }
        other => other,
    }
}

/// Send `cmd` to `host:port` and read its reply: on a kept connection if
/// there is one, else on a new one.
///
/// A connection goes back to the pool only once a whole reply has been
/// read off it, which leaves it ready for the next command; one that failed
/// in any way, timed out, or gave part of a reply is closed. A kept
/// connection found closed before any of the reply came is given up, and
/// the command is sent once more on a new one: searches change nothing, so
/// sending one twice is harmless. Nothing is sent again after part of a
/// reply.
fn ask_once(
    pool: &Pool,
    host: &str,
    port: u16,
    credentials: &(String, String),
    db: usize,
    cmd: &[Vec<u8>],
    around: bool,
) -> Result<(Reply, Option<Around>), String> {
    let key = PoolKey::new(host, port, credentials, db);
    let parts: Vec<&[u8]> = cmd.iter().map(Vec::as_slice).collect();
    let command = encode(&parts);
    if let Some(mut conn) = pool.take(&key) {
        match exchange(&mut conn, Vec::new(), 0, &command, around) {
            Ok(reply) => return done(pool, &key, conn, reply),
            // Closed here; sent again below.
            Err(Failed::BeforeReply(_)) => {}
            Err(Failed::Other(e)) => return Err(e),
        }
    }
    let (mut conn, out, preamble) = dial(host, port, credentials, db)?;
    match exchange(&mut conn, out, preamble, &command, around) {
        Ok(reply) => done(pool, &key, conn, reply),
        Err(Failed::BeforeReply(e) | Failed::Other(e)) => Err(e),
    }
}

/// The reply, read whole off `conn`; and `conn` back in the pool.
fn done(
    pool: &Pool,
    key: &PoolKey,
    conn: Conn,
    (reply, around): (Reply, Option<Around>),
) -> Result<(Reply, Option<Around>), String> {
    // A reply read whole leaves nothing behind it. Anything there would be
    // read as the next command's reply.
    let clean = conn.reader.buffer().is_empty();
    match reply {
        Reply::Error(e) => {
            // An error reply is a whole reply too, and the connection is as
            // good as before: unless it is no longer logged in.
            if clean && !e.starts_with("NOAUTH") && !e.starts_with("WRONGPASS") {
                pool.put(key, conn);
            }
            Err(e)
        }
        reply => {
            if clean {
                pool.put(key, conn);
            }
            Ok((reply, around))
        }
    }
}

/// The other masters' parts of the search [`begin`] asked them for, once this
/// node has read its own. An error if any of them could not answer: a search
/// of part of the data is not one of the whole.
///
/// `before` is what this node served before it read its part. If a slot moved
/// while the parts were read, the command is parked to be run again
/// ([`ask_again`]), and the error is a placeholder its caller returns, which no
/// client is sent.
pub fn fan_out(ctx: &mut Ctx, before: Served) -> Result<Vec<Reply>, String> {
    // Tests: held here, once this node's part is read.
    crate::aof::failpoint("search-part-read");
    let after = Served::now(ctx.cluster);
    let moved = ctx.cluster.slots.moved();
    let mut parts = vec![Some(Around {
        before,
        after,
        moved,
    })];
    let Some(mut pending) = Pending::take(ctx) else {
        return Err("ERR the other masters have not been asked".into());
    };
    let step = std::mem::replace(
        &mut pending.step,
        Step::Waiting(tokio::sync::oneshot::channel().0),
    );
    let Step::Reading {
        asked,
        parts: answers,
        nodes,
        _held,
    } = step
    else {
        return Err("ERR the other masters have not answered".into());
    };
    let mut replies = Vec::with_capacity(answers.len());
    let mut failed = Vec::new();
    // The nodes that own no slot and gave no part, and why; and the others.
    let mut gave_none = Vec::new();
    let mut answered = Vec::with_capacity(nodes.len());
    for (answer, at) in answers.into_iter().zip(&nodes) {
        if !matches!(answer, Ok((Reply::Error(_), _))) {
            answered.push(at);
        }
        match answer {
            Ok((Reply::Error(why), around)) => {
                gave_none.push(why);
                parts.push(around);
            }
            Ok((reply, around)) => {
                replies.push((parts.len(), reply));
                parts.push(around);
            }
            Err(e) => failed.push(e),
        }
    }
    let (began, waited) = (pending.began, pending.waited);
    if failed.is_empty() {
        let assigned = &ServedTable::now(ctx.cluster).assigned;
        let moving = judge(&parts, assigned, asked.elapsed()) == Parts::Moving;
        // Of those that gave no part, one may have slots that this node has not
        // heard of; or it was replaced meanwhile, by one that was not asked.
        let lacking = !gave_none.is_empty()
            && (may_lack_a_slot(&parts, assigned, moving)
                || !every_owner_asked(ctx.cluster, &answered));
        if moving || lacking {
            if let Some(parked) = ask_again(ctx, pending) {
                return Err(parked);
            }
            if lacking {
                failed = gave_none;
            } else {
                say_answered_while_moving();
            }
        }
    }
    count_wait(ctx, began, waited);
    if failed.is_empty() {
        let repeated = repeated(&parts, &nodes, |(host, port)| {
            ctx.cluster.owns_slots_at(host, *port)
        });
        Ok(replies
            .into_iter()
            .filter(|(part, _)| !repeated.contains(part))
            .map(|(_, reply)| reply)
            .collect())
    } else {
        Err(could_not_be_answered(&failed))
    }
}

/// A search is counted by the dispatch that replies, with the time that one
/// takes. How long it was parked before (`waited`, from `began`) is added here
/// to what `INFO commandstats`, `LATENCY` and the slow log have for it.
fn count_wait(ctx: &Ctx, began: Instant, waited: Duration) {
    PROFILED.with_borrow(|profiled| {
        let cmd: Vec<&[u8]> = match profiled {
            Some(cmd) => cmd.iter().map(Vec::as_slice).collect(),
            None => ctx.cmd.clone(),
        };
        let name = String::from_utf8_lossy(cmd[0]).to_ascii_uppercase();
        crate::cmdstats::add_time(&name, waited);
        let whole = began.elapsed();
        crate::latency::note_command(ctx.latency, &name, whole);
        // Slow by this dispatch alone, the connection logs it.
        let slow = Duration::from_micros(ctx.slowlog.threshold_us());
        if whole >= slow && whole - waited < slow {
            let client = ctx.client_registry.get(ctx.client_id);
            let client = client.map(|c| c.name.clone()).unwrap_or_default();
            let us = whole.as_micros() as u64;
            ctx.slowlog.record(&cmd, us, ctx.peer_addr, client);
        }
    });
}

thread_local! {
    static PROFILED: std::cell::RefCell<Option<Vec<Vec<u8>>>> =
        const { std::cell::RefCell::new(None) };
}

/// Held by `FT.PROFILE` while it runs the search it profiles: the command its
/// client sent.
pub struct Profiled;

impl Profiled {
    pub fn of(cmd: &[&[u8]]) -> Self {
        PROFILED.set(Some(cmd.iter().map(|arg| arg.to_vec()).collect()));
        Self
    }
}

impl Drop for Profiled {
    fn drop(&mut self) {
        PROFILED.set(None);
    }
}

/// The `FT.CREATE` of an index, and the drops of that name before it.
type Definition = (Vec<Vec<u8>>, Vec<u64>);

/// What the other masters are asked, and as whom.
struct Asker {
    cluster: Arc<ClusterState>,
    credentials: (String, String),
    db: usize,
    cmd: Vec<Vec<u8>>,
    /// Whether what each serves is asked around it.
    around: bool,
    /// The index, for a master that lacks it.
    index: Option<(crate::vector::IndexStore, String)>,
}

impl Asker {
    /// For `cmd`, or for what they serve alone.
    fn new(ctx: &Ctx, cmd: Option<&[Vec<u8>]>) -> Self {
        let index = cmd.and_then(|cmd| cmd.get(1)).map(|name| {
            let name = String::from_utf8_lossy(name).into_owned();
            (Arc::clone(ctx.index_store), name)
        });
        Self {
            cluster: Arc::clone(ctx.cluster),
            credentials: ctx.repl_state.master_credentials(),
            db: *ctx.selected_db,
            cmd: match cmd {
                Some(cmd) => cmd.to_vec(),
                None => SERVED.iter().map(|word| word.to_vec()).collect(),
            },
            around: cmd.is_some(),
            index,
        }
    }

    /// The definition of the index searched, as it is now.
    fn definition(&self) -> Option<Definition> {
        let (indexes, name) = self.index.as_ref()?;
        let store = indexes.read();
        let real = crate::vector::alias_target(&store, name);
        let name = real.as_ref().unwrap_or(name);
        store
            .get(name)
            .map(|def| (def.create_args(), indexes.drops_of(name)))
    }

    fn login(&self) -> PoolKey {
        PoolKey::new("", 0, &self.credentials, self.db)
    }

    /// On a thread of a lane.
    fn ask(&self, (host, port): &At) -> Result<Answer, String> {
        ask(
            &self.cluster.search_pool,
            host,
            *port,
            &self.credentials,
            self.db,
            &self.cmd,
            self.around,
            || self.definition(),
        )
        .or_else(|e| {
            let why = format!("{host}:{port}: {e}");
            // It is asked because a slot may have come to it that this node
            // has not heard of (which its old owner says, `judge`). If not,
            // it has no part, and nothing is held up by why it gave none: a
            // master replaced by its replica is one until it is heard to
            // follow it. The one that owns the slots now is to have been
            // asked, then (`every_owner_asked`).
            if self.around && !self.cluster.owns_slots_at(host, *port) {
                return Ok((Reply::Error(why), Some(Around::nothing())));
            }
            Err(why)
        })
    }
}

/// The parameter a coordinator adds to what it asks a master, to be told
/// whether that master's part ran out of time. A parameter, because every
/// version takes `PARAMS` anywhere in FT.SEARCH and FT.AGGREGATE, and one
/// the query does not use changes nothing: a master from before the flag
/// ignores it, and answers in the shape it always did.
const TIMEOUT_FLAG_PARAM: &[u8] = b"__kividb_timeout_flag";
const SCORES_MATTER_PARAM: &[u8] = b"__kividb_scores_matter";
/// A coordinator that holds numbers as numbers (see `aggregate_pipeline::
/// number_value`) tells the masters it can take them as they are held; a
/// master that was not told sends their text, as an earlier version did.
const HELD_NUMBERS_PARAM: &[u8] = b"__kividb_held_numbers";

pub fn ask_for_held_numbers(cmd: &mut Vec<Vec<u8>>) {
    cmd.extend([
        b"PARAMS".to_vec(),
        b"2".to_vec(),
        HELD_NUMBERS_PARAM.to_vec(),
        b"1".to_vec(),
    ]);
}

pub fn wants_held_numbers(cmd: &[&[u8]]) -> bool {
    cmd.windows(4).any(|w| {
        w[0].eq_ignore_ascii_case(b"PARAMS")
            && w[1] == b"2"
            && w[2] == HELD_NUMBERS_PARAM
            && w[3] == b"1"
    })
}

pub fn ask_for_scores_matter(cmd: &mut Vec<Vec<u8>>, matters: bool) {
    cmd.extend([
        b"PARAMS".to_vec(),
        b"2".to_vec(),
        SCORES_MATTER_PARAM.to_vec(),
        if matters {
            b"1".to_vec()
        } else {
            b"0".to_vec()
        },
    ]);
}

pub fn scores_matter(cmd: &[&[u8]]) -> Option<bool> {
    let mut hint = None;
    let mut i = 0;
    while i + 1 < cmd.len() {
        if !cmd[i].eq_ignore_ascii_case(b"PARAMS") {
            i += 1;
            continue;
        }
        let n = std::str::from_utf8(cmd[i + 1])
            .ok()
            .and_then(|n| n.parse::<usize>().ok());
        let Some(n) = n else {
            i += 1;
            continue;
        };
        let start = i + 2;
        let end = start.saturating_add(n).min(cmd.len());
        let (pairs, _) = cmd[start..end].as_chunks::<2>();
        for pair in pairs {
            if pair[0] == SCORES_MATTER_PARAM {
                hint = Some(pair[1] != b"0");
            }
        }
        i = end;
    }
    hint
}

/// Ask the masters for their timeout flag: `PARAMS 2 <name> 1`, last.
pub fn ask_for_timeout_flag(cmd: &mut Vec<Vec<u8>>) {
    cmd.extend([
        b"PARAMS".to_vec(),
        b"2".to_vec(),
        TIMEOUT_FLAG_PARAM.to_vec(),
        b"1".to_vec(),
    ]);
}

/// Whether a coordinator asked this master for its timeout flag (see
/// [`ask_for_timeout_flag`]).
pub fn wants_timeout_flag(cmd: &[&[u8]]) -> bool {
    matches!(
        cmd,
        [.., params, two, name, one]
            if params.eq_ignore_ascii_case(b"PARAMS")
                && *two == b"2"
                && *name == TIMEOUT_FLAG_PARAM
                && *one == b"1"
    )
}

/// A master's FT.SEARCH reply to a coordinator that asked for the flag:
/// the RESP2 page, then whether that master's scan ran out of time.
pub fn encode_search(page: Vec<u8>, timed_out: bool) -> Vec<u8> {
    use crate::resp::write::{resp_array, resp_integer};
    resp_array(vec![page, resp_integer(i64::from(timed_out))])
}

/// The page and timeout flag in a master's reply to [`encode_search`]. A
/// master from before the flag answers with the page alone, which begins
/// with its total, an integer, where the flagged reply begins with the
/// page, an array: that page did not time out.
pub fn decode_search(reply: Reply) -> Result<(Reply, bool), String> {
    match reply {
        Reply::Array(mut items) if matches!(items.as_slice(), [Reply::Array(_), Reply::Int(_)]) => {
            let timed_out = matches!(items.pop(), Some(Reply::Int(n)) if n != 0);
            Ok((items.remove(0), timed_out))
        }
        Reply::Array(items) if matches!(items.first(), Some(Reply::Int(_))) => {
            Ok((Reply::Array(items), false))
        }
        _ => Err("ERR a master answered the search with something else".into()),
    }
}

/// The rows of an aggregation, as a master sends them to its coordinator:
/// every column of every row, then, if the coordinator asked for it (see
/// [`ask_for_timeout_flag`]), whether that master's scan ran out of time.
pub fn encode_rows(
    rows: &[ahash::AHashMap<String, String>],
    timed_out: Option<bool>,
    held_numbers: bool,
) -> Vec<u8> {
    use crate::resp::write::{resp_array, resp_bulk_str, resp_integer};
    let body = resp_array(
        rows.iter()
            .map(|row| {
                resp_array(
                    row.iter()
                        .flat_map(|(k, v)| {
                            let value = if held_numbers {
                                std::borrow::Cow::Borrowed(v.as_str())
                            } else {
                                crate::commands::aggregate_pipeline::text_of(v)
                            };
                            [resp_bulk_str(k), resp_bulk_str(&value)]
                        })
                        .collect(),
                )
            })
            .collect(),
    );
    match timed_out {
        Some(timed_out) => resp_array(vec![body, resp_integer(i64::from(timed_out))]),
        None => body,
    }
}

/// The rows and timeout flag in a master's reply to [`encode_rows`]. A
/// master from before the flag sends the rows alone: an array of arrays,
/// where the flagged reply ends with an integer. Those rows did not time
/// out.
pub fn decode_rows(reply: Reply) -> (Vec<ahash::AHashMap<String, String>>, bool) {
    let (rows, timed_out) = match reply {
        Reply::Array(mut wrap) if matches!(wrap.as_slice(), [Reply::Array(_), Reply::Int(_)]) => {
            let timed_out = matches!(wrap.pop(), Some(Reply::Int(n)) if n != 0);
            (wrap.remove(0), timed_out)
        }
        rows => (rows, false),
    };
    let rows = match rows {
        Reply::Array(rows) => rows
            .into_iter()
            .filter_map(|row| match row {
                Reply::Array(cells) => Some(
                    cells
                        .chunks(2)
                        .filter_map(|pair| Some((pair.first()?.text()?, pair.get(1)?.text()?)))
                        .collect(),
                ),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    (rows, timed_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for another master: it answers each command with an
    /// array holding the number of connections it has accepted, and can
    /// close every connection it has, as `CLIENT KILL` or a restart would.
    struct Peer {
        port: u16,
        accepted: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        open: std::sync::Arc<parking_lot::Mutex<Vec<std::net::TcpStream>>>,
    }

    impl Peer {
        fn start() -> Self {
            use std::sync::atomic::Ordering;
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let accepted = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let open = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
            let (count, streams) = (accepted.clone(), open.clone());
            crate::cpus::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { return };
                    stream.set_nodelay(true).unwrap();
                    let n = count.fetch_add(1, Ordering::SeqCst) + 1;
                    streams.lock().push(stream.try_clone().unwrap());
                    crate::cpus::spawn(move || {
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        while let Ok(Reply::Array(cmd)) = read_reply(&mut reader) {
                            let name = cmd.first().and_then(Reply::text).unwrap_or_default();
                            let reply = if name.eq_ignore_ascii_case("FT.SEARCH") {
                                format!("*1\r\n:{n}\r\n")
                            } else {
                                "+OK\r\n".to_string()
                            };
                            if writer.write_all(reply.as_bytes()).is_err() {
                                return;
                            }
                        }
                    });
                }
            });
            Peer {
                port,
                accepted,
                open,
            }
        }

        fn accepted(&self) -> usize {
            self.accepted.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn close_all(&self) {
            for stream in self.open.lock().drain(..) {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        }
    }

    fn search() -> Vec<Vec<u8>> {
        vec![b"FT.SEARCH".to_vec(), b"idx".to_vec(), b"*".to_vec()]
    }

    /// Searches reuse one connection; one closed while kept is replaced
    /// and the search sent again on the new one; a change of credentials
    /// opens a new one and the old is closed; the pool keeps at most
    /// [`POOL_IDLE_MAX`] to a master (#723).
    #[test]
    fn searches_reuse_a_kept_connection_and_survive_its_closing() {
        let peer = Peer::start();
        let pool = Pool::default();
        let open = (String::new(), String::new());
        let at = |reply: Reply| match reply {
            Reply::Array(items) => match items.as_slice() {
                [Reply::Int(n)] => *n as usize,
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        for _ in 0..200 {
            let (reply, _) =
                ask_once(&pool, "127.0.0.1", peer.port, &open, 0, &search(), true).unwrap();
            assert_eq!(at(reply), 1);
        }
        assert_eq!(peer.accepted(), 1);
        assert_eq!(pool.idle(), 1);

        // Closed by the other node while kept: sent again on a new one.
        peer.close_all();
        let (reply, _) =
            ask_once(&pool, "127.0.0.1", peer.port, &open, 0, &search(), true).unwrap();
        assert_eq!(at(reply), 2);
        assert_eq!(peer.accepted(), 2);
        assert_eq!(pool.idle(), 1);

        // New credentials: a new connection, never the old one.
        let changed = ("internal".to_string(), "s3cret".to_string());
        let (reply, _) =
            ask_once(&pool, "127.0.0.1", peer.port, &changed, 0, &search(), true).unwrap();
        assert_eq!(at(reply), 3);
        assert_eq!(pool.idle(), 2);
        let targets = [("127.0.0.1".to_string(), peer.port)];
        pool.keep_only(&targets, &PoolKey::new("", 0, &changed, 0));
        assert_eq!(pool.idle(), 1);
        // A master no longer among the targets: nothing kept for it.
        pool.keep_only(&[], &PoolKey::new("", 0, &changed, 0));
        assert_eq!(pool.idle(), 0);

        // No more than POOL_IDLE_MAX kept, however many were open at once.
        let key = PoolKey::new("127.0.0.1", peer.port, &open, 0);
        for _ in 0..POOL_IDLE_MAX + 4 {
            let (conn, _, _) = dial("127.0.0.1", peer.port, &open, 0).unwrap();
            pool.put(&key, conn);
        }
        assert_eq!(pool.idle(), POOL_IDLE_MAX);

        // As many as the node has command threads, where that is more.
        pool.size_for(2);
        assert_eq!(pool.most(), POOL_IDLE_MAX);
        pool.size_for(30);
        assert_eq!(pool.most(), 30);
        for _ in 0..20 {
            let (conn, _, _) = dial("127.0.0.1", peer.port, &open, 0).unwrap();
            pool.put(&key, conn);
        }
        assert_eq!(pool.idle(), 30);
    }

    fn served(gains: u64, ranges: &str) -> Served {
        let text = format!("{gains} {ranges}");
        Served::decode(text.trim_end()).unwrap().0
    }

    /// What a node says it serves is read back as it is, and follows its
    /// slot table.
    #[test]
    fn what_a_node_serves_survives_the_trip() {
        let cluster = ClusterState::new_enabled(None, 15000);
        let me = cluster.myself();
        let says = |want: &str| {
            let text = Served::answer(&cluster);
            assert_eq!(text, format!("{}{want}", cluster.slots.gains()));
            assert_eq!(Served::decode(&text).unwrap().0, Served::now(&cluster));
            assert_eq!(*Served::now(&cluster).slots, served_slots(&cluster));
        };
        says("");
        for (slots, want) in [
            (0..=0, " 0-0"),
            (2..=5460, " 0-0 2-5460"),
            (16383..=16383, " 0-0 2-5460 16383-16383"),
            (0..=16383, " 0-16383"),
        ] {
            for slot in slots {
                cluster.slots.write()[slot] = Some(me);
            }
            says(want);
        }
        cluster.slots.write()[1] = Some([b'f'; 40]);
        says(" 0-0 2-16383");
        for bad in [
            "",
            "OK",
            "1 5",
            "1 5-4",
            "1 0-16384",
            "1 0-1  3-4",
            "1 0-1 moved 5",
            "1 0-1 moved 5-5",
            "1 0-1 moved 9:5-4",
        ] {
            assert!(Served::decode(bad).is_none(), "{bad:?}");
        }
    }

    /// A slot that moves here or away is said to have, and one that comes
    /// here is told from one that was here all along; a slot given up,
    /// assigned or about to be imported is not on the move, and an import
    /// that begins is no gain.
    #[test]
    fn only_a_slot_that_changes_owners_is_on_the_move() {
        let cluster = ClusterState::new_enabled(None, 15000);
        let me = cluster.myself();
        let other = [b'f'; 40];
        cluster.nodes.write().insert(
            other,
            crate::cluster::ClusterNode::new(other, String::new(), 0, 0),
        );
        let moved = || {
            let mut slots: Vec<u16> = cluster
                .slots
                .moved()
                .into_iter()
                .flat_map(|(_, ranges)| ranges)
                .flat_map(|(start, end)| start..=end)
                .collect();
            slots.sort_unstable();
            slots.dedup();
            slots
        };
        cluster.claim_slots(&[1, 2, 3]).unwrap();
        cluster.slots.write()[9] = Some(other);
        cluster.release_slots(&[1]).unwrap();
        let before = Served::now(&cluster);
        cluster.set_importing(9, other).unwrap();
        cluster.slot_deletions.came_here([9]);
        assert_eq!(before, Served::now(&cluster));
        assert_eq!(moved(), Vec::<u16>::new());

        cluster.finalize_slot(2, other).unwrap();
        assert_eq!(moved(), [2]);
        cluster.finalize_slot(2, me).unwrap();
        assert_eq!(before.slots, Served::now(&cluster).slots);
        assert_ne!(before, Served::now(&cluster), "left and came back");
        assert_eq!(cluster.hand_over_slots([3].into_iter(), other), [3]);
        cluster.take_over_slots([9].into_iter()).unwrap();
        assert_eq!(moved(), [2, 3, 9]);
        let answer = Served::answer(&cluster);
        assert!(answer.contains(" 2-2 9-9 moved "), "{answer}");
        assert!(answer.ends_with(":9-9"), "{answer}");
        let (served, said) = Served::decode(&answer).unwrap();
        assert_eq!(served, Served::now(&cluster));
        let said: Vec<_> = said.into_iter().flat_map(|(_, ranges)| ranges).collect();
        assert_eq!(said, [(2, 2), (2, 2), (3, 3), (9, 9)]);
        assert_eq!(cluster.flush_slots(), 2);
        assert_eq!(moved(), [2, 3, 9]);
    }

    /// The parts of a search are read again only for a slot that moved: one
    /// that did during a part, or that two nodes answered for, or none, by
    /// the word of a node it moved from or to.
    #[test]
    fn parts_are_read_again_only_for_a_slot_that_moved() {
        let ago = std::cell::Cell::new(Duration::ZERO);
        let part = |ranges: &str, moved: std::ops::Range<u16>| {
            let slots = moved.map(|slot| (slot, slot)).collect();
            Some(Around {
                before: served(1, ranges),
                after: served(1, ranges),
                moved: vec![(ago.get(), slots)],
            })
        };
        let still = |ranges: &str| part(ranges, 0..0);
        let assigned = served(0, "0-16383").slots;
        let over = Duration::from_millis(500);
        let judge = |parts: &[Option<Around>]| judge(parts, &assigned, over);
        assert_eq!(judge(&[still("0-99"), still("100-16383")]), Parts::Whole);
        // On the move, and known to both.
        let parts = [part("0-99", 100..101), part("100-16383", 100..101)];
        assert_eq!(judge(&parts), Parts::Whole);
        // Two nodes answer for slot 100, or none does.
        let parts = [still("0-100"), part("100-16383", 100..101)];
        assert_eq!(judge(&parts), Parts::Moving);
        let parts = [part("0-99", 100..101), still("101-16383")];
        assert_eq!(judge(&parts), Parts::Moving);
        // The same, and slot 100 did not move: slots an owner gave up, or
        // left with a master no more asked. Another did, which fits.
        let parts = [still("0-100"), part("100-16383", 7..8)];
        assert_eq!(judge(&parts), Parts::Whole);
        let parts = [part("0-99", 7..8), still("101-16383")];
        assert_eq!(judge(&parts), Parts::Whole);
        // A slot that left during a part, and one that left and came back.
        for after in [served(1, "0-98"), served(2, "0-99")] {
            let part = Some(Around {
                before: served(1, "0-99"),
                after,
                moved: Vec::new(),
            });
            assert_eq!(judge(&[part, still("100-16383")]), Parts::Moving);
        }
        // A node that does not say: the others' parts are still compared.
        assert_eq!(judge(&[part("0-99", 200..201), None]), Parts::Whole);
        let parts = [still("0-100"), None, part("100-200", 100..101)];
        assert_eq!(judge(&parts), Parts::Moving);
        // Both nodes know by now that it moved: another reason, or it moved
        // while the parts were read.
        ago.set(MOVED_LATELY + over + Duration::from_millis(1));
        let parts = [still("0-100"), part("100-16383", 100..101)];
        assert_eq!(judge(&parts), Parts::Whole);
        ago.set(MOVED_LATELY + over);
        let parts = [still("0-100"), part("100-16383", 100..101)];
        assert_eq!(judge(&parts), Parts::Moving);
    }

    /// With a node that gave no part, the others are to answer for every slot.
    #[test]
    fn a_slot_nobody_answered_for_is_noticed() {
        let part = |before: &str, after: &str| {
            Some(Around {
                before: served(1, before),
                after: served(1, after),
                moved: Vec::new(),
            })
        };
        let none = || Some(Around::nothing());
        let assigned = served(0, "0-16383").slots;
        let lacks = |parts: &[Option<Around>], moving| may_lack_a_slot(parts, &assigned, moving);
        let rest = || part("100-16383", "100-16383");
        // Its old owner answers for slot 99 still, or has given it to the node
        // that gave no part, before its own part was read or meanwhile.
        for moving in [false, true] {
            assert!(!lacks(&[part("0-99", "0-99"), rest(), none()], moving));
            assert!(lacks(&[part("0-98", "0-98"), rest(), none()], moving));
            assert!(lacks(&[part("0-99", "0-98"), rest(), none()], moving));
            // One that does not say.
            assert_eq!(lacks(&[None, rest(), none()], moving), moving);
        }
        let known = served(0, "0-98 100-16383").slots;
        let parts = [part("0-98", "0-98"), rest(), none()];
        assert!(!may_lack_a_slot(&parts, &known, false), "no slot's owner");
    }

    /// A part is left out if its node owns no slot here and the others answer
    /// for all of its slots; one of two that repeat each other stays.
    #[test]
    fn a_part_that_repeats_the_others_is_left_out() {
        // This node's own part, and those of the nodes at these ports, of
        // which those up to 10 own slots.
        let repeated = |own: &str, others: &[(u16, &str)]| {
            let mut parts = vec![own];
            parts.extend(others.iter().map(|(_, ranges)| *ranges));
            let parts: Vec<Option<Around>> = parts
                .into_iter()
                .map(|ranges| {
                    (ranges != "?").then(|| Around {
                        before: served(1, ranges),
                        after: served(1, ranges),
                        moved: Vec::new(),
                    })
                })
                .collect();
            let nodes: Vec<At> = others.iter().map(|(at, _)| ("h".into(), *at)).collect();
            repeated(&parts, &nodes, |(_, port)| *port <= 10)
        };
        assert!(repeated("0-99", &[(1, "100-16383")]).is_empty());
        let others = [
            (11, "0-99"),
            (1, "100-16383"),
            (12, "200-300"),
            (13, ""),
            (14, "?"),
        ];
        assert_eq!(repeated("0-99", &others[..2]), [1]);
        assert_eq!(repeated("0-99", &others), [1, 3]);
        // Slot 100 is answered for by it alone.
        assert!(repeated("0-99", &[(11, "50-100"), (1, "101-16383")]).is_empty());
        // Two that own slots here, and two that do not.
        assert!(repeated("0-99", &[(1, "0-16383"), (2, "100-16383")]).is_empty());
        let others = [(11, "100-16383"), (12, "100-16383")];
        assert_eq!(repeated("0-99", &others), [1]);
    }

    /// A node that is busy once is asked again what it serves; one that does
    /// not know the question, or may not be asked it, is not.
    #[test]
    fn only_a_node_that_never_says_what_it_serves_is_not_asked_again() {
        for (first, asked_again) in [
            ("-BUSY KiviDB is busy running a script", true),
            ("-LOADING loading the dataset in memory", true),
            ("-ERR unknown CLUSTER SYNCSLOTS subcommand 'SERVED'", false),
            ("-ERR unknown command 'CLUSTER'", false),
            ("-NOPERM this user may not run 'cluster'", false),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            crate::cpus::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let mut writer = stream.try_clone().unwrap();
                let mut reader = BufReader::new(stream);
                let mut said = 0;
                while let Ok(Reply::Array(cmd)) = read_reply(&mut reader) {
                    let reply = match cmd[0].text().as_deref() {
                        Some("CLUSTER") => {
                            said += 1;
                            if said == 1 {
                                format!("{first}\r\n")
                            } else {
                                "$6\r\n1 0-99\r\n".into()
                            }
                        }
                        Some("CLIENT") => "+OK\r\n".into(),
                        _ => format!("*1\r\n:{said}\r\n"),
                    };
                    if writer.write_all(reply.as_bytes()).is_err() {
                        return;
                    }
                }
            });
            let pool = Pool::default();
            let open = (String::new(), String::new());
            let ask = || ask_once(&pool, "127.0.0.1", port, &open, 0, &search(), true).unwrap();
            assert!(ask().1.is_none(), "{first}");
            assert_eq!(ask().1.is_some(), asked_again, "{first}");
        }
    }

    #[test]
    fn a_login_is_told_apart_by_user_password_and_tls() {
        let a = PoolKey::new("h", 1, &("u".into(), "p".into()), 0);
        assert!(a.same_login(&PoolKey::new("x", 2, &("u".into(), "p".into()), 3)));
        assert!(!a.same_login(&PoolKey::new("h", 1, &("u".into(), "q".into()), 0)));
        assert!(!a.same_login(&PoolKey::new("h", 1, &("v".into(), "p".into()), 0)));
        let mut tls = a.clone();
        tls.tls = Some(7);
        assert!(!a.same_login(&tls));
        assert!(a != PoolKey::new("h", 1, &("u".into(), "p".into()), 1));
    }

    #[test]
    fn replies_are_read_whole_and_rows_survive_the_trip() {
        let reply = parse_reply(b"*3\r\n:2\r\n$3\r\nabc\r\n*2\r\n$-1\r\n+OK\r\n").unwrap();
        let Reply::Array(items) = reply else { panic!() };
        assert!(matches!(items[0], Reply::Int(2)));
        assert_eq!(items[1].text().as_deref(), Some("abc"));

        let mut row = ahash::AHashMap::new();
        row.insert("__key".to_string(), "doc:1".to_string());
        row.insert("price".to_string(), "10".to_string());
        let (back, timed_out) =
            decode_rows(parse_reply(&encode_rows(&[row.clone()], Some(false), true)).unwrap());
        assert_eq!(back, vec![row.clone()]);
        assert!(!timed_out);

        let (empty, timed_out) =
            decode_rows(parse_reply(&encode_rows(&[], Some(true), true)).unwrap());
        assert!(empty.is_empty());
        assert!(timed_out);

        let page = crate::resp::write::resp_array(vec![crate::resp::write::resp_integer(2)]);
        let (inner, timed_out) =
            decode_search(parse_reply(&encode_search(page, true)).unwrap()).unwrap();
        assert!(timed_out);
        let Reply::Array(items) = inner else { panic!() };
        assert!(matches!(items[0], Reply::Int(2)));
    }

    /// A master from before the timeout flag answers with the page or the
    /// rows alone: read as not timed out, in every shape they take.
    #[test]
    fn a_reply_without_the_flag_is_one_that_did_not_time_out() {
        use crate::resp::write::{resp_array, resp_bulk_str, resp_integer};
        // Pages: none found; a key and its score; one with its fields too.
        for page in [
            resp_array(vec![resp_integer(0)]),
            resp_array(vec![
                resp_integer(1),
                resp_bulk_str("doc:1"),
                resp_bulk_str("1"),
            ]),
            resp_array(vec![
                resp_integer(7),
                resp_bulk_str("doc:1"),
                resp_bulk_str("0.5"),
                resp_array(vec![resp_bulk_str("t"), resp_bulk_str("hello")]),
            ]),
        ] {
            let alone = parse_reply(&page).unwrap();
            let (inner, timed_out) = decode_search(alone.clone()).unwrap();
            assert!(!timed_out);
            assert_eq!(format!("{inner:?}"), format!("{alone:?}"));
            // The same page with the flag is told apart from it.
            let (flagged, timed_out) =
                decode_search(parse_reply(&encode_search(page, true)).unwrap()).unwrap();
            assert!(timed_out);
            assert_eq!(format!("{flagged:?}"), format!("{alone:?}"));
        }
        assert!(decode_search(Reply::Simple("OK".into())).is_err());
        assert!(decode_search(Reply::Array(vec![Reply::Bulk(Some(b"x".to_vec()))])).is_err());

        // Rows: none, one, two.
        let mut row = ahash::AHashMap::new();
        row.insert("__key".to_string(), "doc:1".to_string());
        for rows in [vec![], vec![row.clone()], vec![row.clone(), row.clone()]] {
            let (back, timed_out) =
                decode_rows(parse_reply(&encode_rows(&rows, None, true)).unwrap());
            assert_eq!(back, rows);
            assert!(!timed_out);
            let (back, timed_out) =
                decode_rows(parse_reply(&encode_rows(&rows, Some(true), true)).unwrap());
            assert_eq!(back, rows);
            assert!(timed_out);
        }
    }

    #[test]
    fn only_a_coordinator_that_asks_is_told_whether_a_part_timed_out() {
        let asks = |cmd: &[Vec<u8>]| -> bool {
            let parts: Vec<&[u8]> = cmd.iter().map(Vec::as_slice).collect();
            wants_timeout_flag(&parts)
        };
        let mut cmd: Vec<Vec<u8>> = vec![b"FT.SEARCH".to_vec(), b"idx".to_vec(), b"*".to_vec()];
        assert!(!asks(&cmd));
        cmd.extend([
            b"PARAMS".to_vec(),
            b"2".to_vec(),
            b"a".to_vec(),
            b"1".to_vec(),
        ]);
        assert!(!asks(&cmd));
        ask_for_timeout_flag(&mut cmd);
        assert!(asks(&cmd));
    }

    /// A master sends a number as it is held only to a coordinator that
    /// asked: another (an earlier version, which takes a value for text) is
    /// sent the text Redis writes.
    #[test]
    fn numbers_are_held_only_for_a_coordinator_that_asks() {
        use crate::commands::aggregate_pipeline::number_value;
        let held = number_value(2.0 / 3.0);
        let row: ahash::AHashMap<String, String> = [
            ("n".to_string(), held.clone()),
            ("t".to_string(), "text".to_string()),
        ]
        .into_iter()
        .collect();
        let (asked, _) =
            decode_rows(parse_reply(&encode_rows(std::slice::from_ref(&row), None, true)).unwrap());
        assert_eq!(asked, vec![row.clone()]);
        let (plain, _) = decode_rows(parse_reply(&encode_rows(&[row], None, false)).unwrap());
        assert_eq!(plain[0]["n"], "0.666666666667");
        assert_eq!(plain[0]["t"], "text");

        let mut cmd: Vec<Vec<u8>> = vec![b"FT.AGGREGATE".to_vec(), b"idx".to_vec(), b"*".to_vec()];
        let wants = |cmd: &[Vec<u8>]| {
            let parts: Vec<&[u8]> = cmd.iter().map(Vec::as_slice).collect();
            wants_held_numbers(&parts)
        };
        assert!(!wants(&cmd));
        ask_for_held_numbers(&mut cmd);
        ask_for_timeout_flag(&mut cmd);
        assert!(wants(&cmd));
    }

    #[test]
    fn only_a_coordinator_that_asks_says_whether_scores_are_needed() {
        let hint = |cmd: &[Vec<u8>]| -> Option<bool> {
            let parts: Vec<&[u8]> = cmd.iter().map(Vec::as_slice).collect();
            scores_matter(&parts)
        };
        let mut cmd: Vec<Vec<u8>> = vec![b"FT.SEARCH".to_vec(), b"idx".to_vec(), b"*".to_vec()];
        assert_eq!(hint(&cmd), None);
        ask_for_scores_matter(&mut cmd, false);
        assert_eq!(hint(&cmd), Some(false));
        ask_for_timeout_flag(&mut cmd);
        assert_eq!(hint(&cmd), Some(false));
        assert_eq!(
            hint(&[
                b"FT.SEARCH".to_vec(),
                b"idx".to_vec(),
                b"*".to_vec(),
                b"PARAMS".to_vec(),
                b"2".to_vec(),
                SCORES_MATTER_PARAM.to_vec(),
                b"1".to_vec(),
            ]),
            Some(true)
        );
    }
}
