use ahash::AHashMap;
use parking_lot::RwLock;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

static NEXT_CLIENT_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_client_id() -> u64 {
    NEXT_CLIENT_ID.fetch_add(1, Ordering::Relaxed)
}

/// A monotonic clock the whole process shares, started at first use. Idle
/// time is measured against it, not the wall clock, so `idle=` cannot jump
/// when the system clock is set back or forwards.
static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Whole seconds since the process's monotonic epoch. Non-decreasing.
fn now_seconds() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_secs()
}

/// A handle the server loop holds to detect a CLIENT KILL.
/// When the kill command fires, the Receiver resolves and the loop breaks.
pub type KillRx = oneshot::Receiver<()>;

/// What a connection was last asked to do, for `CLIENT LIST`'s `cmd=` and
/// `db=`.
///
/// Written by the connection on every command, so it has to cost next to
/// nothing: a few words stored without a lock. The registry — one lock for
/// every worker thread — is not touched. Read only to list the clients; a
/// reader that catches the connection between two commands may see the name
/// of one with the subcommand of the other, and that is all that can go
/// wrong.
#[derive(Debug, Default)]
pub struct Activity {
    /// The command's name, as sent, cut to 24 bytes.
    name: [AtomicU64; 3],
    /// When the connection last interacted, in seconds on the monotonic
    /// clock [`now_seconds`] reads. Written once per socket read — see
    /// [`touch`](Activity::touch) — and read to print `idle=`. Nothing else
    /// reads it, so a torn view between the two is a second of error on that
    /// one field and nothing more.
    last_interaction: AtomicU64,
    /// Its first argument, if that is of 16 bytes or fewer: the subcommand,
    /// if the command has them.
    sub: [AtomicU64; 2],
    /// The two lengths.
    lens: AtomicU64,
    db: std::sync::atomic::AtomicUsize,
    /// What is to be written to the connection after the reply to the
    /// command it is running: a message that command gave rise to, for this
    /// same connection. See `tracking::tell`.
    after_reply: parking_lot::Mutex<Vec<u8>>,
    has_after_reply: std::sync::atomic::AtomicBool,
    /// The connection has killed itself (`CLIENT KILL … SKIPME no`): it is
    /// to be closed, but not before the reply to that command is written.
    closing_after_reply: std::sync::atomic::AtomicBool,
    /// Redis 8.10's per-client counters for `CLIENT LIST`: bytes read and
    /// written, commands run, reads, and commands per read (sum and count).
    /// Written only by the connection's own loop (or the script it is
    /// waiting on), so each is a load and a store, no locked instruction.
    io: [AtomicU64; 8],
    /// When the idle sweep ([`ClientRegistryInner::close_idle`]) last saw
    /// the connection in a command (blocked in one included), on the clock
    /// of `last_interaction`. Written only by the sweep: a command that runs
    /// longer than `timeout` is not idle, and its client is given the full
    /// `timeout` from the end of it.
    busy_seen: AtomicU64,
    /// The command that waited for room at `maxmemory`, by its number, and since
    /// when (`store::demote::deadline`).
    room: parking_lot::Mutex<Option<(u64, tokio::time::Instant)>>,
    /// `CLIENT LIST`'s `multi` and `watch` (#158): the commands queued in the
    /// transaction, plus one (0 outside one), in the high half; the keys
    /// watched in the low. Written by the connection's loop as its replies go
    /// out, only when they changed.
    tx: AtomicU64,
    /// `CLIENT LIST`'s `omem` (#774): a large batch of replies while it is
    /// being written (one under [`REPLY_OUTPUT_SHOWN_FROM`] is written at
    /// once, and not shown), and what is queued for a subscriber.
    reply_output: AtomicU64,
    pubsub_output: AtomicU64,
    /// What is queued for the connection as a `MONITOR` and not yet
    /// written, as Redis counts a monitor's backlog in its `omem`.
    monitor_output: AtomicU64,
    /// What a subscriber's writer keeps between batches (its batch and
    /// frame buffers, #851): memory the client holds, not output waiting,
    /// so it is in `tot-mem` and `mem_clients_normal` and not in `omem`.
    pubsub_kept: AtomicU64,
    /// Published messages discarded for this subscriber in
    /// `pubsub-backpressure drop` mode: `CLIENT LIST`'s `pubsub-dropped`.
    pubsub_dropped: AtomicU64,
    /// The connection is the source's of a slot import under way here. See
    /// [`Activity::set_import_source`].
    import_source: std::sync::atomic::AtomicBool,
}

/// A batch of replies this large or larger is shown in `omem` while it is
/// written; a smaller one goes out in one write, and is not.
pub const REPLY_OUTPUT_SHOWN_FROM: usize = 64 * 1024;

/// Clients blocked in a command with a timeout: `clients_in_timeout_table`.
static IN_TIMEOUT_TABLE: AtomicU64 = AtomicU64::new(0);

/// `timeout`: the seconds a normal client may stay idle before it is
/// closed; 0 (the default) never closes one. See
/// [`ClientRegistryInner::close_idle`].
pub static IDLE_TIMEOUT_SECS: AtomicU64 = AtomicU64::new(0);

const IO_NET_IN: usize = 0;
const IO_NET_OUT: usize = 1;
const IO_CMDS: usize = 2;
const IO_READS: usize = 3;
const IO_PIPE_SUM: usize = 4;
const IO_PIPE_CNT: usize = 5;
/// 1 from when a command starts until its read's replies are written. As
/// in Redis, a command counts once it has run: a `CLIENT INFO` does not count
/// itself, and a `BLPOP` that is blocked counts when it is answered. It is
/// in `IO_CMDS` from the start (one store more a command than that alone),
/// and `tot-cmds` is `IO_CMDS` less this.
const IO_RUNNING: usize = 6;
/// Of `IO_CMDS`, those that scripts ran (`add_commands`).
const IO_IN_SCRIPTS: usize = 7;

/// A connection's current RESP query buffer, published without taking the
/// registry lock. `free` is the spare capacity at the end of the backing Vec.
#[derive(Debug, Default)]
pub struct QueryBufferMetrics {
    /// The high and low halves hold qbuf and qbuf-free. Redis's maximum query
    /// buffer is below 2 GiB, so each value fits in 32 bits.
    values: AtomicU64,
}

impl QueryBufferMetrics {
    #[inline]
    pub fn update(&self, len: usize, free: usize, private: bool) {
        let len = len.min(u32::MAX as usize) as u64;
        let free = if private {
            free.min(u32::MAX as usize) as u64
        } else {
            0
        };
        self.values.store((len << 32) | free, Ordering::Relaxed);
    }

    #[inline]
    fn values(&self) -> (u64, u64) {
        let values = self.values.load(Ordering::Relaxed);
        (values >> 32, values & u32::MAX as u64)
    }
}

/// `CLIENT REPLY ON | OFF | SKIP`, as the connection loop keeps it.
///
/// The loop builds one buffer of replies for each batch of commands it
/// reads. [`begin`](Self::begin) is called as each command is about to run
/// and [`settle`](Self::settle) when the batch is over; between them they
/// take out of the buffer the replies the client asked not to be sent. A
/// connection that never uses the command pays one comparison per command.
#[derive(Default)]
pub struct ReplyGate {
    mode: ReplyMode,
    /// Where in the buffer the running command's reply starts.
    mark: usize,
    /// A command has begun whose reply has not been looked at.
    open: bool,
    /// That command is one whose output is not a reply: see `settle_open`.
    keep: bool,
    /// That command is a `CLIENT REPLY`, or a `RESET`, which ends what one asked.
    word: Option<ReplyWord>,
    reset: bool,
}

/// Whether what the command writes is messages, as of `SUBSCRIBE` and the others.
fn writes_messages(name: &[u8]) -> bool {
    name.len() >= 9 && name[name.len() - 9..].eq_ignore_ascii_case(b"SUBSCRIBE")
}

/// The `CLIENT REPLY`s queued for an `EXEC`, for [`ReplyGate::exec`].
#[derive(Default)]
pub struct QueuedReplies {
    /// Each with its place in the queue.
    words: Vec<(usize, ReplyWord)>,
    /// Where in the reply that of each command begins, and whether it is
    /// messages. Kept only when something of the reply may not be sent.
    starts: Vec<(usize, bool)>,
}

impl QueuedReplies {
    /// `cmd` is queued, as the one of this place.
    pub fn queued(&mut self, place: usize, cmd: &[&[u8]]) {
        if place == 0 {
            *self = Self::default();
        }
        if let Some(word) = ReplyWord::of(cmd) {
            self.words.push((place, word));
        }
    }

    /// `EXEC` is about to run the next command, with `written` bytes of its
    /// reply there. `dropped`: replies are not wanted now ([`ReplyGate::drops_reply`]).
    #[inline]
    pub fn runs(&mut self, name: &[u8], written: usize, dropped: bool) {
        if dropped || !self.words.is_empty() {
            self.starts.push((written, writes_messages(name)));
        }
    }

    /// Whether `EXEC` ran none that [`ReplyGate::exec`] has to look at.
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }
}

/// What a `CLIENT REPLY` asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReplyWord {
    On,
    Off,
    Skip,
}

impl ReplyWord {
    /// Of a command that is a valid `CLIENT REPLY`.
    pub fn of(cmd: &[&[u8]]) -> Option<Self> {
        let [client, reply, word] = cmd else {
            return None;
        };
        if !client.eq_ignore_ascii_case(b"CLIENT") || !reply.eq_ignore_ascii_case(b"REPLY") {
            return None;
        }
        [
            (&b"ON"[..], Self::On),
            (b"OFF", Self::Off),
            (b"SKIP", Self::Skip),
        ]
        .into_iter()
        .find_map(|(name, mode)| word.eq_ignore_ascii_case(name).then_some(mode))
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum ReplyMode {
    #[default]
    On,
    Off,
    /// No reply to the next command; then replies again (`SKIP`).
    SkipOne,
}

impl ReplyGate {
    #[inline(always)]
    pub fn begin(&mut self, cmd: &[&[u8]], out: &mut Vec<u8>) {
        // Nearly always: replies are on, and this is not `CLIENT REPLY`.
        if self.mode == ReplyMode::On && !(cmd.len() == 3 && cmd[0].len() == 6) {
            return;
        }
        self.begin_gated(cmd, out);
    }

    #[cold]
    fn begin_gated(&mut self, cmd: &[&[u8]], out: &mut Vec<u8>) {
        self.settle(out);
        self.word = ReplyWord::of(cmd);
        if self.mode == ReplyMode::On && self.word.is_none() {
            return;
        }
        self.mark = out.len();
        self.open = true;
        self.keep = writes_messages(cmd[0]);
        self.reset = cmd[0].eq_ignore_ascii_case(b"RESET");
    }

    /// The reply of an `EXEC` that ran `replies`: what of it is sent. As in Redis,
    /// a `CLIENT REPLY` works from where it runs on, so that the array can have
    /// fewer replies than it says.
    pub fn exec(&mut self, replies: &QueuedReplies, reply: Vec<u8>) -> Vec<u8> {
        // None when nothing ran.
        let Some((first, _)) = replies.starts.first() else {
            return reply;
        };
        let (mut off, mut skip_next) = (self.mode == ReplyMode::Off, false);
        let mut sent = self.mode == ReplyMode::On;
        let mut out = Vec::with_capacity(reply.len());
        if sent {
            out.extend_from_slice(&reply[..*first]);
        }
        let mut words = replies.words.iter().peekable();
        for (at, &(start, keep)) in replies.starts.iter().enumerate() {
            let end = replies
                .starts
                .get(at + 1)
                .map_or(reply.len(), |next| next.0);
            let one = &reply[start..end];
            // Refused when it ran: an error as any.
            let word = words.next_if(|(place, _)| *place == at);
            match word.filter(|_| one.first() != Some(&b'-')) {
                Some((_, ReplyWord::On)) => (off, sent) = (false, true),
                Some((_, ReplyWord::Off)) => (off, sent) = (true, false),
                Some((_, ReplyWord::Skip)) => {
                    skip_next |= !off;
                    continue;
                }
                None => {}
            }
            // Messages are sent whatever was said about replies: see `settle_open`.
            if sent || (keep && one.first() != Some(&b'-')) || one.first() == Some(&b'>') {
                out.extend_from_slice(one);
            }
        }
        self.open = false;
        self.mode = match (off, skip_next) {
            (true, _) => ReplyMode::Off,
            (_, true) => ReplyMode::SkipOne,
            _ => ReplyMode::On,
        };
        out
    }

    /// The command that began last is dispatched again (a parked command
    /// resumed, a write a pause sent back): not a new command, so neither
    /// settled nor begun again, which would use up a `CLIENT REPLY SKIP`
    /// on the dispatch that did not reply. Its reply starts where `out`
    /// ends now: what was before it may have been sent meanwhile.
    pub fn again(&mut self, out: &[u8]) {
        if self.open {
            self.mark = out.len();
        }
    }

    /// Whether replies are sent, as to a connection that never said
    /// otherwise.
    #[cfg(all(feature = "lua", target_os = "linux"))]
    pub fn is_open(&self) -> bool {
        self.mode == ReplyMode::On
    }

    /// The command that has just begun is one whose reply is not wanted
    /// (`CLIENT REPLY OFF`, or `SKIP`).
    pub fn drops_reply(&self) -> bool {
        self.open && !self.keep && self.mode != ReplyMode::On
    }

    /// Drop the reply of the command that has just run, if it is not wanted.
    #[inline(always)]
    pub fn settle(&mut self, out: &mut Vec<u8>) {
        if self.open {
            self.settle_open(out);
        }
    }

    /// What a command asks of the replies is done here, once its own says that it
    /// ran: not when it was refused, or queued for an `EXEC`.
    #[cold]
    fn settle_open(&mut self, out: &mut Vec<u8>) {
        self.open = false;
        let reply = out.get(self.mark..).unwrap_or_default();
        let ran = !reply.starts_with(b"-") && !reply.starts_with(b"+QUEUED\r");
        let word = self.word.take().filter(|_| ran);
        let replies_again = word == Some(ReplyWord::On)
            || (std::mem::take(&mut self.reset) && reply.starts_with(b"+RESET\r"));
        if replies_again {
            self.mode = ReplyMode::On;
            return;
        }
        // What the subscription commands write is not a reply but a message — the
        // first of those the subscription brings — and messages are sent whatever
        // was said about replies. So is a push (RESP3's `>`).
        let message = (self.keep && ran) || reply.starts_with(b">");
        if word.is_some() || (self.mode != ReplyMode::On && !message) {
            out.truncate(self.mark);
        }
        self.mode = match (word, self.mode) {
            (Some(ReplyWord::Off), _) | (_, ReplyMode::Off) => ReplyMode::Off,
            (Some(ReplyWord::Skip), _) => ReplyMode::SkipOne,
            _ => ReplyMode::On,
        };
    }
}

/// What kind of client a connection is, as `CLIENT LIST TYPE` and
/// `CLIENT KILL TYPE` name them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClientKind {
    Normal,
    Master,
    Replica,
    PubSub,
}

impl ClientKind {
    pub fn parse(raw: &[u8]) -> Option<Self> {
        if raw.eq_ignore_ascii_case(b"normal") {
            Some(ClientKind::Normal)
        } else if raw.eq_ignore_ascii_case(b"master") {
            Some(ClientKind::Master)
        } else if raw.eq_ignore_ascii_case(b"replica") || raw.eq_ignore_ascii_case(b"slave") {
            Some(ClientKind::Replica)
        } else if raw.eq_ignore_ascii_case(b"pubsub") {
            Some(ClientKind::PubSub)
        } else {
            None
        }
    }
}

/// Which clients `CLIENT LIST` shows or `CLIENT KILL` closes: those that
/// match every condition given.
#[derive(Default)]
pub struct ClientFilter {
    pub ids: Option<Vec<u64>>,
    pub addr: Option<String>,
    pub laddr: Option<String>,
    pub user: Option<String>,
    pub kind: Option<ClientKind>,
    /// Connected for at least this many seconds.
    pub max_age: Option<u64>,
    /// Leave out the client that is asking.
    pub skip_me: bool,
}

impl ClientFilter {
    fn matches(&self, client: &ClientInfo, me: u64) -> bool {
        if self.skip_me && client.id == me {
            return false;
        }
        self.ids.as_ref().is_none_or(|ids| ids.contains(&client.id))
            && self.addr.as_ref().is_none_or(|addr| *addr == client.addr)
            && self.laddr.as_ref().is_none_or(|addr| *addr == client.laddr)
            && self.user.as_ref().is_none_or(|user| *user == client.user)
            && self.kind.is_none_or(|kind| kind == client.kind())
            && self
                .max_age
                .is_none_or(|age| client.connected_at.elapsed().as_secs() >= age)
    }
}

/// `bytes` — eight of them at most — as a number, the first the lowest.
#[inline(always)]
fn up_to_eight(bytes: &[u8]) -> u64 {
    let len = bytes.len();
    if len >= 8 {
        let mut all = [0u8; 8];
        all.copy_from_slice(&bytes[..8]);
        u64::from_le_bytes(all)
    } else if len >= 4 {
        // The first four and the last four, which overlap: where they do,
        // they agree.
        let mut head = [0u8; 4];
        head.copy_from_slice(&bytes[..4]);
        let mut tail = [0u8; 4];
        tail.copy_from_slice(&bytes[len - 4..]);
        u32::from_le_bytes(head) as u64 | (u32::from_le_bytes(tail) as u64) << (8 * (len - 4))
    } else if len == 0 {
        0
    } else {
        // One, two or three: the first, the middle and the last, which are
        // the same byte where there are fewer than three.
        (bytes[0] as u64)
            | (bytes[len / 2] as u64) << (8 * (len / 2))
            | (bytes[len - 1] as u64) << (8 * (len - 1))
    }
}

/// `word`'s first bytes, eight to a slot. Returns how many were kept.
///
/// Only the slots the word reaches are written: what an earlier, longer
/// word left in the others is past the length recorded with this one, and
/// is not read.
#[inline(always)]
fn pack<const N: usize>(word: &[u8], into: &[AtomicU64; N]) -> u64 {
    // Nearly always: a word of eight bytes or fewer.
    if word.len() <= 8 {
        into[0].store(up_to_eight(word), Ordering::Relaxed);
        return word.len() as u64;
    }
    // Often: a key of nine to sixteen bytes in the place of a subcommand.
    // Two stores, without the iterator the general case below goes through.
    if word.len() <= 16 && N >= 2 {
        into[0].store(up_to_eight(&word[..8]), Ordering::Relaxed);
        into[1].store(up_to_eight(&word[8..]), Ordering::Relaxed);
        return word.len() as u64;
    }
    let len = word.len().min(N * 8);
    for (slot, chunk) in into.iter().zip(word[..len].chunks(8)) {
        slot.store(up_to_eight(chunk), Ordering::Relaxed);
    }
    len as u64
}

fn unpack<const N: usize>(from: &[AtomicU64; N], len: usize) -> String {
    let bytes: Vec<u8> = from
        .iter()
        .flat_map(|slot| slot.load(Ordering::Relaxed).to_le_bytes())
        .take(len.min(N * 8))
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

impl Activity {
    /// Whether the connection carries a slot import under way here: set by a
    /// `CLUSTER SYNCSLOTS APPLY` that is taken, and unset by one that is
    /// refused, its import over, and once the slots are taken over.
    /// `client-query-buffer-limit` does not hold it meanwhile.
    pub fn set_import_source(&self, carries: bool) {
        self.import_source.store(carries, Ordering::Relaxed);
    }

    /// See [`Activity::set_import_source`].
    pub fn import_source(&self) -> bool {
        self.import_source.load(Ordering::Relaxed)
    }

    /// See [`Activity::reply_output`].
    pub fn set_reply_output(&self, bytes: usize) {
        self.reply_output.store(bytes as u64, Ordering::Relaxed);
    }

    /// See [`Activity::pubsub_output`].
    pub fn set_pubsub_output(&self, bytes: usize) {
        self.pubsub_output.store(bytes as u64, Ordering::Relaxed);
    }

    /// What is waiting to be written to the connection: `omem`.
    pub fn output(&self) -> u64 {
        self.reply_output.load(Ordering::Relaxed)
            + self.pubsub_output.load(Ordering::Relaxed)
            + self.monitor_output.load(Ordering::Relaxed)
    }

    /// See [`Activity::monitor_output`].
    pub fn set_monitor_output(&self, bytes: usize) {
        self.monitor_output.store(bytes as u64, Ordering::Relaxed);
    }

    /// See [`Activity::pubsub_kept`].
    pub fn set_pubsub_kept(&self, bytes: usize) {
        self.pubsub_kept.store(bytes as u64, Ordering::Relaxed);
    }

    /// Record one published message dropped for this subscriber.
    pub fn add_pubsub_dropped(&self) {
        self.pubsub_dropped.fetch_add(1, Ordering::Relaxed);
    }

    /// Published messages dropped for this subscriber.
    pub fn pubsub_dropped(&self) -> u64 {
        self.pubsub_dropped.load(Ordering::Relaxed)
    }

    /// What the connection holds besides its query buffer: its output and
    /// a subscriber's kept buffers.
    pub fn memory(&self) -> u64 {
        self.output() + self.pubsub_kept.load(Ordering::Relaxed)
    }

    /// The connection's transaction now: the commands queued if it is in
    /// one, and the keys it watches. See [`Activity::tx`].
    #[inline]
    pub fn note_tx(&self, queued: Option<usize>, watched: usize) {
        let multi = queued.map_or(0, |n| n as u64 + 1).min(u32::MAX as u64);
        let packed = (multi << 32) | (watched as u64).min(u32::MAX as u64);
        if self.tx.load(Ordering::Relaxed) != packed {
            self.tx.store(packed, Ordering::Relaxed);
        }
    }

    /// `(multi, watch)` as `CLIENT LIST` writes them: `multi` is -1 outside
    /// a transaction.
    fn tx(&self) -> (i64, u64) {
        let packed = self.tx.load(Ordering::Relaxed);
        ((packed >> 32) as i64 - 1, packed & u32::MAX as u64)
    }

    /// See [`Activity::closing_after_reply`].
    pub fn closes_after_reply(&self) -> bool {
        self.closing_after_reply.load(Ordering::Relaxed)
    }

    pub fn push_after_reply(&self, frame: &[u8]) {
        self.after_reply.lock().extend_from_slice(frame);
        self.has_after_reply.store(true, Ordering::Relaxed);
    }

    /// Move what was held to the end of `out`.
    #[inline]
    pub fn drain_after_reply(&self, out: &mut Vec<u8>) {
        if self.has_after_reply.swap(false, Ordering::Relaxed) {
            out.append(&mut self.after_reply.lock());
        }
    }

    /// The database the connection has selected.
    pub fn db(&self) -> usize {
        self.db.load(Ordering::Relaxed)
    }

    /// Note that the connection has just interacted, so `idle=` restarts
    /// from now. One relaxed store.
    ///
    /// Called once per socket read by the connection loop — not once per
    /// command — so a pipeline of many commands that arrives in a single read
    /// pays for one clock reading, and a client that is idle between reads
    /// keeps the idle time it has built up. Reading client information does
    /// not touch, so `CLIENT LIST` leaves every listed client's timer alone.
    #[inline]
    pub fn touch(&self) {
        self.last_interaction
            .store(now_seconds(), Ordering::Relaxed);
    }

    /// Whole seconds since the connection last interacted: what Redis prints
    /// as `idle=`. Reading it does not touch the connection, so `CLIENT LIST`
    /// leaves every listed client's idle timer where it was.
    pub fn idle_seconds(&self) -> u64 {
        self.idle_seconds_at(now_seconds())
    }

    /// [`idle_seconds`](Self::idle_seconds) for a given clock reading, so the
    /// elapsed-time arithmetic can be checked without waiting on a clock.
    fn idle_seconds_at(&self, now: u64) -> u64 {
        now.saturating_sub(self.last_interaction.load(Ordering::Relaxed))
    }

    /// Whether `timeout` closes the connection at clock reading `now`: idle
    /// for more than `limit` seconds, counted from its last read or from the
    /// last time the sweep saw it in a command, whichever is later. A
    /// connection in a command now is not idle, and is noted as seen so.
    fn idle_past(&self, now: u64, limit: u64) -> bool {
        if self.io(IO_RUNNING) != 0 {
            self.busy_seen.store(now, Ordering::Relaxed);
            return false;
        }
        let since = self
            .last_interaction
            .load(Ordering::Relaxed)
            .max(self.busy_seen.load(Ordering::Relaxed));
        now.saturating_sub(since) > limit
    }

    /// The monotonic reading this activity last recorded, for tests and for
    /// anyone reasoning about the clock directly.
    #[cfg(test)]
    fn interaction_at(&self) -> u64 {
        self.last_interaction.load(Ordering::Relaxed)
    }

    #[inline]
    fn bump(&self, which: usize, by: u64) {
        let counter = &self.io[which];
        counter.store(
            counter.load(Ordering::Relaxed).wrapping_add(by),
            Ordering::Relaxed,
        );
    }

    /// `n` bytes read from the connection: one read event.
    #[inline]
    pub fn note_read(&self, n: usize) {
        self.bump(IO_NET_IN, n as u64);
        self.bump(IO_READS, 1);
    }

    /// Since when the running command waits for room: `now` the first time it is
    /// asked, and the same however often it is dispatched.
    pub fn room_since(&self, now: tokio::time::Instant) -> tokio::time::Instant {
        let nth = self.commands_run();
        let mut room = self.room.lock();
        match *room {
            Some((command, since)) if command == nth => since,
            _ => room.insert((nth, now)).1,
        }
    }

    /// Commands run so far: taken before a read's commands are parsed, for
    /// [`note_flush`](Self::note_flush) to see how many that read held.
    #[inline]
    pub fn commands_run(&self) -> u64 {
        self.io[IO_CMDS].load(Ordering::Relaxed)
    }

    /// The replies to one read's commands written, `out` bytes of them.
    #[inline]
    pub fn note_flush(&self, out: usize, commands_before: u64) {
        self.bump(IO_NET_OUT, out as u64);
        self.io[IO_RUNNING].store(0, Ordering::Relaxed);
        let ran = self.commands_run().wrapping_sub(commands_before);
        if ran > 0 {
            self.bump(IO_PIPE_SUM, ran);
            self.bump(IO_PIPE_CNT, 1);
        }
    }

    fn io(&self, which: usize) -> u64 {
        self.io[which].load(Ordering::Relaxed)
    }

    /// Commands a script it ran ran (`redis.call`): Redis counts them as
    /// the client's.
    pub fn add_commands(&self, n: u64) {
        self.bump(IO_CMDS, n);
        self.bump(IO_IN_SCRIPTS, n);
    }

    /// Reads made of the connection.
    #[cfg(all(feature = "lua", target_os = "linux"))]
    pub fn reads_made(&self) -> u64 {
        self.io(IO_READS)
    }

    /// Commands the client sent: its scripts, and not what they ran.
    #[cfg(all(feature = "lua", target_os = "linux"))]
    pub fn sent_commands(&self) -> u64 {
        self.commands_run().wrapping_sub(self.io(IO_IN_SCRIPTS))
    }

    #[inline]
    pub fn record(&self, cmd: &[&[u8]], db: usize) {
        self.bump(IO_CMDS, 1);
        self.io[IO_RUNNING].store(1, Ordering::Relaxed);
        self.db.store(db, Ordering::Relaxed);
        let name = pack(cmd[0], &self.name);
        // An argument too long to be the name of a subcommand is a key, or
        // a value: nothing that is shown.
        let sub = match cmd.get(1) {
            Some(sub) if sub.len() <= 16 => pack(sub, &self.sub),
            _ => 0,
        };
        self.lens.store(name | (sub << 8), Ordering::Relaxed);
    }

    /// The name as Redis prints it: lower case, and `client|list` for a
    /// command that has subcommands.
    pub fn last_cmd(&self) -> String {
        let lens = self.lens.load(Ordering::Relaxed);
        let name = unpack(&self.name, (lens & 0xff) as usize);
        let sub = unpack(&self.sub, (lens >> 8) as usize);
        if name.is_empty() {
            return "NULL".to_string();
        }
        if !sub.is_empty() && crate::commands::arity::is_container(&name.to_ascii_uppercase()) {
            format!("{name}|{sub}").to_ascii_lowercase()
        } else {
            name.to_ascii_lowercase()
        }
    }
}

/// How many out-of-band messages (invalidations, RESP3 pub/sub, MONITOR
/// lines) a connection's push queue holds before a client that does not read
/// them is closed (#161). Generous because it costs nothing until used: the
/// channel allocates as it fills. Redis puts no limit on a normal client's
/// output buffer at all.
pub const PUSH_QUEUE_FRAMES: usize = 65_536;

#[derive(Debug)]
pub struct ClientInfo {
    pub id: u64,
    pub addr: String,
    /// The address the client connected to.
    pub laddr: String,
    /// The user it is authenticated as.
    pub user: String,
    pub name: String,
    pub db: usize,
    pub flags: String,
    pub connected_at: Instant,
    pub activity: Arc<Activity>,
    pub query_buffer: Arc<QueryBufferMetrics>,
    pub no_evict: bool,
    /// `CLIENT NO-TOUCH`: this client's reads record no use of the keys
    /// they find (`T` in `CLIENT LIST`). This is the flag `CLIENT NO-TOUCH`
    /// and `RESET` write; the connection's loop keeps a copy of its own
    /// the command dispatcher reads (`Ctx::resp`'s `RESP_NO_TOUCH`), synced back after
    /// the commands that can change it (#566).
    pub no_touch: bool,
    /// Waiting in a blocking command: `b` in `CLIENT LIST`.
    pub blocked: bool,
    /// True iff the client has issued ASKING for the next command.
    /// Single-shot: cleared after the next command runs (whatever the result).
    pub asking: bool,
    /// True iff the client has issued READONLY (cluster replica reads).
    /// Persistent until READWRITE clears it.
    pub readonly: bool,
    // Sending to this closes the connection. Wrapped in Option so we can
    // take() it exactly once inside kill(). None after the first kill call.
    kill_tx: Option<oneshot::Sender<()>>,
    /// Its socket's descriptor while [`ListedSocket`] vouches for it, or -1.
    socket: AtomicI32,
    /// While the client is blocked in a command: how `CLIENT UNBLOCK` ends
    /// its wait.
    unblock_tx: Option<oneshot::Sender<crate::commands::blocking::Unblock>>,
    /// Blocked with a timeout: counted in [`IN_TIMEOUT_TABLE`].
    blocked_with_timeout: bool,
    // Tracking state
    pub tracking: bool,
    pub tracking_bcast: bool,
    pub tracking_prefixes: Vec<Vec<u8>>,
    pub tracking_redirect: Option<u64>, // redirect invalidation to another client ID
    /// The client they were redirected to has gone.
    pub tracking_redirect_broken: bool,
    // Channel to push out-of-band messages (invalidations) to this client.
    // None until the connection registers it after setup.
    pub push_tx: Option<mpsc::Sender<Vec<u8>>>,
    /// OPTIN/OPTOUT tracking mode.
    pub tracking_optin: bool, // true = OPTIN mode
    pub tracking_optout: bool, // true = OPTOUT mode
    /// Single-shot flag set by CLIENT CACHING yes/no.
    /// Applies to the next read command only, then cleared in handler.rs.
    pub tracking_caching_next: Option<bool>, // Some(true)=yes, Some(false)=no, None=unset
    pub tracking_noloop: bool,
    pub lib_name: String,
    pub lib_ver: String,
    /// `lib_name` is a GLIDE client's (see [`is_glide_lib_name`]). It is set
    /// where `CLIENT SETINFO LIB-NAME` stores the name, so that a search
    /// reply reads one flag, not a string.
    pub glide: bool,
    /// Negotiated Redis protocol version per connection (`HELLO`): 2 or 3.
    pub resp: u8,
    /// Port announced with `REPLCONF listening-port`, 0 if none. Read when the
    /// connection turns into a replica link, so the master can list the
    /// replica by the port it serves clients on.
    pub replica_listening_port: u16,
    /// Address announced with `REPLCONF ip-address`, empty if none: what the
    /// master lists the replica by in place of this connection's address.
    pub replica_ip_address: String,
    /// The cluster node id given with `REPLCONF node-id`, if any: read when
    /// the connection turns into a replica link.
    pub replica_node_id: Option<String>,
    /// The replica's run id given with `REPLCONF run-id`, if any:
    /// read when the connection turns into a replica link.
    pub replica_run_id: Option<String>,
    /// A replica that said `REPLCONF capa dataset-digest`, and has not yet
    /// been offered the fingerprint: see `replication::digest`.
    pub replica_takes_digest: bool,
    /// A replica that said `REPLCONF capa lost-data`: 1, or 2 once it has
    /// been told `+LOSTDATA`; 0 if it did not. See
    /// `ReplState::psync_offer`.
    pub replica_lost_data: u8,
    /// `None` until a KiviDB capa arrives; then whether it reads Q8 and BIN.
    pub replica_vset_quant: Option<bool>,
    /// It sent `REPLCONF capa slot-imports` (#741).
    pub replica_slot_imports: bool,
    /// It sent `REPLCONF capa kdb-blocks`: it reads a compressed snapshot
    /// (#879).
    pub replica_kdb_blocks: bool,
    /// It sent `REPLCONF capa empty-lines`: it passes over those before the reply
    /// to its `PSYNC`.
    pub replica_empty_lines: bool,
    /// It has sent a `REPLCONF`: a replica in its handshake, which can be
    /// silent for a while before its `PSYNC` (working out its dataset's
    /// fingerprint after `+DIGEST`). `timeout` leaves it alone.
    pub replica_handshake: bool,
    /// Channels, patterns and shard channels this client is subscribed to.
    pub subscriptions: [usize; 3],
}

impl ClientInfo {
    /// Create a new ClientInfo. Returns the paired kill receiver for the
    /// connection loop to select on.
    pub fn new(id: u64, addr: String) -> (Self, KillRx) {
        let (kill_tx, kill_rx) = oneshot::channel();
        let activity = Activity::default();
        activity.touch();
        let info = Self {
            id,
            addr,
            laddr: String::new(),
            user: "default".to_string(),
            name: String::new(),
            db: 0,
            flags: "N".to_string(),
            connected_at: Instant::now(),
            activity: Arc::new(activity),
            query_buffer: Arc::default(),
            no_evict: false,
            no_touch: false,
            blocked: false,
            asking: false,
            readonly: false,
            tracking: false,
            tracking_bcast: false,
            tracking_prefixes: Vec::new(),
            tracking_redirect: None,
            tracking_redirect_broken: false,
            kill_tx: Some(kill_tx),
            socket: AtomicI32::new(-1),
            unblock_tx: None,
            blocked_with_timeout: false,
            push_tx: None,
            tracking_optin: false,
            tracking_optout: false,
            tracking_caching_next: None,
            tracking_noloop: false,
            lib_name: String::new(),
            lib_ver: String::new(),
            glide: false,
            resp: 2,
            replica_listening_port: 0,
            replica_ip_address: String::new(),
            replica_node_id: None,
            replica_run_id: None,
            replica_takes_digest: false,
            replica_lost_data: 0,
            replica_vset_quant: None,
            replica_slot_imports: false,
            replica_kdb_blocks: false,
            replica_empty_lines: false,
            replica_handshake: false,
            subscriptions: [0; 3],
        };
        (info, kill_rx)
    }

    pub fn kind(&self) -> ClientKind {
        if self.flags.contains('S') {
            ClientKind::Replica
        } else if self.flags.contains('M') {
            ClientKind::Master
        } else if self.subscriptions.iter().any(|n| *n > 0) {
            ClientKind::PubSub
        } else {
            ClientKind::Normal
        }
    }

    /// One line of `CLIENT LIST`, in Redis's layout. Query-buffer counters
    /// describe RESP bytes awaiting parsing and spare Vec capacity; other
    /// Redis-specific buffer and memory counters remain zero.
    pub fn to_list_line(&self) -> String {
        let age = self.connected_at.elapsed().as_secs();
        let idle = self.activity.idle_seconds();
        let (qbuf, qbuf_free) = self.query_buffer.values();
        let mut flags = String::new();
        if self.flags != "N" {
            flags.push_str(&self.flags);
        }
        if self.subscriptions.iter().any(|n| *n > 0) {
            flags.push('P');
        }
        if self.activity.tx().0 >= 0 {
            flags.push('x');
        }
        if self.blocked {
            flags.push('b');
        }
        if self.tracking {
            flags.push('t');
        }
        if self.no_evict {
            flags.push('e');
        }
        if self.no_touch {
            flags.push('T');
        }
        if flags.is_empty() {
            flags.push('N');
        }
        format!(
            "id={} addr={} laddr={} fd=0 name={} age={} idle={} flags={} db={} sub={} psub={} \
            ssub={} multi={} watch={} qbuf={} qbuf-free={} argv-mem=0 multi-mem=0 \
            rbs=0 rbp=0 obl=0 oll=0 omem={} omem-shared=0 omem-unshared=0 tot-mem={} events=r cmd={} \
            user={} redir={} resp={} lib-name={} lib-ver={} io-thread=0 tot-net-in={} \
            tot-net-out={} tot-cmds={} read-events={} avg-pipeline-len-sum={} \
            avg-pipeline-len-cnt={} pubsub-dropped={}\n",
            self.id,
            self.addr,
            self.laddr,
            self.name,
            age,
            idle,
            flags,
            self.activity.db(),
            self.subscriptions[0],
            self.subscriptions[1],
            self.subscriptions[2],
            self.activity.tx().0,
            self.activity.tx().1,
            qbuf,
            qbuf_free,
            self.activity.output(),
            // What KiviDB measures of a client's memory: its query buffer,
            // what is waiting to be written to it, and a subscriber's kept
            // buffers.
            qbuf + qbuf_free + self.activity.memory(),
            self.activity.last_cmd(),
            self.user,
            self.tracking_redirect.map_or(-1, |id| id as i64),
            self.resp,
            self.lib_name,
            self.lib_ver,
            self.activity.io(IO_NET_IN),
            self.activity.io(IO_NET_OUT),
            self.activity
                .io(IO_CMDS)
                .saturating_sub(self.activity.io(IO_RUNNING)),
            self.activity.io(IO_READS),
            self.activity.io(IO_PIPE_SUM),
            self.activity.io(IO_PIPE_CNT),
            self.activity.pubsub_dropped(),
        )
    }
}

// ClientInfo is stored in an Arc<RwLock<HashMap>> so it needs to be Send.
// oneshot::Sender<()> is Send, so this is automatic — but we note it explicitly.

pub type ClientRegistry = Arc<ClientRegistryInner>;

/// Whether `CLIENT SETINFO LIB-NAME` named a valkey-glide client.
///
/// Every GLIDE wrapper sends a name that begins with `Glide`, optionally
/// followed by a tag in brackets: `GlidePy` (async Python), `GlidePySync`,
/// `GlideJS` (Node.js), `GlideJava`, `GlideGo`, and `Glide` or `GlideFFI` for
/// a wrapper that sets none, as in `GlideJava(my-framework:1.2.3)`. The
/// comparison ignores case.
pub fn is_glide_lib_name(name: &str) -> bool {
    name.get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("glide"))
}

pub struct ClientRegistryInner {
    clients: RwLock<AHashMap<u64, ClientInfo>>,
    /// Connections holding a [`Slot`]: clients, and TLS ones still in their
    /// handshake.
    slots: AtomicUsize,
}

/// `maxclients`; 10000 is its default in `CONFIG GET`.
static MAX_CLIENTS: AtomicUsize = AtomicUsize::new(10_000);

pub fn set_max_clients(n: usize) {
    MAX_CLIENTS.store(n, Ordering::Relaxed);
}

pub fn max_clients() -> usize {
    MAX_CLIENTS.load(Ordering::Relaxed)
}

/// io_uring workers, set at startup: each holds open files of its own.
static URING_WORKERS: AtomicUsize = AtomicUsize::new(0);

/// Open files kept for everything but clients: Redis's 32, about twice what
/// the tokio loop holds. io_uring holds 7 more, and 7 a worker (its ring,
/// epolls, eventfd and listener), so it keeps 8 more and 8 a worker.
///
/// On top come the files of the storage tier ([`reserve_tier_files`]).
fn reserved_fds() -> usize {
    let own = match URING_WORKERS.load(Ordering::Relaxed) {
        0 => 32,
        workers => workers.saturating_mul(8).saturating_add(40),
    };
    own.saturating_add(TIER_FILES.load(Ordering::Relaxed))
}

/// The most files the storage tier has open, 0 without one.
static TIER_FILES: AtomicUsize = AtomicUsize::new(0);

/// Keeps so many open files for the storage tier, and not for clients: raises the
/// open-file limit for them, or lowers `maxclients` to what fits beside them. `Err`
/// when not even one client would fit: nothing is kept then that was not before.
#[cfg(unix)]
pub fn reserve_tier_files(files: usize) -> Result<(), String> {
    reserve_fitting(files, fit_to_limit)
}

#[cfg(unix)]
fn reserve_fitting(files: usize, fit: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    static ONE_AT_A_TIME: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock();
    let before = TIER_FILES.load(Ordering::Relaxed);
    if before >= files {
        return Ok(());
    }
    TIER_FILES.store(files, Ordering::Relaxed);
    fit().inspect_err(|_| TIER_FILES.store(before, Ordering::Relaxed))
}

/// How many of `max` clients a soft open-file limit of `soft` leaves room
/// for, with `reserved` kept back.
#[cfg(unix)]
fn clients_for(soft: libc::rlim_t, max: usize, reserved: usize) -> usize {
    let reserved = libc::rlim_t::try_from(reserved).unwrap_or(libc::RLIM_INFINITY);
    // Not `saturating_sub` alone: `rlim_t` is signed on FreeBSD, where it
    // goes below zero, and the conversion below then fails and gives `max`
    // (#288).
    if soft <= reserved {
        return 0;
    }
    usize::try_from(soft - reserved).map_or(max, |n| n.min(max))
}

/// Raises the soft open-file limit toward what `max` clients need, never past
/// the hard limit, and gives how many of them it then leaves room for.
#[cfg(unix)]
pub fn clients_that_fit(max: usize) -> std::io::Result<usize> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid rlimit for getrlimit to fill in.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let reserved = reserved_fds();
    let wanted =
        libc::rlim_t::try_from(max.saturating_add(reserved)).unwrap_or(libc::RLIM_INFINITY);
    // The most that is taken: macOS refuses more than kern.maxfilesperproc,
    // whatever the hard limit says.
    let (mut soft, mut high) = (limit.rlim_cur, wanted.min(limit.rlim_max));
    while soft < high {
        // Half the gap, rounded up. Not `div_ceil`: `rlim_t` is signed on
        // FreeBSD, where `div_ceil` is not stable (#288).
        let gap = high - soft;
        let next = soft + gap / 2 + gap % 2;
        let raised = libc::rlimit {
            rlim_cur: next,
            rlim_max: limit.rlim_max,
        };
        // SAFETY: `raised` is a valid rlimit.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raised) } == 0 {
            soft = next;
        } else {
            high = next - 1;
        }
    }
    Ok(clients_for(soft, max, reserved))
}

#[cfg(not(unix))]
pub fn clients_that_fit(max: usize) -> std::io::Result<usize> {
    Ok(max)
}

/// At startup, makes room under the open-file limit for `maxclients`, or
/// lowers it to what fits. `Err` when not even one client would, or the
/// limit can't be read.
pub fn fit_max_clients(uring_workers: usize) -> Result<(), String> {
    URING_WORKERS.store(uring_workers, Ordering::Relaxed);
    fit_to_limit()
}

fn fit_to_limit() -> Result<(), String> {
    let max = max_clients();
    let reserved = reserved_fds();
    let fits = clients_that_fit(max).map_err(|e| format!("Can't read the open-file limit: {e}"))?;
    if fits == 0 {
        return Err(format!(
            "The open-file limit (ulimit -n) is too low: KiviDB needs at least {}",
            reserved + 1
        ));
    }
    if fits < max {
        crate::log_warn!(
            "maxclients {max} needs {} open files, but the limit (ulimit -n) allows {}: \
             maxclients is {fits}",
            max.saturating_add(reserved),
            fits + reserved
        );
        crate::commands::server::config_set_global("maxclients", &fits.to_string());
    }
    Ok(())
}

/// What a plaintext client turned away for `maxclients` is told, as Redis
/// tells it.
pub const TOO_MANY_CLIENTS: &[u8] = b"-ERR max number of clients reached\r\n";

/// Tell a plaintext client turned away for `maxclients` why, and close it.
pub fn turn_away(mut socket: tokio::net::TcpStream) {
    tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        let _ = socket.write_all(TOO_MANY_CLIENTS).await;
    });
}

/// A replica's link to its master, listed among its clients as Redis lists
/// it: `flags=M`, `TYPE master`, by the master's address. `CLIENT KILL` ends
/// the link, and the replica connects again and continues from where it
/// stands (#595). Taken off the list when dropped.
pub struct MasterLink {
    registry: ClientRegistry,
    id: u64,
    activity: Arc<Activity>,
    kill_rx: KillRx,
    /// Until it is known to have been taken off the list other than by a
    /// kill: its `kill_rx` is then done with.
    listed: bool,
}

impl MasterLink {
    pub fn register(registry: &ClientRegistry, addr: String, laddr: String) -> Self {
        let id = next_client_id();
        let (mut info, killed) = ClientInfo::new(id, addr);
        info.laddr = laddr;
        info.flags = "M".to_string();
        // Redis's master client has no ACL user.
        info.user = "(superuser)".to_string();
        let activity = Arc::clone(&info.activity);
        registry.register(info);
        Self {
            registry: Arc::clone(registry),
            id,
            activity,
            kill_rx: killed,
            listed: true,
        }
    }

    /// Resolves when the link is killed (`CLIENT KILL`), and never
    /// otherwise. Cancel-safe: it may be raced and dropped again and again.
    pub async fn killed(&mut self) {
        if self.listed {
            if (&mut self.kill_rx).await.is_ok() {
                return;
            }
            self.listed = false;
        }
        std::future::pending::<()>().await;
    }

    /// The master has sent something: the link is not idle.
    pub fn touch(&self) {
        self.activity.touch();
    }
}

impl Drop for MasterLink {
    fn drop(&mut self) {
        self.registry.unregister(self.id);
    }
}

/// A connection's socket, where `CLIENT KILL` finds it: shut before the kill
/// is answered, so that whoever reads the answer finds the connection ended,
/// as with Redis. Declared after the socket, so that it is dropped before
/// the descriptor is closed and can be another connection's.
pub struct ListedSocket {
    registry: ClientRegistry,
    id: u64,
}

impl ListedSocket {
    /// Lists `fd`, open until this is dropped, as client `id`'s.
    pub fn new(registry: &ClientRegistry, id: u64, fd: i32) -> Self {
        if let Some(info) = registry.clients.read().get(&id) {
            info.socket.store(fd, Ordering::Relaxed);
        }
        Self {
            registry: Arc::clone(registry),
            id,
        }
    }
}

impl Drop for ListedSocket {
    fn drop(&mut self) {
        // A kill holds the clients' write lock from finding a descriptor to
        // shutting it: once this read lock is had, none is about to.
        if let Some(info) = self.registry.clients.read().get(&self.id) {
            info.socket.store(-1, Ordering::Relaxed);
        }
    }
}

/// Ends the connection of `client` both ways, if its socket is listed. Under
/// the clients' write lock: see [`ListedSocket`].
#[cfg(target_os = "linux")]
fn shut_socket(client: &ClientInfo) {
    let fd = client.socket.load(Ordering::Relaxed);
    if fd >= 0 {
        // SAFETY: `ListedSocket` keeps the descriptor listed only while it
        // is open, and cannot take it off while the write lock is held.
        unsafe {
            libc::shutdown(fd, libc::SHUT_RDWR);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn shut_socket(_: &ClientInfo) {}

/// A connection's place under `maxclients`, given back when dropped.
pub struct Slot(ClientRegistry);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.slots.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A place for a connection just accepted, or `None` when `maxclients` are
/// connected and it is to be closed. Never waits.
pub fn admit(registry: &ClientRegistry) -> Option<Slot> {
    let max = MAX_CLIENTS.load(Ordering::Relaxed);
    let slot = ClientRegistryInner::admit_up_to(registry, max);
    if slot.is_none() {
        crate::stats::REJECTED_CONNECTIONS.fetch_add(1, Ordering::Relaxed);
        crate::log_throttled!(
            10,
            crate::loglevel::WARN,
            "{max} clients connected (maxclients); closing new connections"
        );
    }
    slot
}

impl ClientRegistryInner {
    pub fn new() -> Self {
        Self {
            clients: RwLock::new(AHashMap::new()),
            slots: AtomicUsize::new(0),
        }
    }

    fn admit_up_to(registry: &ClientRegistry, max: usize) -> Option<Slot> {
        let mut n = registry.slots.load(Ordering::Relaxed);
        loop {
            if n >= max {
                return None;
            }
            match registry.slots.compare_exchange_weak(
                n,
                n + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Some(Slot(Arc::clone(registry))),
                Err(now) => n = now,
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn slots_held(&self) -> usize {
        self.slots.load(Ordering::Relaxed)
    }

    pub fn register(&self, info: ClientInfo) {
        log_verbose!("Client id={} connected from {}", info.id, info.addr);
        self.clients.write().insert(info.id, info);
    }

    pub fn unregister(&self, id: u64) {
        let gone = self.clients.write().remove(&id);
        if gone.as_ref().is_some_and(|info| info.blocked_with_timeout) {
            IN_TIMEOUT_TABLE.fetch_sub(1, Ordering::Relaxed);
        }
        if let Some(info) = gone.as_ref() {
            log_verbose!(
                "Client id={} ({}{}) disconnected after {:.1}s",
                id,
                info.addr,
                if info.name.is_empty() {
                    String::new()
                } else {
                    format!(", name={}", info.name)
                },
                info.connected_at.elapsed().as_secs_f64()
            );
        }
        Self::no_longer_tracking(gone);
        // Per-connection state kept outside the registry goes with it.
        crate::commands::hash_import::forget_client(id);
    }

    /// Connected client count without cloning every `ClientInfo` (INFO used to
    /// call `list().len()`, which copied addr/name/last_cmd and the push
    /// channel handle on every scrape).
    pub fn len(&self) -> usize {
        self.clients.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.clients.read().is_empty()
    }

    /// `connected_clients`: the clients less the replicas' links, as Redis
    /// counts them.
    pub fn connected_clients(&self) -> usize {
        self.clients
            .read()
            .values()
            .filter(|info| !info.flags.contains('S'))
            .count()
    }

    /// The client has begun to wait in a blocking command (`Some`), or has
    /// stopped (`None`).
    pub fn set_blocked(
        &self,
        id: u64,
        unblock: Option<oneshot::Sender<crate::commands::blocking::Unblock>>,
        with_timeout: bool,
    ) {
        let blocked = unblock.is_some();
        if let Some(info) = self.clients.write().get_mut(&id) {
            info.unblock_tx = unblock;
            info.blocked = blocked;
            let counted = blocked && with_timeout;
            if counted != info.blocked_with_timeout {
                if counted {
                    IN_TIMEOUT_TABLE.fetch_add(1, Ordering::Relaxed);
                } else {
                    IN_TIMEOUT_TABLE.fetch_sub(1, Ordering::Relaxed);
                }
                info.blocked_with_timeout = counted;
            }
        }
        if blocked {
            crate::pause::went_on(id);
        }
    }

    /// Client `id` waits in a command that is no key's (`WAIT`): blocked,
    /// listed as blocked, and ended by `CLIENT UNBLOCK` through
    /// `unblock`, until what this returns is dropped.
    pub fn blocked_in(
        &self,
        id: u64,
        unblock: oneshot::Sender<crate::commands::blocking::Unblock>,
        with_timeout: bool,
    ) -> BlockedIn<'_> {
        self.set_blocked(id, Some(unblock), with_timeout);
        BlockedIn { registry: self, id }
    }

    /// `CLIENT UNBLOCK`: end the client's wait, if it is waiting.
    ///
    /// Sent under the lock: a wait that ends otherwise at the same moment,
    /// woken say, takes its client off the list under it too
    /// (`set_blocked`), and then finds what was sent in its channel and does
    /// it, as was answered.
    pub fn unblock(&self, id: u64, how: crate::commands::blocking::Unblock) -> bool {
        self.clients
            .write()
            .get_mut(&id)
            .and_then(|info| info.unblock_tx.take())
            .is_some_and(|tx| tx.send(how).is_ok())
    }

    /// `clients_in_timeout_table` (#158): clients blocked with a timeout.
    pub fn in_timeout_table() -> u64 {
        IN_TIMEOUT_TABLE.load(Ordering::Relaxed)
    }

    /// This node has become a replica: every client waiting in a blocking
    /// command is answered `-UNBLOCKED … (master -> replica?)` and its
    /// connection closed, as Redis's `disconnectAllBlockedClients` does
    /// (#591). A client paused by `CLIENT PAUSE` is not blocked, and is let
    /// be, as in Redis. Returns how many were ended.
    pub fn end_blocked_for_role_change(&self) -> usize {
        // Sent under the lock, as `unblock` sends.
        self.clients
            .write()
            .values_mut()
            .filter_map(|info| {
                info.unblock_tx
                    .take()?
                    .send(crate::commands::blocking::Unblock::RoleChange)
                    .ok()
            })
            .count()
    }

    /// What the clients' query buffers hold, and what is waiting to be
    /// written to them, the replicas' apart: `(mem_clients_normal,
    /// mem_clients_slaves)` (#152).
    pub fn buffer_totals(&self) -> (u64, u64) {
        let (mut normal, mut replicas) = (0u64, 0u64);
        for info in self.clients.read().values() {
            let (len, free) = info.query_buffer.values();
            let used = len + free + info.activity.memory();
            if info.flags.contains('S') {
                replicas += used;
            } else {
                normal += used;
            }
        }
        (normal, replicas)
    }

    /// The largest query buffer (what it holds and its spare room) and the
    /// most output waiting to be written, each of one client, among those
    /// connected now: `INFO`'s `client_recent_max_input_buffer` and
    /// `client_recent_max_output_buffer`.
    pub fn max_buffers(&self) -> (u64, u64) {
        let (mut input, mut output) = (0u64, 0u64);
        for info in self.clients.read().values() {
            let (len, free) = info.query_buffer.values();
            input = input.max(len + free);
            output = output.max(info.activity.output());
        }
        (input, output)
    }

    pub fn register_push_tx(&self, id: u64, tx: mpsc::Sender<Vec<u8>>) {
        if let Some(info) = self.clients.write().get_mut(&id) {
            info.push_tx = Some(tx);
        }
    }

    /// `n` commands run by a script client `id` ran: see
    /// [`Activity::add_commands`].
    pub fn add_commands(&self, id: u64, n: u64) {
        if let Some(info) = self.clients.read().get(&id) {
            info.activity.add_commands(n);
        }
    }

    /// Send the kill signal to a client. Returns true if the client was found
    /// and the signal was sent, false if no such client exists or was already killed.
    pub fn kill(&self, id: u64) -> bool {
        let mut clients = self.clients.write();
        let should_remove = if let Some(info) = clients.get_mut(&id) {
            if let Some(tx) = info.kill_tx.take() {
                let _ = tx.send(());
                true
            } else {
                false
            }
        } else {
            false
        };
        if should_remove {
            clients.remove(&id);
        }
        should_remove
    }

    pub fn update(&self, id: u64, f: impl FnOnce(&mut ClientInfo)) {
        if let Some(info) = self.clients.write().get_mut(&id) {
            f(info);
        }
    }

    /// The connection's [`Activity`], while it is connected.
    pub fn activity(&self, id: u64) -> Option<Arc<Activity>> {
        self.clients
            .read()
            .get(&id)
            .map(|info| Arc::clone(&info.activity))
    }

    pub fn list(&self) -> Vec<ClientInfo> {
        // ClientInfo no longer derives Clone (kill_tx isn't Clone).
        // Build list lines directly instead of cloning.
        self.clients
            .read()
            .values()
            .map(|c| ClientInfo {
                id: c.id,
                addr: c.addr.clone(),
                laddr: c.laddr.clone(),
                user: c.user.clone(),
                name: c.name.clone(),
                db: c.db,
                flags: c.flags.clone(),
                connected_at: c.connected_at,
                activity: Arc::clone(&c.activity),
                query_buffer: Arc::clone(&c.query_buffer),
                no_evict: c.no_evict,
                no_touch: c.no_touch,
                blocked: c.blocked,
                asking: c.asking,
                readonly: c.readonly,
                tracking: c.tracking,
                tracking_bcast: c.tracking_bcast,
                tracking_prefixes: c.tracking_prefixes.clone(),
                tracking_redirect: c.tracking_redirect,
                tracking_redirect_broken: c.tracking_redirect_broken,
                push_tx: c.push_tx.clone(),
                kill_tx: None,
                socket: AtomicI32::new(-1),
                unblock_tx: None,
                blocked_with_timeout: false,
                tracking_optin: c.tracking_optin,
                tracking_optout: c.tracking_optout,
                tracking_caching_next: c.tracking_caching_next,
                tracking_noloop: c.tracking_noloop,
                lib_name: c.lib_name.clone(),
                lib_ver: c.lib_ver.clone(),
                glide: c.glide,
                resp: c.resp,
                replica_listening_port: c.replica_listening_port,
                replica_ip_address: c.replica_ip_address.clone(),
                replica_node_id: c.replica_node_id.clone(),
                replica_run_id: c.replica_run_id.clone(),
                replica_takes_digest: c.replica_takes_digest,
                replica_lost_data: c.replica_lost_data,
                replica_vset_quant: c.replica_vset_quant,
                replica_slot_imports: c.replica_slot_imports,
                replica_kdb_blocks: c.replica_kdb_blocks,
                replica_empty_lines: c.replica_empty_lines,
                replica_handshake: c.replica_handshake,
                subscriptions: c.subscriptions,
            })
            .collect()
    }

    pub fn get(&self, id: u64) -> Option<ClientInfo> {
        self.clients.read().get(&id).map(|c| ClientInfo {
            id: c.id,
            addr: c.addr.clone(),
            laddr: c.laddr.clone(),
            user: c.user.clone(),
            name: c.name.clone(),
            db: c.db,
            flags: c.flags.clone(),
            connected_at: c.connected_at,
            activity: Arc::clone(&c.activity),
            query_buffer: Arc::clone(&c.query_buffer),
            no_evict: c.no_evict,
            no_touch: c.no_touch,
            blocked: c.blocked,
            asking: c.asking,
            readonly: c.readonly,
            kill_tx: None,
            socket: AtomicI32::new(-1),
            unblock_tx: None,
            blocked_with_timeout: false,
            tracking: c.tracking,
            tracking_bcast: c.tracking_bcast,
            tracking_prefixes: c.tracking_prefixes.clone(),
            tracking_redirect: c.tracking_redirect,
            tracking_redirect_broken: c.tracking_redirect_broken,
            push_tx: c.push_tx.clone(),
            tracking_optin: c.tracking_optin,
            tracking_optout: c.tracking_optout,
            tracking_caching_next: c.tracking_caching_next,
            tracking_noloop: c.tracking_noloop,
            lib_name: c.lib_name.clone(),
            lib_ver: c.lib_ver.clone(),
            glide: c.glide,
            resp: c.resp,
            replica_listening_port: c.replica_listening_port,
            replica_ip_address: c.replica_ip_address.clone(),
            replica_node_id: c.replica_node_id.clone(),
            replica_run_id: c.replica_run_id.clone(),
            replica_takes_digest: c.replica_takes_digest,
            replica_lost_data: c.replica_lost_data,
            replica_vset_quant: c.replica_vset_quant,
            replica_slot_imports: c.replica_slot_imports,
            replica_kdb_blocks: c.replica_kdb_blocks,
            replica_empty_lines: c.replica_empty_lines,
            replica_handshake: c.replica_handshake,
            subscriptions: c.subscriptions,
        })
    }

    /// Whether the client has issued `READONLY` (cluster replica reads).
    #[inline]
    pub fn get_readonly(&self, id: u64) -> bool {
        self.clients
            .read()
            .get(&id)
            .map(|c| c.readonly)
            .unwrap_or(false)
    }

    #[inline]
    pub fn get_resp(&self, id: u64) -> u8 {
        self.clients.read().get(&id).map(|c| c.resp).unwrap_or(2)
    }

    /// Whether the connection named itself a GLIDE client
    /// (`CLIENT SETINFO LIB-NAME`). Read by the search commands only.
    #[inline]
    pub fn get_glide(&self, id: u64) -> bool {
        self.clients.read().get(&id).is_some_and(|c| c.glide)
    }

    /// Whether the client has `CLIENT TRACKING` on.
    #[cfg(all(feature = "lua", target_os = "linux"))]
    pub fn is_tracking(&self, id: u64) -> bool {
        self.clients.read().get(&id).is_some_and(|c| c.tracking)
    }

    /// The `NO-TOUCH` flag. A connection's loop keeps its own copy for the
    /// command dispatcher; it reads this back only after a command that
    /// can have changed it — `CLIENT` or `EXEC` — has run (#566).
    pub fn get_no_touch(&self, id: u64) -> bool {
        self.clients
            .read()
            .get(&id)
            .map(|c| c.no_touch)
            .unwrap_or(false)
    }

    /// Hot-path accessor for the cluster routing layer. Returns just the
    /// asking flag without cloning the entire ClientInfo. Called on every
    /// command, so it must avoid allocation.
    pub fn get_asking(&self, id: u64) -> bool {
        self.clients
            .read()
            .get(&id)
            .map(|c| c.asking)
            .unwrap_or(false)
    }

    /// `CLIENT LIST`: the lines of the clients `filter` matches, oldest
    /// connection first.
    pub fn list_lines(&self, filter: &ClientFilter, me: u64) -> String {
        let clients = self.clients.read();
        let mut matching: Vec<&ClientInfo> = clients
            .values()
            .filter(|client| filter.matches(client, me))
            .collect();
        matching.sort_by_key(|client| client.id);
        matching
            .iter()
            .map(|client| client.to_list_line())
            .collect()
    }

    /// `CLIENT KILL`: close the clients `filter` matches. Returns how many,
    /// and whether the client that asked is one of them — its connection
    /// closes once it has had its reply.
    /// A client has left the registry: if it had tracking on, there is one
    /// tracking client fewer. Counted here, where the client goes, and not
    /// at the end of its connection's loop — which a connection that ends
    /// on an error, or is killed, does not reach with the client still
    /// listed.
    fn no_longer_tracking(gone: Option<ClientInfo>) {
        if gone.is_some_and(|client| client.tracking)
            && crate::tracking::TRACKING_CLIENT_COUNT.fetch_sub(1, Ordering::Relaxed) == 1
        {
            crate::tracking::nobody_tracks();
        }
    }

    /// `timeout`: close the clients idle for more than `limit` seconds, as
    /// `CLIENT KILL` closes them, and say how many. As in Redis, not a
    /// replica (one in its handshake included), a master's link or a
    /// `MONITOR`, nor a client blocked in a command, subscribed to anything,
    /// or in the middle of a command; a client in a transaction or watching
    /// keys is closed like any other. The clients are looked at a chunk at a
    /// time under the read lock, and those found again under the write
    /// lock, so that one that has woken meanwhile is left alone; neither
    /// lock is held across every client, nor while the log is written.
    pub fn close_idle(&self, limit: u64) -> usize {
        const CHUNK: usize = 256;
        fn closes(client: &ClientInfo, now: u64, limit: u64) -> bool {
            client.flags == "N"
                && !client.replica_handshake
                && !client.blocked
                && client.subscriptions.iter().all(|n| *n == 0)
                && client.kill_tx.is_some()
                && client.activity.idle_past(now, limit)
        }
        let now = now_seconds();
        let ids: Vec<u64> = self.clients.read().keys().copied().collect();
        let mut closed = Vec::new();
        for chunk in ids.chunks(CHUNK) {
            let idle: Vec<u64> = {
                let clients = self.clients.read();
                chunk
                    .iter()
                    .filter(|id| clients.get(id).is_some_and(|c| closes(c, now, limit)))
                    .copied()
                    .collect()
            };
            if idle.is_empty() {
                continue;
            }
            let mut clients = self.clients.write();
            for id in idle {
                let Some(client) = clients.get_mut(&id) else {
                    continue;
                };
                if !closes(client, now, limit) {
                    continue;
                }
                if let Some(tx) = client.kill_tx.take() {
                    let _ = tx.send(());
                    closed.push((id, client.addr.clone()));
                }
                Self::no_longer_tracking(clients.remove(&id));
            }
        }
        for (id, addr) in &closed {
            log_verbose!("Closing idle client id={id} ({addr})");
        }
        closed.len()
    }

    pub fn kill_matching(&self, filter: &ClientFilter, me: u64) -> (usize, bool) {
        let mut clients = self.clients.write();
        let ids: Vec<u64> = clients
            .values()
            .filter(|client| filter.matches(client, me))
            .map(|client| client.id)
            .collect();
        let mut killed = 0;
        for id in &ids {
            if let Some(client) = clients.get_mut(id)
                && let Some(tx) = client.kill_tx.take()
            {
                // The one asking still has a reply to be sent: its
                // connection closes once that is written.
                if *id == me {
                    client
                        .activity
                        .closing_after_reply
                        .store(true, Ordering::Relaxed);
                } else {
                    shut_socket(client);
                }
                let _ = tx.send(());
                killed += 1;
            }
            // And it stays listed until its connection has closed.
            if *id != me {
                Self::no_longer_tracking(clients.remove(id));
            }
        }
        (killed, ids.contains(&me))
    }

    /// The clients with tracking on.
    pub fn tracking_ids(&self) -> Vec<u64> {
        self.clients
            .read()
            .values()
            .filter(|client| client.tracking)
            .map(|client| client.id)
            .collect()
    }

    pub fn find_by_addr(&self, addr: &str) -> Option<u64> {
        self.clients
            .read()
            .values()
            .find(|c| c.addr == addr)
            .map(|c| c.id)
    }
}

pub fn new_client_registry() -> ClientRegistry {
    Arc::new(ClientRegistryInner::new())
}

/// Start the `timeout` sweep for `registry`: once a second, while
/// `timeout` is set, the clients idle for longer are closed
/// ([`ClientRegistryInner::close_idle`]). On a thread of its own, which
/// ends once the registry has gone.
pub fn start_idle_sweep(registry: &ClientRegistry) {
    use crate::cpus::BuilderExt;
    let registry = Arc::downgrade(registry);
    let spawned = std::thread::Builder::new()
        .name("kividb-idle".into())
        .spawn_released(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let Some(registry) = registry.upgrade() else {
                    return;
                };
                let limit = IDLE_TIMEOUT_SECS.load(Ordering::Relaxed);
                if limit > 0 {
                    registry.close_idle(limit);
                }
            }
        });
    if let Err(e) = spawned {
        crate::log_warn!("timeout: cannot start the idle client sweep: {e}");
    }
}

impl Default for ClientRegistryInner {
    fn default() -> Self {
        Self::new()
    }
}

/// See [`ClientRegistry::blocked_in`]: the client stops being blocked when
/// this is dropped.
pub struct BlockedIn<'a> {
    registry: &'a ClientRegistryInner,
    id: u64,
}

impl Drop for BlockedIn<'_> {
    fn drop(&mut self) {
        self.registry.set_blocked(self.id, None, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn files_that_did_not_fit_are_not_reserved() {
        // Other tests may reserve meanwhile, but none gets as many.
        const MORE: usize = usize::MAX / 2;
        for _ in 0..2 {
            // As in `fit_to_limit`, they count while it looks. Nobody else reserves
            // then.
            let refused = reserve_fitting(MORE, || {
                assert_eq!(TIER_FILES.load(Ordering::Relaxed), MORE);
                assert!(reserved_fds() > MORE);
                Err("no room".into())
            });
            assert_eq!(refused, Err("no room".into()));
            assert!(TIER_FILES.load(Ordering::Relaxed) < MORE);
        }
    }

    #[test]
    fn slots_stop_at_the_limit_and_come_back_when_dropped() {
        let registry = new_client_registry();
        let held: Vec<_> = std::iter::from_fn(|| ClientRegistryInner::admit_up_to(&registry, 3))
            .take(10)
            .collect();
        assert_eq!(held.len(), 3);
        assert_eq!(registry.slots_held(), 3);
        drop(held);
        assert_eq!(registry.slots_held(), 0);
        assert!(ClientRegistryInner::admit_up_to(&registry, 3).is_some());
        assert!(ClientRegistryInner::admit_up_to(&registry, 0).is_none());
    }

    /// Taken at once from many threads, no more than the limit are given.
    #[test]
    fn slots_taken_at_once_never_pass_the_limit() {
        let registry = new_client_registry();
        let held = std::thread::scope(|s| {
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        (0..100)
                            .filter_map(|_| ClientRegistryInner::admit_up_to(&registry, 50))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(held.len(), 50);
        drop(held);
        assert_eq!(registry.slots_held(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn clients_fit_under_the_open_file_limit_less_what_is_reserved() {
        use super::clients_for;
        assert_eq!(clients_for(10_032, 10_000, 32), 10_000);
        assert_eq!(clients_for(1_024, 10_000, 32), 992);
        assert_eq!(clients_for(1_024, 10_000, 72), 952);
        assert_eq!(clients_for(33, 10_000, 32), 1);
        assert_eq!(clients_for(32, 10_000, 32), 0);
        assert_eq!(clients_for(0, 10_000, 32), 0);
        assert_eq!(
            clients_for(libc::RLIM_INFINITY, u32::MAX as usize, 32),
            u32::MAX as usize
        );
        assert_eq!(clients_for(1_024, 10_000, usize::MAX), 0);
    }

    fn after(commands: &[&[&str]]) -> String {
        let activity = Activity::default();
        for command in commands {
            let cmd: Vec<&[u8]> = command.iter().map(|word| word.as_bytes()).collect();
            activity.record(&cmd, 3);
        }
        assert_eq!(activity.db(), 3);
        activity.last_cmd()
    }

    #[test]
    fn the_last_command_is_the_one_shown() {
        assert_eq!(Activity::default().last_cmd(), "NULL");
        assert_eq!(after(&[&["GET", "key"]]), "get");
        assert_eq!(after(&[&["Client", "LIST"]]), "client|list");
        assert_eq!(after(&[&["PING"]]), "ping");
    }

    /// A shorter name after a longer one: nothing of the longer one is left
    /// showing, though its later bytes are still where they were written.
    #[test]
    fn a_shorter_command_after_a_longer_one() {
        assert_eq!(
            after(&[
                &["GEORADIUSBYMEMBER_RO", "a-long-key-name-here"],
                &["GET", "k"]
            ]),
            "get"
        );
        assert_eq!(
            after(&[&["CLIENT", "NO-EVICT-AND-MORE"], &["CONFIG", "GET"]]),
            "config|get"
        );
        assert_eq!(after(&[&["CLIENT", "TRACKINGINFO"], &["CLIENT"]]), "client");
        // Names are kept to their first 24 bytes; a subcommand is of 16 at
        // most.
        assert_eq!(
            after(&[&["ABCDEFGHIJKLMNOPQRSTUVWXYZ0123"]]),
            "abcdefghijklmnopqrstuvwx"
        );
        assert_eq!(
            after(&[&["CLIENT", "ABCDEFGHIJKLMNOP"]]),
            "client|abcdefghijklmnop"
        );
        assert_eq!(after(&[&["CLIENT", "ABCDEFGHIJKLMNOPQ"]]), "client");
    }

    /// A client that has just been created is idle only for the instant since.
    #[test]
    fn a_new_client_has_hardly_been_idle() {
        let activity = Activity::default();
        activity.touch();
        assert!(activity.idle_seconds() <= 1);
    }

    /// Idle time is the gap between the last interaction and now, and it
    /// grows as that gap widens.
    #[test]
    fn idle_time_grows_with_the_clock() {
        let activity = Activity::default();
        activity.touch();
        let at = activity.interaction_at();
        assert_eq!(activity.idle_seconds_at(at), 0);
        assert_eq!(activity.idle_seconds_at(at + 5), 5);
        assert_eq!(activity.idle_seconds_at(at + 30), 30);
    }

    /// An interaction from now clears the idle time.
    #[test]
    fn interacting_resets_the_idle_clock() {
        let activity = Activity::default();
        activity.touch();
        let at = activity.interaction_at();
        assert_eq!(activity.idle_seconds_at(at + 42), 42);
        // A later interaction moves the recorded point to that later time.
        activity.last_interaction.store(at + 42, Ordering::Relaxed);
        assert_eq!(activity.idle_seconds_at(at + 42), 0);
        assert_eq!(activity.idle_seconds_at(at + 45), 3);
    }

    /// Reading the idle time does not itself count as an interaction, so a
    /// `CLIENT LIST` of a client leaves its timer running.
    #[test]
    fn reading_the_idle_time_does_not_reset_it() {
        let activity = Activity::default();
        activity.touch();
        let at = activity.interaction_at();
        // Several reads at the same clock reading keep the same interaction
        // point, so the reported idle never falls back to zero by being read.
        assert_eq!(activity.interaction_at(), at);
        assert_eq!(activity.idle_seconds_at(at + 7), 7);
        assert_eq!(activity.interaction_at(), at);
        assert_eq!(activity.idle_seconds_at(at + 7), 7);
        assert_eq!(activity.interaction_at(), at);
    }

    /// A socket read is the interaction: `touch` restarts the idle clock.
    /// `record` — the per-command bookkeeping — must not, so a pipeline of
    /// commands that arrived in one read does not keep pushing the clock.
    #[test]
    fn a_socket_read_resets_the_idle_clock_but_a_command_does_not() {
        let activity = Activity::default();
        activity.touch();
        let read_at = activity.interaction_at();
        assert_eq!(activity.idle_seconds_at(read_at + 20), 20);

        // Commands arrive from one read: recording them leaves the clock alone.
        activity.record(&[b"PING"], 0);
        activity.record(&[b"GET", b"k"], 0);
        assert_eq!(activity.interaction_at(), read_at);
        assert_eq!(activity.idle_seconds_at(read_at + 20), 20);

        // The next socket read is the interaction, and it restarts the clock.
        activity
            .last_interaction
            .store(read_at + 20, Ordering::Relaxed);
        assert_eq!(activity.idle_seconds_at(read_at + 20), 0);
        assert_eq!(activity.idle_seconds_at(read_at + 23), 3);
    }

    #[test]
    fn pubsub_dropped_is_shown_in_client_list_line() {
        let (info, _killed) = ClientInfo::new(1, "127.0.0.1:1234".into());
        assert_eq!(info.activity.pubsub_dropped(), 0);
        info.activity.add_pubsub_dropped();
        info.activity.add_pubsub_dropped();
        assert_eq!(info.activity.pubsub_dropped(), 2);
        let line = info.to_list_line();
        assert!(
            line.contains("pubsub-dropped=2\n"),
            "unexpected CLIENT LIST output: {line}"
        );
    }
}
