//! Pub/Sub: the hub that routes a published message to its subscribers, and
//! what a connection keeps while it is one.
//!
//! Every subscribed connection has one queue. A publish looks up who is
//! subscribed and appends to each of their queues; the connection's forwarder
//! task takes from its queue and writes to the socket. So a subscriber sees
//! messages in the order they were published, whichever of its channels and
//! patterns they came through, and none is ever left out of the middle: a
//! subscriber that cannot keep up is disconnected once its queue passes
//! `client-output-buffer-limit pubsub` (Redis's `32mb 8mb 60` by default;
//! `0 0 0` lets it grow without bound). See [`crate::output_limits`].
//!
//! A subscribed connection stays in its ordinary command loop. Under RESP3
//! it keeps every command; under RESP2 the loop allows it only
//! (P|S)SUBSCRIBE, (P|S)UNSUBSCRIBE, PING, QUIT and RESET until it has no
//! subscriptions left, when it is an ordinary connection again.

use crate::client_registry::{Activity, ClientRegistry};
use crate::cpus::BuilderExt as _;
use crate::output_limits::{Class, Limits, OutputLimits};
use ahash::{AHashMap, AHashSet};
use parking_lot::{Mutex, RwLock};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use tokio::sync::{Notify, mpsc};

/// What happens when a subscribed client's output buffer reaches
/// `client-output-buffer-limit pubsub` (hard limit, or soft limit for
/// longer than `soft_seconds`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum BackpressurePolicy {
    /// Close the slow subscriber (Redis default).
    #[default]
    Disconnect,
    /// Discard whole published messages (`message`, `pmessage`, `smessage`)
    /// until the subscriber's queue drains back under the limit.
    Drop,
}

impl BackpressurePolicy {
    pub fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("disconnect") {
            Some(Self::Disconnect)
        } else if s.eq_ignore_ascii_case("drop") {
            Some(Self::Drop)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disconnect => "disconnect",
            Self::Drop => "drop",
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Drop,
            _ => Self::Disconnect,
        }
    }

    fn as_u8(self) -> u8 {
        match self {
            Self::Disconnect => 0,
            Self::Drop => 1,
        }
    }
}

/// How much the forwarder takes from the queue for one write.
const BATCH_BYTES: usize = 256 << 10;

/// A channel's or a pattern's name: bytes, as Redis keeps them. They were
/// strings, a name that was not UTF-8 changed into another one, and
/// `PUBLISH` refused it (#161).
type Name = Arc<[u8]>;

const CHANNEL: usize = 0;
const PATTERN: usize = 1;
const SHARD: usize = 2;

/// One message on its way to one subscriber.
struct Delivery {
    kind: usize,
    /// What the subscriber subscribed to: the channel, or the pattern.
    subscription: Name,
    /// The whole frame as RESP2 writes it, built once for every subscriber
    /// it goes to through `subscription` (see [`frame`]).
    frame: Arc<[u8]>,
    /// A large payload, apart from `frame` (which then ends at its length
    /// line): copied once for every channel and pattern it goes through,
    /// and before the subscription table is locked (see
    /// [`SHARED_PAYLOAD_FROM`]).
    payload: Option<Arc<[u8]>>,
    /// Roughly what it costs to keep queued, and to send: the payload's and
    /// the channel's lengths and 64.
    weight: usize,
}

// ── Subscriber ────────────────────────────────────────────────────────────────

/// The hub's side of a subscribed connection.
struct Subscriber {
    client_id: u64,
    registry: ClientRegistry,
    queue: mpsc::UnboundedSender<Delivery>,
    /// Weight queued and not yet taken by the forwarder.
    pending: AtomicUsize,
    /// The server's `client-output-buffer-limit`s.
    limits: Arc<OutputLimits>,
    /// The connection's, where `CLIENT LIST` reads `omem` from.
    activity: Option<Arc<Activity>>,
    /// When `pending` went over the soft limit; 0 while it is under.
    over_soft_since: AtomicU64,
    /// Set once it has been disconnected for falling behind.
    closed: AtomicBool,
    /// What it is subscribed to right now, by kind. The forwarder checks a
    /// message against this as it writes, so that nothing for a channel
    /// follows the reply to its UNSUBSCRIBE.
    live: Mutex<[AHashSet<Name>; 3]>,
    /// Set from a SUBSCRIBE until its reply has been written: the forwarder
    /// waits, so that no message comes before the reply either. Set too by a
    /// message this connection publishes to itself, for the same reason: it
    /// comes after the reply to the command that published it (#23).
    hold: AtomicBool,
    released: Notify,
}

enum Offer {
    Queued,
    /// Already disconnected, or gone.
    Refused,
    /// This message took it over a limit in `disconnect` mode.
    Overflow,
    /// This message was discarded at the limit in `drop` mode.
    Dropped,
}

impl Subscriber {
    /// `from`: the connection that published it, if it was one.
    fn offer(&self, delivery: Delivery, from: Option<u64>, policy: BackpressurePolicy) -> Offer {
        if self.closed.load(Ordering::Relaxed) {
            return Offer::Refused;
        }
        let weight = delivery.weight;
        let pending = self.pending.fetch_add(weight, Ordering::Relaxed) + weight;
        self.note_pending(pending);
        // As Redis does: at the hard limit at once, over the soft limit once
        // it has been for longer than its seconds. 0 turns a limit off.
        let limit = self.limits.get(Class::PubSub);
        let over_soft = limit.soft != 0 && pending as u64 >= limit.soft;
        if (limit.hard != 0 && pending as u64 >= limit.hard)
            || (over_soft && self.over_soft_limit_too_long(limit.soft_seconds))
        {
            match policy {
                BackpressurePolicy::Disconnect => {
                    self.closed.store(true, Ordering::Relaxed);
                    return Offer::Overflow;
                }
                BackpressurePolicy::Drop => {
                    self.no_longer_pending(weight);
                    self.note_dropped();
                    return Offer::Dropped;
                }
            }
        }
        if !over_soft && self.over_soft_since.load(Ordering::Relaxed) != 0 {
            self.over_soft_since.store(0, Ordering::Relaxed);
        }
        // To itself: held until this connection's reply is written, as Redis
        // holds such a push until after the command (`pending_push_messages`).
        // Its forwarder would otherwise write it first, inside a script or a
        // transaction as for a plain PUBLISH. Set before it is queued, so the
        // forwarder sees the hold whenever it sees the message.
        if from == Some(self.client_id) {
            self.hold.store(true, Ordering::Release);
        }
        match self.queue.send(delivery) {
            Ok(()) => Offer::Queued,
            Err(_) => Offer::Refused,
        }
    }

    /// `weight` was taken by the forwarder, or is dropped: under the soft limit
    /// without it, its seconds begin anew. Whichever of the two comes last sees
    /// that, so both look.
    fn no_longer_pending(&self, weight: usize) {
        let pending = self.pending.fetch_sub(weight, Ordering::Relaxed) - weight;
        self.note_pending(pending);
        let soft = self.limits.get(Class::PubSub).soft;
        if soft == 0 || (pending as u64) < soft {
            self.over_soft_since.store(0, Ordering::Relaxed);
        }
    }

    fn over_soft_limit_too_long(&self, seconds: u64) -> bool {
        let now = crate::output_limits::now_secs();
        match self
            .over_soft_since
            .compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => false,
            Err(since) => now.saturating_sub(since) > seconds,
        }
    }

    /// What `CLIENT LIST` shows as the connection's `omem`.
    fn note_pending(&self, pending: usize) {
        if let Some(activity) = &self.activity {
            activity.set_pubsub_output(pending);
        }
    }

    /// Record one dropped message globally (`INFO stats`) and per-client
    /// (`CLIENT LIST` / `CLIENT INFO`).
    fn note_dropped(&self) {
        crate::stats::PUBSUB_DROPPED_MESSAGES.fetch_add(1, Ordering::Relaxed);
        if let Some(activity) = &self.activity {
            activity.add_pubsub_dropped();
        }
    }

    /// What `CLIENT LIST` counts in the connection's `tot-mem` for the
    /// buffers its writer keeps (see `Outbox`).
    fn note_kept(&self, bytes: usize) {
        if let Some(activity) = &self.activity {
            activity.set_pubsub_kept(bytes);
        }
    }

    /// Close the connection of a subscriber that fell too far behind.
    fn disconnect(&self) {
        crate::stats::OUTPUT_BUFFER_LIMIT_DISCONNECTIONS.fetch_add(1, Ordering::Relaxed);
        log_warn!(
            "Client id={} closed: it is subscribed and {} bytes behind, over the \
             pub/sub output buffer limit",
            self.client_id,
            self.pending.load(Ordering::Relaxed)
        );
        self.registry.kill(self.client_id);
    }
}

// ── Hub ───────────────────────────────────────────────────────────────────────

type Table = AHashMap<Name, Vec<Arc<Subscriber>>>;

struct Shared {
    /// By kind: channels, patterns, shard channels. A name is in a table
    /// only while somebody is subscribed to it.
    tables: RwLock<[Table; 3]>,
    /// Subscriptions of every kind, so that a publish with nobody listening
    /// — every keyspace event on most servers — takes no lock.
    subscriptions: AtomicUsize,
    /// `client-output-buffer-limit` for normal and subscribed clients.
    limits: Arc<OutputLimits>,
    /// `pubsub-backpressure`: `disconnect` (0) or `drop` (1).
    backpressure: AtomicU8,
}

impl Shared {
    #[inline]
    fn backpressure(&self) -> BackpressurePolicy {
        BackpressurePolicy::from_u8(self.backpressure.load(Ordering::Relaxed))
    }
}

#[derive(Clone)]
pub struct PubSubHub {
    inner: Arc<Shared>,
}

impl Default for PubSubHub {
    fn default() -> Self {
        Self::new()
    }
}

impl PubSubHub {
    pub fn new() -> Self {
        Self::with_limits(&Limits::default())
    }

    /// A hub whose subscribers, and whose server's other clients, are held
    /// to `limits` (the configuration's `client-output-buffer-limit`).
    pub fn with_limits(limits: &Limits) -> Self {
        Self::with_limits_and_backpressure(limits, BackpressurePolicy::Disconnect)
    }

    /// A hub with `limits` and `backpressure` (`pubsub-backpressure`).
    pub fn with_limits_and_backpressure(limits: &Limits, backpressure: BackpressurePolicy) -> Self {
        let output = OutputLimits::default();
        for class in [Class::Normal, Class::PubSub] {
            output.set(class, limits.get(class));
        }
        let inner = Arc::new(Shared {
            tables: RwLock::new([Table::new(), Table::new(), Table::new()]),
            subscriptions: AtomicUsize::new(0),
            limits: Arc::new(output),
            backpressure: AtomicU8::new(backpressure.as_u8()),
        });
        watch_soft_limit(Arc::downgrade(&inner));
        Self { inner }
    }

    /// Current `pubsub-backpressure` policy.
    #[inline]
    pub fn backpressure(&self) -> BackpressurePolicy {
        self.inner.backpressure()
    }

    /// Update `pubsub-backpressure` at runtime (`CONFIG SET`).
    pub fn set_backpressure(&self, policy: BackpressurePolicy) {
        self.inner
            .backpressure
            .store(policy.as_u8(), Ordering::Relaxed);
    }

    /// The `client-output-buffer-limit`s of normal and subscribed clients,
    /// which `CONFIG SET` changes.
    pub fn limits(&self) -> &OutputLimits {
        &self.inner.limits
    }

    /// The same limits, shared: for a monitor, held to the `normal` class's
    /// (`monitor::connect`).
    pub fn shared_limits(&self) -> Arc<OutputLimits> {
        Arc::clone(&self.inner.limits)
    }

    fn add(&self, kind: usize, name: &Name, subscriber: &Arc<Subscriber>) {
        let mut tables = self.inner.tables.write();
        tables[kind]
            .entry(Arc::clone(name))
            .or_default()
            .push(Arc::clone(subscriber));
        self.inner.subscriptions.fetch_add(1, Ordering::Relaxed);
    }

    fn remove(&self, kind: usize, name: &[u8], subscriber: &Arc<Subscriber>) {
        let mut tables = self.inner.tables.write();
        let Some(subscribers) = tables[kind].get_mut(name) else {
            return;
        };
        let Some(at) = subscribers.iter().position(|s| Arc::ptr_eq(s, subscriber)) else {
            return;
        };
        subscribers.swap_remove(at);
        if subscribers.is_empty() {
            tables[kind].remove(name);
        }
        self.inner.subscriptions.fetch_sub(1, Ordering::Relaxed);
    }

    // ── Publish ───────────────────────────────────────────────────────────

    /// To the channel's subscribers and to those of every pattern it matches.
    /// Returns how many subscriptions it was delivered to — a client that has
    /// both the channel and a matching pattern counts twice, as in Redis. One
    /// that this message takes over its output buffer limit in `disconnect`
    /// mode counts too, as in Redis, which queues the message and then
    /// disconnects it (#774). In `drop` mode, a subscriber whose message is
    /// discarded at the limit is not counted because the message was not queued.
    pub fn publish(
        &self,
        channel: &(impl AsRef<[u8]> + ?Sized),
        payload: impl AsRef<[u8]>,
    ) -> usize {
        self.publish_from(channel, payload, None)
    }

    /// [`publish`](Self::publish), by the connection `from`: what it sends
    /// itself waits for its reply (see `Subscriber::hold`).
    pub fn publish_from(
        &self,
        channel: &(impl AsRef<[u8]> + ?Sized),
        payload: impl AsRef<[u8]>,
        from: Option<u64>,
    ) -> usize {
        if self.inner.subscriptions.load(Ordering::Relaxed) == 0 {
            return 0;
        }
        let (channel, payload) = (channel.as_ref(), payload.as_ref());
        let weight = payload.len() + channel.len() + 64;
        let shared = shared_payload(payload);
        let policy = self.inner.backpressure();
        let mut delivered = 0;
        let mut overflowed: Vec<Arc<Subscriber>> = Vec::new();
        {
            let tables = self.inner.tables.read();
            if let Some((key, subscribers)) = tables[CHANNEL].get_key_value(channel) {
                let frame = frame(CHANNEL, key, channel, payload, &shared);
                for subscriber in subscribers {
                    let delivery = Delivery {
                        kind: CHANNEL,
                        subscription: Arc::clone(key),
                        frame: Arc::clone(&frame),
                        payload: shared.clone(),
                        weight,
                    };
                    delivered += hand_over(subscriber, delivery, from, policy, &mut overflowed);
                }
            }
            // One frame for each pattern the channel matches, however many
            // subscribe to it: Redis too matches each pattern once.
            for (pattern, subscribers) in &tables[PATTERN] {
                if !glob_matches(pattern, channel) {
                    continue;
                }
                let frame = frame(PATTERN, pattern, channel, payload, &shared);
                for subscriber in subscribers {
                    let delivery = Delivery {
                        kind: PATTERN,
                        subscription: Arc::clone(pattern),
                        frame: Arc::clone(&frame),
                        payload: shared.clone(),
                        weight,
                    };
                    delivered += hand_over(subscriber, delivery, from, policy, &mut overflowed);
                }
            }
        }
        // With the tables unlocked: closing a connection ends its
        // subscriptions, which locks them.
        for subscriber in overflowed {
            subscriber.disconnect();
        }
        delivered
    }

    pub fn spublish(
        &self,
        shard: &(impl AsRef<[u8]> + ?Sized),
        payload: impl AsRef<[u8]>,
    ) -> usize {
        self.spublish_from(shard, payload, None)
    }

    /// [`spublish`](Self::spublish), by the connection `from`.
    pub fn spublish_from(
        &self,
        shard: &(impl AsRef<[u8]> + ?Sized),
        payload: impl AsRef<[u8]>,
        from: Option<u64>,
    ) -> usize {
        if self.inner.subscriptions.load(Ordering::Relaxed) == 0 {
            return 0;
        }
        let (shard, payload) = (shard.as_ref(), payload.as_ref());
        let weight = payload.len() + shard.len() + 64;
        let shared = shared_payload(payload);
        let policy = self.inner.backpressure();
        let mut delivered = 0;
        let mut overflowed: Vec<Arc<Subscriber>> = Vec::new();
        {
            let tables = self.inner.tables.read();
            if let Some((key, subscribers)) = tables[SHARD].get_key_value(shard) {
                let frame = frame(SHARD, key, shard, payload, &shared);
                for subscriber in subscribers {
                    let delivery = Delivery {
                        kind: SHARD,
                        subscription: Arc::clone(key),
                        frame: Arc::clone(&frame),
                        payload: shared.clone(),
                        weight,
                    };
                    delivered += hand_over(subscriber, delivery, from, policy, &mut overflowed);
                }
            }
        }
        for subscriber in overflowed {
            subscriber.disconnect();
        }
        delivered
    }

    // ── PUBSUB introspection ──────────────────────────────────────────────

    fn names(&self, kind: usize, pattern: Option<&[u8]>) -> Vec<Name> {
        let tables = self.inner.tables.read();
        let mut names: Vec<Name> = tables[kind]
            .keys()
            .filter(|name| pattern.map(|p| glob_matches(p, name)).unwrap_or(true))
            .cloned()
            .collect();
        names.sort();
        names
    }

    fn counts(&self, kind: usize, names: &[&[u8]]) -> Vec<(Name, usize)> {
        let tables = self.inner.tables.read();
        names
            .iter()
            .map(|name| {
                (
                    Name::from(*name),
                    tables[kind].get(*name).map(Vec::len).unwrap_or(0),
                )
            })
            .collect()
    }

    pub fn channels(&self, pattern: Option<&[u8]>) -> Vec<Name> {
        self.names(CHANNEL, pattern)
    }

    pub fn numsub(&self, names: &[&[u8]]) -> Vec<(Name, usize)> {
        self.counts(CHANNEL, names)
    }

    /// How many channels, patterns and shard channels have a subscriber.
    pub fn totals(&self) -> (usize, usize, usize) {
        let tables = self.inner.tables.read();
        (
            tables[CHANNEL].len(),
            tables[PATTERN].len(),
            tables[SHARD].len(),
        )
    }

    /// The number of distinct patterns subscribed to, by however many clients.
    pub fn numpat(&self) -> usize {
        self.inner.tables.read()[PATTERN].len()
    }

    pub fn shard_channels(&self, pattern: Option<&[u8]>) -> Vec<Name> {
        self.names(SHARD, pattern)
    }

    pub fn shardnumsub(&self, names: &[&[u8]]) -> Vec<(Name, usize)> {
        self.counts(SHARD, names)
    }
}

/// Every second: a subscriber that has stayed over the soft limit for
/// longer than its seconds is disconnected. It was found out only when another message
/// was published to it, so one left behind by a burst stayed connected, and
/// holding its memory, for as long as nothing more came (#161). Ends with the
/// hub.
fn watch_soft_limit(shared: std::sync::Weak<Shared>) {
    let _ = std::thread::Builder::new()
        .name("kividb-pubsub-limit".into())
        .spawn_released(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                if shared.subscriptions.load(Ordering::Relaxed) == 0 {
                    continue;
                }
                // With the tables unlocked, as `publish` does.
                for subscriber in cut_off_late(&shared, crate::output_limits::now_secs()) {
                    subscriber.disconnect();
                }
            }
        });
}

/// The subscribers over the soft limit for longer than its seconds at `now`,
/// marked closed, for the caller to disconnect. In `drop` mode, subscribers
/// are not disconnected; `offer` drops incoming messages instead.
fn cut_off_late(shared: &Shared, now: u64) -> Vec<Arc<Subscriber>> {
    let mut late: Vec<Arc<Subscriber>> = Vec::new();
    if shared.backpressure() == BackpressurePolicy::Drop {
        return late;
    }
    let limit = shared.limits.get(Class::PubSub);
    if limit.soft == 0 {
        return late;
    }
    for table in shared.tables.read().iter() {
        for subscriber in table.values().flatten() {
            let since = subscriber.over_soft_since.load(Ordering::Relaxed);
            if since != 0
                && now.saturating_sub(since) > limit.soft_seconds
                && subscriber.pending.load(Ordering::Relaxed) as u64 >= limit.soft
                && !late.iter().any(|seen| Arc::ptr_eq(seen, subscriber))
                && !subscriber.closed.swap(true, Ordering::Relaxed)
            {
                late.push(Arc::clone(subscriber));
            }
        }
    }
    late
}

/// 1 if the subscriber took the message, or was taken over its limit by it
/// in `disconnect` mode (Redis counts it, and then disconnects it); 0 if
/// already closed or dropped in `drop` mode.
fn hand_over(
    subscriber: &Arc<Subscriber>,
    delivery: Delivery,
    from: Option<u64>,
    policy: BackpressurePolicy,
    overflowed: &mut Vec<Arc<Subscriber>>,
) -> usize {
    match subscriber.offer(delivery, from, policy) {
        Offer::Queued => 1,
        Offer::Refused | Offer::Dropped => 0,
        Offer::Overflow => {
            overflowed.push(Arc::clone(subscriber));
            1
        }
    }
}

fn glob_matches(pattern: &[u8], text: &[u8]) -> bool {
    crate::commands::helpers::glob_match_bytes(pattern, text)
}

// ── Framing ───────────────────────────────────────────────────────────────────
//
// Messages and the replies to (un)subscribe commands are ordinary arrays
// under RESP2 and *push* frames (`>`) under RESP3 — Redis uses
// `addReplyPushLen` for both. A RESP3 client tells an out-of-band delivery
// from the reply to a command it issued by that tag. The framing is the
// connection's protocol at the moment of writing, so that a `HELLO` while
// subscribed changes it from the next frame on.
//
// A message's frame is built once, when it is published, for all the
// subscribers it goes to through one channel or pattern, as RESP2 writes it;
// it was framed again for each of them as it was written (#851). The RESP3
// push differs only in its first byte. A payload of `SHARED_PAYLOAD_FROM`
// bytes or more is copied once, before the subscription table is locked,
// and shared by the frames, as 1.2 shared it: copying 64 MB for each of three
// patterns with the table locked held up every SUBSCRIBE and PUBLISH behind it.

/// From this size a payload is kept apart from the frames (see above).
const SHARED_PAYLOAD_FROM: usize = 4 << 10;

/// The payload, copied once to be shared, if it is large.
fn shared_payload(payload: &[u8]) -> Option<Arc<[u8]>> {
    (payload.len() >= SHARED_PAYLOAD_FROM).then(|| Arc::from(payload))
}

/// `n` in decimal, without allocating.
fn write_count(out: &mut Vec<u8>, n: usize) {
    crate::resp::write::push_decimal(out, n as u64);
}

fn write_header(out: &mut Vec<u8>, resp: u8, items: usize) {
    out.push(if resp >= 3 { b'>' } else { b'*' });
    write_count(out, items);
    out.extend_from_slice(b"\r\n");
}

fn write_bulk(out: &mut Vec<u8>, data: &[u8]) {
    out.push(b'$');
    write_count(out, data.len());
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
}

/// The frame of a message published on `channel` for the subscribers of
/// `subscription` (a pattern for `PATTERN`), as RESP2 writes it; up to the
/// payload's length line only if the payload is `shared`.
fn frame(
    kind: usize,
    subscription: &[u8],
    channel: &[u8],
    payload: &[u8],
    shared: &Option<Arc<[u8]>>,
) -> Arc<[u8]> {
    let inline = if shared.is_some() { 0 } else { payload.len() };
    let mut out = Vec::with_capacity(subscription.len() + channel.len() + inline + 64);
    match kind {
        PATTERN => {
            write_header(&mut out, 2, 4);
            write_bulk(&mut out, b"pmessage");
            write_bulk(&mut out, subscription);
        }
        kind => {
            write_header(&mut out, 2, 3);
            let word: &[u8] = if kind == SHARD {
                b"smessage"
            } else {
                b"message"
            };
            write_bulk(&mut out, word);
        }
    }
    write_bulk(&mut out, channel);
    if shared.is_some() {
        out.push(b'$');
        write_count(&mut out, payload.len());
        out.extend_from_slice(b"\r\n");
    } else {
        write_bulk(&mut out, payload);
    }
    Arc::from(out)
}

/// A delivery's frame for a connection speaking `resp`: under RESP3 a push
/// (`>`) where RESP2 has an array (`*`).
fn write_delivery(out: &mut Vec<u8>, resp: u8, delivery: &Delivery) {
    let start = out.len();
    out.extend_from_slice(&delivery.frame);
    if let Some(payload) = &delivery.payload {
        out.extend_from_slice(payload);
        out.extend_from_slice(b"\r\n");
    }
    if resp >= 3 {
        out[start] = b'>';
    }
}

impl Delivery {
    /// The bytes [`write_delivery`] writes for it.
    fn len(&self) -> usize {
        self.frame.len() + self.payload.as_ref().map_or(0, |p| p.len() + 2)
    }
}

/// The reply to one name of a (un)subscribe command. `name` is `None` for an
/// unsubscribe-from-everything that found nothing to unsubscribe from.
fn write_ack(out: &mut Vec<u8>, resp: u8, word: &str, name: Option<&[u8]>, count: usize) {
    write_header(out, resp, 3);
    write_bulk(out, word.as_bytes());
    match name {
        Some(name) => write_bulk(out, name),
        None if resp >= 3 => out.extend_from_slice(b"_\r\n"),
        None => out.extend_from_slice(b"$-1\r\n"),
    }
    out.push(b':');
    out.extend_from_slice(count.to_string().as_bytes());
    out.extend_from_slice(b"\r\n");
}

// ── A connection's subscriptions ──────────────────────────────────────────────

/// Commands handled by [`Subscriptions::handle`].
pub fn is_subscription_command(name: &str) -> bool {
    matches!(
        name,
        "SUBSCRIBE" | "PSUBSCRIBE" | "SSUBSCRIBE" | "UNSUBSCRIBE" | "PUNSUBSCRIBE" | "SUNSUBSCRIBE"
    )
}

/// What a RESP2 connection that has subscriptions is told instead of having
/// `name` run, if anything: Redis allows it only the subscription commands,
/// PING, QUIT and RESET, and answers PING with an array so that the reply
/// can be told from a message.
pub fn resp2_subscriber_reply(name: &str, cmd: &[&[u8]]) -> Option<Vec<u8>> {
    match name {
        "QUIT" | "RESET" => None,
        _ if is_subscription_command(name) => None,
        "PING" => {
            let mut out = Vec::new();
            write_header(&mut out, 2, 2);
            write_bulk(&mut out, b"pong");
            write_bulk(&mut out, cmd.get(1).copied().unwrap_or(b""));
            Some(out)
        }
        _ => Some(
            format!(
                "-ERR Can't execute '{}': only (P|S)SUBSCRIBE / (P|S)UNSUBSCRIBE / PING / \
                 QUIT / RESET are allowed in this context\r\n",
                name.to_lowercase()
            )
            .into_bytes(),
        ),
    }
}

/// The connection's side of its subscriptions. Dropping it ends them all.
pub struct Subscriptions {
    hub: PubSubHub,
    me: Arc<Subscriber>,
    /// In the order they were subscribed to, by kind.
    names: [Vec<Name>; 3],
    forwarder: Option<tokio::task::JoinHandle<()>>,
}

/// A connection's subscriptions, none yet, and the queue its messages will
/// arrive on. The caller starts a task that writes what [`Outbox::next`]
/// yields to the socket, and gives it to [`Subscriptions::forwarded_by`].
pub fn connect(
    hub: &PubSubHub,
    registry: ClientRegistry,
    client_id: u64,
) -> (Subscriptions, Outbox) {
    let (queue, rx) = mpsc::unbounded_channel();
    let activity = registry.activity(client_id);
    let me = Arc::new(Subscriber {
        client_id,
        registry,
        queue,
        pending: AtomicUsize::new(0),
        limits: Arc::clone(&hub.inner.limits),
        activity,
        over_soft_since: AtomicU64::new(0),
        closed: AtomicBool::new(false),
        live: Mutex::new([AHashSet::new(), AHashSet::new(), AHashSet::new()]),
        hold: AtomicBool::new(false),
        released: Notify::new(),
    });
    let subscriptions = Subscriptions {
        hub: hub.clone(),
        me: Arc::clone(&me),
        names: [Vec::new(), Vec::new(), Vec::new()],
        forwarder: None,
    };
    (
        subscriptions,
        Outbox {
            rx,
            me,
            deliveries: Vec::new(),
            frames: Vec::new(),
        },
    )
}

impl Subscriptions {
    /// The task writing this connection's messages; stopped when the
    /// subscriptions end.
    pub fn forwarded_by(&mut self, task: tokio::task::JoinHandle<()>) {
        self.forwarder = Some(task);
    }

    /// Channels, patterns and shard channels together: while it is not 0,
    /// the connection is subscribed.
    pub fn total(&self) -> usize {
        self.names.iter().map(Vec::len).sum()
    }

    /// The count a reply to a (un)subscribe of `kind` carries, as in Redis:
    /// shard channels for `SSUBSCRIBE`/`SUNSUBSCRIBE`, channels and patterns
    /// together for the others.
    fn count_for(&self, kind: usize) -> usize {
        if kind == SHARD {
            self.names[SHARD].len()
        } else {
            self.names[CHANNEL].len() + self.names[PATTERN].len()
        }
    }

    /// The replies written so far have reached the socket: messages may
    /// follow them.
    pub fn flushed(&self) {
        if self.me.hold.swap(false, Ordering::AcqRel) {
            self.me.released.notify_one();
        }
    }

    /// Run one subscription command; the replies go out with the
    /// connection's other replies, in order. (In a cluster, see
    /// [`shard_subscribe_refusal`] first.)
    pub fn handle(&mut self, cmd: &[&[u8]], resp: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let Some(first) = cmd.first() else {
            return out;
        };
        let name = String::from_utf8_lossy(first).to_ascii_uppercase();
        let (kind, subscribing, word) = match name.as_str() {
            "SUBSCRIBE" => (CHANNEL, true, "subscribe"),
            "PSUBSCRIBE" => (PATTERN, true, "psubscribe"),
            "SSUBSCRIBE" => (SHARD, true, "ssubscribe"),
            "UNSUBSCRIBE" => (CHANNEL, false, "unsubscribe"),
            "PUNSUBSCRIBE" => (PATTERN, false, "punsubscribe"),
            "SUNSUBSCRIBE" => (SHARD, false, "sunsubscribe"),
            _ => return out,
        };

        if subscribing {
            if cmd.len() < 2 {
                return format!("-ERR wrong number of arguments for '{word}' command\r\n")
                    .into_bytes();
            }
            // A subscription is memory, and Redis 8.10 refuses a new one past
            // `maxmemory` as it refuses a write. Only under `noeviction`:
            // under an evicting policy the next write makes room, and these
            // commands do not go through the eviction a write does.
            if crate::commands::handler::check_memory_limit()
                && crate::eviction::policy() == crate::eviction::Policy::NoEviction
                && !crate::store::demote::makes_room()
            {
                return b"-OOM command not allowed when used memory > 'maxmemory'.\r\n".to_vec();
            }
            // Before the hub knows: whatever is published from here on waits
            // for these replies to be written.
            self.me.hold.store(true, Ordering::Release);
            for raw in &cmd[1..] {
                let target: Name = Name::from(*raw);
                let new = self.me.live.lock()[kind].insert(Arc::clone(&target));
                if new {
                    self.names[kind].push(Arc::clone(&target));
                    self.hub.add(kind, &target, &self.me);
                }
                write_ack(
                    &mut out,
                    resp,
                    word,
                    Some(target.as_ref()),
                    self.count_for(kind),
                );
            }
        } else if cmd.len() == 1 {
            let all = std::mem::take(&mut self.names[kind]);
            if all.is_empty() {
                write_ack(&mut out, resp, word, None, self.count_for(kind));
            }
            let others = self.count_for(kind);
            for (done, target) in all.iter().enumerate() {
                self.forget(kind, target);
                write_ack(
                    &mut out,
                    resp,
                    word,
                    Some(target.as_ref()),
                    others + all.len() - done - 1,
                );
            }
        } else {
            for raw in &cmd[1..] {
                if let Some(at) = self.names[kind].iter().position(|n| **n == **raw) {
                    let target = self.names[kind].remove(at);
                    self.forget(kind, &target);
                }
                write_ack(&mut out, resp, word, Some(raw), self.count_for(kind));
            }
        }

        let counts = [
            self.names[CHANNEL].len(),
            self.names[PATTERN].len(),
            self.names[SHARD].len(),
        ];
        self.me
            .registry
            .update(self.me.client_id, |info| info.subscriptions = counts);
        out
    }

    /// End one subscription, already taken out of `names`.
    fn forget(&self, kind: usize, target: &[u8]) {
        // First, so that what is still queued for it is not written.
        self.me.live.lock()[kind].remove(target);
        self.hub.remove(kind, target, &self.me);
    }
}

impl Drop for Subscriptions {
    fn drop(&mut self) {
        for kind in [CHANNEL, PATTERN, SHARD] {
            for target in std::mem::take(&mut self.names[kind]) {
                self.forget(kind, &target);
            }
        }
        if let Some(task) = self.forwarder.take() {
            task.abort();
        }
        self.me
            .registry
            .update(self.me.client_id, |info| info.subscriptions = [0; 3]);
    }
}

/// The messages queued for a connection, for its forwarder task.
pub struct Outbox {
    rx: mpsc::UnboundedReceiver<Delivery>,
    me: Arc<Subscriber>,
    /// The batch taken from the queue, and the frames written from it: kept
    /// from one batch to the next while messages keep coming, so that a
    /// busy subscriber does not allocate them (and grow them, reallocating)
    /// for each batch (#851). See [`Outbox::trim`].
    deliveries: Vec<Delivery>,
    frames: Vec<u8>,
}

/// What a subscriber keeps of its buffers once its queue is empty: a
/// burst's batch of thousands of messages is not held on to by every
/// subscriber that had one.
const KEEP_DELIVERIES: usize = 32;
const KEEP_FRAME_BYTES: usize = 4 << 10;
/// A subscriber idle this long gives back what it kept: a server with many
/// quiet subscribers holds nothing for them, as before #851. Only armed when
/// it keeps more than [`KEEP_IDLE_BYTES`] (less is given back at once), so
/// that a subscriber that keeps next to nothing never sets a timer,
/// and a busy one, which finds its queue never empty, never waits on one.
const IDLE_RELEASE: std::time::Duration = std::time::Duration::from_secs(1);
const KEEP_IDLE_BYTES: usize = 256;

/// Some messages, in order, taken from the queue.
pub struct Batch<'a> {
    deliveries: &'a mut Vec<Delivery>,
    frames: &'a mut Vec<u8>,
    me: &'a Subscriber,
}

impl Outbox {
    /// Waits for messages and returns the next of them. The caller locks
    /// the socket for writing, and only then calls [`Batch::encode`].
    pub async fn next(&mut self) -> Option<Batch<'_>> {
        let first = match self.rx.try_recv() {
            Ok(delivery) => delivery,
            Err(_) => {
                self.trim();
                if self.kept() > KEEP_IDLE_BYTES {
                    match tokio::time::timeout(IDLE_RELEASE, self.rx.recv()).await {
                        Ok(delivery) => delivery?,
                        Err(_) => {
                            self.release();
                            self.rx.recv().await?
                        }
                    }
                } else {
                    self.rx.recv().await?
                }
            }
        };
        // Let this thread's other ready connections run first: what they
        // publish meanwhile goes out in the same write. Redis, too, writes to
        // a subscriber once its event loop has served every ready client;
        // writing at the first message took twice its writes per message
        // (#851).
        tokio::task::yield_now().await;
        let mut weight = first.weight;
        self.deliveries.clear();
        self.deliveries.push(first);
        while weight < BATCH_BYTES {
            match self.rx.try_recv() {
                Ok(delivery) => {
                    weight += delivery.weight;
                    self.deliveries.push(delivery);
                }
                Err(_) => break,
            }
        }
        self.me.no_longer_pending(weight);
        // The reply to a SUBSCRIBE goes first: see `Subscriber::hold`. What
        // was taken above was published before whatever a later SUBSCRIBE
        // brings, so one wait covers the batch.
        while self.me.hold.load(Ordering::Acquire) {
            self.me.released.notified().await;
        }
        Some(Batch {
            deliveries: &mut self.deliveries,
            frames: &mut self.frames,
            me: &self.me,
        })
    }

    /// Before waiting for more: let go of buffers a burst made large.
    fn trim(&mut self) {
        self.deliveries.clear();
        if self.deliveries.capacity() > KEEP_DELIVERIES {
            self.deliveries = Vec::new();
        }
        if self.frames.capacity() > KEEP_FRAME_BYTES {
            self.frames = Vec::new();
        }
        if self.kept() <= KEEP_IDLE_BYTES {
            // Too little to be worth a timer: none is kept.
            self.release();
        } else {
            self.me.note_kept(self.kept());
        }
    }

    /// Idle: let go of everything kept.
    fn release(&mut self) {
        self.deliveries = Vec::new();
        self.frames = Vec::new();
        self.me.note_kept(0);
    }

    /// The bytes of the buffers kept between batches.
    fn kept(&self) -> usize {
        kept_bytes(&self.deliveries, &self.frames)
    }
}

fn kept_bytes(deliveries: &Vec<Delivery>, frames: &Vec<u8>) -> usize {
    deliveries.capacity() * std::mem::size_of::<Delivery>() + frames.capacity()
}

impl Batch<'_> {
    /// The frames to write, for a connection speaking `resp` — without the
    /// messages of subscriptions that have ended since they were queued.
    /// Empty if that is all of them. Give the buffer back with
    /// [`Batch::written`] once it has been written.
    ///
    /// Called with the socket locked for writing: the connection's loop ends
    /// a subscription before it writes the reply saying so, so a message is
    /// either written before that reply or not at all.
    pub fn encode(&mut self, resp: u8) -> Vec<u8> {
        let mut out = std::mem::take(&mut *self.frames);
        out.clear();
        let live = self.me.live.lock();
        let len: usize = self.deliveries.iter().map(Delivery::len).sum();
        out.reserve(len);
        for delivery in self.deliveries.iter() {
            if live[delivery.kind].contains(&delivery.subscription) {
                write_delivery(&mut out, resp, delivery);
            }
        }
        out
    }

    /// The buffer [`Batch::encode`] gave, written: kept for the next batch.
    pub fn written(&mut self, frames: Vec<u8>) {
        *self.frames = frames;
        self.me.note_kept(kept_bytes(self.deliveries, self.frames));
    }
}

impl Drop for Outbox {
    /// Its buffers go with it: nothing is left counted for the client.
    fn drop(&mut self) {
        self.me.note_kept(0);
    }
}

impl Drop for Batch<'_> {
    /// The messages are let go of here, as the batch was.
    fn drop(&mut self) {
        self.deliveries.clear();
    }
}

/// In a cluster, `SSUBSCRIBE` is routed as a command for its channels' slot
/// is: `MOVED` to the node that has it, `CROSSSLOT` for channels of more than
/// one slot. A replica of the slot's master takes it, as in Redis. It
/// succeeded on any node, which only had the slot's messages if it was the
/// slot's (#161).
pub fn shard_subscribe_refusal(
    name: &str,
    cmd: &[&[u8]],
    cluster: &crate::cluster::ClusterState,
    ipv6_client: bool,
) -> Option<Vec<u8>> {
    if name != "SSUBSCRIBE" || !cluster.enabled {
        return None;
    }
    // Channels are not keys to the key specs: their slots are taken here,
    // and the first is routed as a read of it would be.
    let channels = cmd.get(1..)?;
    let first = *channels.first()?;
    let slot = crate::cluster::key_hash_slot(first);
    if channels
        .iter()
        .any(|channel| crate::cluster::key_hash_slot(channel) != slot)
    {
        return Some(crate::cluster::routing::crossslot_error());
    }
    crate::cluster::routing::route_named(
        "GET",
        &[b"GET", first],
        cluster,
        false,
        || true,
        |_| false,
    )
    .refusal(ipv6_client)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscriber(hub: &PubSubHub, id: u64) -> (Subscriptions, Outbox) {
        connect(hub, crate::client_registry::new_client_registry(), id)
    }

    async fn frames(outbox: &mut Outbox, resp: u8) -> String {
        let mut batch = outbox.next().await.unwrap();
        String::from_utf8(batch.encode(resp)).unwrap()
    }

    #[tokio::test]
    async fn a_message_reaches_channel_and_pattern_subscribers_in_order() {
        let hub = PubSubHub::new();
        assert_eq!(hub.publish("news", Arc::from(&b"nobody"[..])), 0);

        let (mut subs, mut outbox) = subscriber(&hub, 1);
        let ack = subs.handle(&[b"SUBSCRIBE", b"news", b"sport"], 2);
        assert_eq!(
            ack,
            b"*3\r\n$9\r\nsubscribe\r\n$4\r\nnews\r\n:1\r\n*3\r\n$9\r\nsubscribe\r\n$5\r\nsport\r\n:2\r\n"
        );
        subs.handle(&[b"PSUBSCRIBE", b"n*"], 2);
        subs.flushed();

        // Channel and pattern both: two deliveries, as Redis counts them.
        assert_eq!(hub.publish("news", Arc::from(&b"1"[..])), 2);
        assert_eq!(hub.publish("sport", Arc::from(&b"2"[..])), 1);
        assert_eq!(hub.publish("nothing", Arc::from(&b"3"[..])), 1);
        assert_eq!(hub.publish("other", Arc::from(&b"4"[..])), 0);
        assert_eq!(
            frames(&mut outbox, 2).await,
            "*3\r\n$7\r\nmessage\r\n$4\r\nnews\r\n$1\r\n1\r\n\
             *4\r\n$8\r\npmessage\r\n$2\r\nn*\r\n$4\r\nnews\r\n$1\r\n1\r\n\
             *3\r\n$7\r\nmessage\r\n$5\r\nsport\r\n$1\r\n2\r\n\
             *4\r\n$8\r\npmessage\r\n$2\r\nn*\r\n$7\r\nnothing\r\n$1\r\n3\r\n"
        );

        assert_eq!(
            hub.channels(None),
            [Name::from(&b"news"[..]), Name::from(&b"sport"[..])]
        );
        assert_eq!(hub.numpat(), 1);
        drop(subs);
        assert!(hub.channels(None).is_empty());
        assert_eq!(hub.numpat(), 0);
        assert_eq!(hub.publish("news", Arc::from(&b"5"[..])), 0);
    }

    #[tokio::test]
    async fn push_frames_under_resp3_and_shard_channels_apart() {
        let hub = PubSubHub::new();
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        assert_eq!(
            subs.handle(&[b"SSUBSCRIBE", b"s"], 3),
            b">3\r\n$10\r\nssubscribe\r\n$1\r\ns\r\n:1\r\n"
        );
        subs.flushed();
        assert_eq!(hub.publish("s", Arc::from(&b"x"[..])), 0);
        assert_eq!(hub.spublish("s", Arc::from(&b"y"[..])), 1);
        assert_eq!(
            frames(&mut outbox, 3).await,
            ">3\r\n$8\r\nsmessage\r\n$1\r\ns\r\n$1\r\ny\r\n"
        );
        assert_eq!(hub.shardnumsub(&[b"s"]), [(Name::from(&b"s"[..]), 1)]);
        assert!(hub.channels(None).is_empty());
    }

    #[tokio::test]
    async fn nothing_for_a_channel_follows_its_unsubscribe() {
        let hub = PubSubHub::new();
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"a", b"b"], 2);
        subs.flushed();
        hub.publish("a", Arc::from(&b"1"[..]));
        hub.publish("b", Arc::from(&b"2"[..]));
        // Queued, not yet written, when `a` is unsubscribed from.
        assert_eq!(
            subs.handle(&[b"UNSUBSCRIBE", b"a"], 2),
            b"*3\r\n$11\r\nunsubscribe\r\n$1\r\na\r\n:1\r\n"
        );
        assert_eq!(
            frames(&mut outbox, 2).await,
            "*3\r\n$7\r\nmessage\r\n$1\r\nb\r\n$1\r\n2\r\n"
        );
    }

    /// One frame is built for a pattern's subscribers and shared: a RESP3
    /// subscriber's push does not turn a RESP2 subscriber's array into one,
    /// whichever is written first (#851).
    #[tokio::test]
    async fn a_shared_frame_is_framed_for_each_subscribers_protocol() {
        let hub = PubSubHub::new();
        let (mut three, mut three_out) = subscriber(&hub, 1);
        let (mut two, mut two_out) = subscriber(&hub, 2);
        three.handle(&[b"PSUBSCRIBE", b"room*"], 3);
        two.handle(&[b"PSUBSCRIBE", b"room*", b"*1"], 2);
        three.flushed();
        two.flushed();
        assert_eq!(hub.publish("room1", &b"hi"[..]), 3);
        assert_eq!(
            frames(&mut three_out, 3).await,
            ">4\r\n$8\r\npmessage\r\n$5\r\nroom*\r\n$5\r\nroom1\r\n$2\r\nhi\r\n"
        );
        let mut two_frames = frames(&mut two_out, 2).await;
        // The two patterns come in the table's order, as in Redis.
        let first = "*4\r\n$8\r\npmessage\r\n$5\r\nroom*\r\n$5\r\nroom1\r\n$2\r\nhi\r\n";
        let second = "*4\r\n$8\r\npmessage\r\n$2\r\n*1\r\n$5\r\nroom1\r\n$2\r\nhi\r\n";
        if two_frames.starts_with(second) {
            two_frames = two_frames.replacen(second, "", 1) + second;
        }
        assert_eq!(two_frames, format!("{first}{second}"));
    }

    /// A busy subscriber's batch and frame buffers are kept from one batch
    /// to the next, and let go of, past a small size, once it is idle.
    #[tokio::test]
    async fn batch_buffers_are_reused_and_trimmed_when_idle() {
        let hub = PubSubHub::new();
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"c"], 2);
        subs.flushed();
        let payload = vec![b'x'; 1000];
        for _ in 0..200 {
            hub.publish("c", &payload[..]);
        }
        let frame_len = "*3\r\n$7\r\nmessage\r\n$1\r\nc\r\n$1000\r\n".len() + 1000 + 2;
        {
            let mut batch = outbox.next().await.unwrap();
            let out = batch.encode(2);
            assert_eq!(out.len(), 200 * frame_len);
            batch.written(out);
        }
        assert!(outbox.frames.capacity() >= 200 * frame_len);
        assert!(outbox.deliveries.is_empty() && outbox.deliveries.capacity() >= 200);
        // More is queued: the next batch takes the same buffers.
        hub.publish("c", &b"1"[..]);
        let kept = outbox.frames.as_ptr();
        {
            let mut batch = outbox.next().await.unwrap();
            let out = batch.encode(2);
            assert_eq!(out.as_ptr(), kept);
            assert_eq!(out, b"*3\r\n$7\r\nmessage\r\n$1\r\nc\r\n$1\r\n1\r\n");
            batch.written(out);
        }
        // Idle: waiting for the next message, it lets the large ones go.
        let idle = tokio::time::timeout(std::time::Duration::from_millis(20), outbox.next())
            .await
            .is_err();
        assert!(idle);
        assert!(outbox.frames.capacity() <= KEEP_FRAME_BYTES);
        assert!(outbox.deliveries.capacity() <= KEEP_DELIVERIES);
    }

    /// A subscriber that stays idle gives back what it kept from its last
    /// batch; one that keeps next to nothing waits without a timer (#851).
    #[tokio::test(start_paused = true)]
    async fn an_idle_subscriber_gives_its_buffers_back() {
        let hub = PubSubHub::new();
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"c"], 2);
        subs.flushed();
        hub.publish("c", vec![b'x'; 2 << 10]);
        {
            let mut batch = outbox.next().await.unwrap();
            let out = batch.encode(2);
            batch.written(out);
        }
        assert!(outbox.kept() > 2 << 10);
        // Not yet idle for long: kept, within the small limits.
        let waited = tokio::time::timeout(IDLE_RELEASE / 2, outbox.next())
            .await
            .is_err();
        assert!(waited);
        let kept = outbox.kept();
        let most = KEEP_FRAME_BYTES + KEEP_DELIVERIES * std::mem::size_of::<Delivery>();
        assert!(kept > KEEP_IDLE_BYTES && kept <= most);
        // Idle past IDLE_RELEASE: nothing kept.
        let waited = tokio::time::timeout(IDLE_RELEASE * 3, outbox.next())
            .await
            .is_err();
        assert!(waited);
        assert_eq!(outbox.kept(), 0);
        // And it still delivers.
        hub.publish("c", &b"after"[..]);
        assert_eq!(
            frames(&mut outbox, 2).await,
            "*3\r\n$7\r\nmessage\r\n$1\r\nc\r\n$5\r\nafter\r\n"
        );
    }

    /// A large payload is shared by the frames of every pattern it goes
    /// through, and framed for the protocol of the moment: a subscriber
    /// that switches RESP2 -> RESP3 -> RESP2 between batches gets arrays,
    /// pushes, arrays, of small and large messages alike (#851).
    #[tokio::test]
    async fn shared_frames_follow_a_protocol_switch() {
        let hub = PubSubHub::new();
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        let (mut other, mut other_out) = subscriber(&hub, 2);
        subs.handle(&[b"PSUBSCRIBE", b"a*", b"*b"], 2);
        other.handle(&[b"PSUBSCRIBE", b"a*"], 2);
        subs.flushed();
        other.flushed();
        let big = vec![b'y'; SHARED_PAYLOAD_FROM + 1];
        let big_bulk = format!("${}\r\n{}\r\n", big.len(), "y".repeat(big.len()));
        for (n, resp) in [2u8, 3, 2].into_iter().enumerate() {
            assert_eq!(hub.publish("ab", &b"s"[..]), 3);
            assert_eq!(hub.publish("ab", &big[..]), 3);
            let head = if resp >= 3 { '>' } else { '*' };
            let got = frames(&mut outbox, resp).await;
            for pattern in ["a*", "*b"] {
                for bulk in ["$1\r\ns\r\n".to_string(), big_bulk.clone()] {
                    let one = format!(
                        "{head}4\r\n$8\r\npmessage\r\n$2\r\n{pattern}\r\n$2\r\nab\r\n{bulk}"
                    );
                    assert!(got.contains(&one), "round {n}, {pattern}: {got:.80}");
                }
            }
            assert_eq!(got.matches("pmessage").count(), 4);
            // The other subscriber, RESP2 throughout, is not changed by it.
            let theirs = frames(&mut other_out, 2).await;
            assert_eq!(
                theirs,
                format!(
                    "*4\r\n$8\r\npmessage\r\n$2\r\na*\r\n$2\r\nab\r\n$1\r\ns\r\n\
                     *4\r\n$8\r\npmessage\r\n$2\r\na*\r\n$2\r\nab\r\n{big_bulk}"
                )
            );
        }
    }

    /// Queued through a pattern, not yet written, when the pattern is
    /// unsubscribed from: not written; the channel's message still is.
    #[tokio::test]
    async fn nothing_for_a_pattern_follows_its_punsubscribe() {
        let hub = PubSubHub::new();
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"news"], 2);
        subs.handle(&[b"PSUBSCRIBE", b"n*"], 2);
        subs.flushed();
        assert_eq!(hub.publish("news", &b"1"[..]), 2);
        subs.handle(&[b"PUNSUBSCRIBE", b"n*"], 2);
        assert_eq!(
            frames(&mut outbox, 2).await,
            "*3\r\n$7\r\nmessage\r\n$4\r\nnews\r\n$1\r\n1\r\n"
        );
    }

    #[tokio::test]
    async fn messages_wait_for_the_reply_to_subscribe() {
        let hub = PubSubHub::new();
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"a"], 2);
        hub.publish("a", Arc::from(&b"1"[..]));
        let waiting =
            tokio::time::timeout(std::time::Duration::from_millis(50), outbox.next()).await;
        assert!(waiting.is_err(), "a message was let out before the reply");
    }

    #[test]
    fn unsubscribing_counts_down_and_from_nothing_is_a_null() {
        let hub = PubSubHub::new();
        let (mut subs, _outbox) = subscriber(&hub, 1);
        assert_eq!(
            subs.handle(&[b"UNSUBSCRIBE"], 2),
            b"*3\r\n$11\r\nunsubscribe\r\n$-1\r\n:0\r\n"
        );
        assert_eq!(
            subs.handle(&[b"PUNSUBSCRIBE"], 3),
            b">3\r\n$12\r\npunsubscribe\r\n_\r\n:0\r\n"
        );
        subs.handle(&[b"SUBSCRIBE", b"a", b"b", b"a"], 2);
        subs.handle(&[b"PSUBSCRIBE", b"p"], 2);
        assert_eq!(subs.total(), 3);
        assert_eq!(
            subs.handle(&[b"UNSUBSCRIBE"], 2),
            b"*3\r\n$11\r\nunsubscribe\r\n$1\r\na\r\n:2\r\n*3\r\n$11\r\nunsubscribe\r\n$1\r\nb\r\n:1\r\n"
        );
        assert!(
            String::from_utf8(subs.handle(&[b"SUBSCRIBE"], 2))
                .unwrap()
                .starts_with("-ERR wrong number of arguments")
        );
    }

    /// As in Redis, shard (un)subscribes count shard channels only, and
    /// the others count channels and patterns only (#564).
    #[test]
    fn shard_subscriptions_are_counted_apart_from_channels_and_patterns() {
        let hub = PubSubHub::new();
        let (mut subs, _outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"a"], 2);
        assert_eq!(
            subs.handle(&[b"SSUBSCRIBE", b"s"], 2),
            b"*3\r\n$10\r\nssubscribe\r\n$1\r\ns\r\n:1\r\n"
        );
        assert_eq!(
            subs.handle(&[b"PSUBSCRIBE", b"p"], 2),
            b"*3\r\n$10\r\npsubscribe\r\n$1\r\np\r\n:2\r\n"
        );
        assert_eq!(
            subs.handle(&[b"SSUBSCRIBE", b"t"], 2),
            b"*3\r\n$10\r\nssubscribe\r\n$1\r\nt\r\n:2\r\n"
        );
        assert_eq!(
            subs.handle(&[b"SUNSUBSCRIBE"], 2),
            b"*3\r\n$12\r\nsunsubscribe\r\n$1\r\ns\r\n:1\r\n*3\r\n$12\r\nsunsubscribe\r\n$1\r\nt\r\n:0\r\n"
        );
        assert_eq!(
            subs.handle(&[b"UNSUBSCRIBE", b"a"], 2),
            b"*3\r\n$11\r\nunsubscribe\r\n$1\r\na\r\n:1\r\n"
        );
        assert_eq!(subs.total(), 1);
    }

    #[test]
    fn a_subscriber_too_far_behind_is_cut_off_not_skipped() {
        let hub = PubSubHub::new();
        let (mut subs, _outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"a"], 2);
        let big: Arc<[u8]> = Arc::from(vec![0u8; 1 << 20]);
        // Nobody is reading its queue: every message up to the limit is
        // queued, the one that takes it over is counted (as Redis counts
        // it) and not queued, and after that it takes none.
        let hard = DEFAULT_PUBSUB.hard as usize;
        let taken: usize = (0..40).map(|_| hub.publish("a", Arc::clone(&big))).sum();
        assert_eq!(taken, hard / ((1 << 20) + 65) + 1);
        assert_eq!(hub.publish("a", Arc::from(&b"small"[..])), 0);
    }

    const DEFAULT_PUBSUB: crate::output_limits::Limit =
        crate::output_limits::DEFAULTS[Class::PubSub as usize];

    /// Over the soft limit for longer than its seconds, a subscriber is
    /// disconnected by the timer, with nothing more published to it (#161).
    #[test]
    fn a_subscriber_over_the_soft_limit_too_long_is_cut_off_by_the_timer() {
        let hub = PubSubHub::new();
        let (mut subs, _outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"a"], 2);
        let me = Arc::clone(&subs.me);
        let (soft, seconds) = (DEFAULT_PUBSUB.soft as usize, DEFAULT_PUBSUB.soft_seconds);
        me.pending.store(soft, Ordering::Relaxed);
        me.over_soft_since.store(100, Ordering::Relaxed);
        // Not yet: as in Redis, it takes more than the seconds.
        assert!(cut_off_late(&hub.inner, 100 + seconds).is_empty());
        let late = cut_off_late(&hub.inner, 100 + seconds + 1);
        assert!(late.len() == 1 && Arc::ptr_eq(&late[0], &me));
        assert!(me.closed.load(Ordering::Relaxed));
        // Once: it is closed now.
        assert!(cut_off_late(&hub.inner, 100 + seconds + 1).is_empty());
    }

    /// `pubsub 0 0 0` takes the limit away: a message larger than the
    /// default hard limit is queued (#774).
    #[test]
    fn no_limit_queues_any_message() {
        let hub = PubSubHub::new();
        hub.limits()
            .set(Class::PubSub, crate::output_limits::Limit::default());
        let (mut subs, _outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"a"], 2);
        let huge: Arc<[u8]> = Arc::from(vec![0u8; 40 << 20]);
        assert_eq!(hub.publish("a", Arc::clone(&huge)), 1);
        assert_eq!(hub.publish("a", huge), 1);
        assert!(!subs.me.closed.load(Ordering::Relaxed));
        assert!(cut_off_late(&hub.inner, u64::MAX).is_empty());
    }

    #[test]
    fn a_resp2_subscriber_is_allowed_little() {
        assert_eq!(
            resp2_subscriber_reply("PING", &[b"PING"]).unwrap(),
            b"*2\r\n$4\r\npong\r\n$0\r\n\r\n"
        );
        assert_eq!(
            resp2_subscriber_reply("PING", &[b"PING", b"hi"]).unwrap(),
            b"*2\r\n$4\r\npong\r\n$2\r\nhi\r\n"
        );
        assert!(resp2_subscriber_reply("RESET", &[b"RESET"]).is_none());
        assert!(resp2_subscriber_reply("PUNSUBSCRIBE", &[b"PUNSUBSCRIBE"]).is_none());
        let refused = resp2_subscriber_reply("GET", &[b"GET", b"k"]).unwrap();
        assert!(
            String::from_utf8(refused)
                .unwrap()
                .starts_with("-ERR Can't execute 'get': only (P|S)SUBSCRIBE")
        );
    }

    #[tokio::test]
    async fn drop_mode_discards_at_hard_limit_without_disconnecting_and_resumes_after_drain() {
        let mut limits = Limits::default();
        limits.set(
            Class::PubSub,
            crate::output_limits::Limit {
                hard: 200,
                soft: 0,
                soft_seconds: 0,
            },
        );
        let hub = PubSubHub::with_limits_and_backpressure(&limits, BackpressurePolicy::Drop);
        let (mut subs, mut outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"ch"], 2);
        subs.flushed();

        let before_global = crate::stats::PUBSUB_DROPPED_MESSAGES.load(Ordering::Relaxed);
        // Weight of ("ch", 50 bytes) = 50 + 2 + 64 = 116.
        // First message (116 < 200) is queued; second (232 >= 200) is dropped.
        let payload = Arc::from(vec![b'x'; 50]);
        assert_eq!(hub.publish("ch", Arc::clone(&payload)), 1);
        assert_eq!(hub.publish("ch", Arc::clone(&payload)), 0);
        assert!(!subs.me.closed.load(Ordering::Relaxed));
        assert_eq!(subs.me.pending.load(Ordering::Relaxed), 116);
        assert!(crate::stats::PUBSUB_DROPPED_MESSAGES.load(Ordering::Relaxed) > before_global);

        // Drain the queued message; pending drops to 0 and publishing resumes.
        let delivered = frames(&mut outbox, 2).await;
        assert!(delivered.contains(&"x".repeat(50)));
        assert_eq!(subs.me.pending.load(Ordering::Relaxed), 0);
        assert_eq!(hub.publish("ch", payload), 1);
    }

    #[test]
    fn drop_mode_discards_after_soft_limit_seconds_without_disconnecting() {
        let mut limits = Limits::default();
        limits.set(
            Class::PubSub,
            crate::output_limits::Limit {
                hard: 0,
                soft: 100,
                soft_seconds: 0,
            },
        );
        let hub = PubSubHub::with_limits_and_backpressure(&limits, BackpressurePolicy::Drop);
        let (mut subs, _outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"ch"], 2);

        // Background timer does not disconnect in drop mode even past soft_seconds.
        subs.me.pending.store(100, Ordering::Relaxed);
        subs.me.over_soft_since.store(100, Ordering::Relaxed);
        assert!(cut_off_late(&hub.inner, 102).is_empty());
        assert!(!subs.me.closed.load(Ordering::Relaxed));

        // Reset soft clock and trigger it via publish, then advance past 0s.
        subs.me.over_soft_since.store(0, Ordering::Relaxed);
        let before_global = crate::stats::PUBSUB_DROPPED_MESSAGES.load(Ordering::Relaxed);
        assert_eq!(hub.publish("ch", Arc::from(&b"first"[..])), 1);
        let pending_before_drop = subs.me.pending.load(Ordering::Relaxed);
        let start = crate::output_limits::now_secs();
        while crate::output_limits::now_secs() == start {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }

        // Next publish is over the soft limit for > 0s: dropped, pending rolled back.
        assert_eq!(hub.publish("ch", Arc::from(&b"hello"[..])), 0);
        assert!(!subs.me.closed.load(Ordering::Relaxed));
        assert_eq!(subs.me.pending.load(Ordering::Relaxed), pending_before_drop);
        assert!(crate::stats::PUBSUB_DROPPED_MESSAGES.load(Ordering::Relaxed) > before_global);
    }

    /// The forwarder takes the last queued message while another is being dropped:
    /// it still counts the one dropped, so it is the drop that finds the queue
    /// empty, and the next message is queued.
    #[test]
    fn a_drop_that_empties_the_queue_begins_the_soft_limit_anew() {
        let mut limits = Limits::default();
        limits.set(
            Class::PubSub,
            crate::output_limits::Limit {
                hard: 0,
                soft: 200,
                soft_seconds: 1,
            },
        );
        let hub = PubSubHub::with_limits_and_backpressure(&limits, BackpressurePolicy::Drop);
        let (mut subs, _outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"c"], 2);
        subs.flushed();
        let me = &subs.me;
        // One queued, one being offered, and over the limit for long.
        me.pending.store(500, Ordering::Relaxed);
        me.over_soft_since.store(100, Ordering::Relaxed);
        me.no_longer_pending(250);
        assert_ne!(me.over_soft_since.load(Ordering::Relaxed), 0);
        me.no_longer_pending(250);
        assert_eq!(me.over_soft_since.load(Ordering::Relaxed), 0);
        assert_eq!(hub.publish("c", Arc::from(vec![b'x'; 300])), 1);
    }

    #[test]
    fn drop_mode_with_zero_limit_queues_any_message() {
        let mut limits = Limits::default();
        limits.set(Class::PubSub, crate::output_limits::Limit::default());
        let hub = PubSubHub::with_limits_and_backpressure(&limits, BackpressurePolicy::Drop);
        let (mut subs, _outbox) = subscriber(&hub, 1);
        subs.handle(&[b"SUBSCRIBE", b"a"], 2);
        let huge: Arc<[u8]> = Arc::from(vec![0u8; 40 << 20]);
        assert_eq!(hub.publish("a", huge), 1);
        assert!(!subs.me.closed.load(Ordering::Relaxed));
    }

    #[test]
    fn backpressure_policy_switches_at_runtime() {
        let hub = PubSubHub::new();
        assert_eq!(hub.backpressure(), BackpressurePolicy::Disconnect);
        hub.set_backpressure(BackpressurePolicy::Drop);
        assert_eq!(hub.backpressure(), BackpressurePolicy::Drop);
        hub.set_backpressure(BackpressurePolicy::Disconnect);
        assert_eq!(hub.backpressure(), BackpressurePolicy::Disconnect);
    }
}
