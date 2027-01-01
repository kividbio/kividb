use crate::commands;
use crate::pubsub::PubSubHub;
use crate::resp;
use crate::store;
use crate::vector;
use crate::watch::WatchNotifier;
use commands::ctx::{Ctx, RESP_VERSION, with_no_touch};
use parking_lot::RwLock;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;
use tokio_uring::buf::BoundedBuf;
use tokio_uring::net::TcpStream;

/// The runtime a worker runs its connections on: tokio-uring's, with a
/// ring that completes socket operations without interrupting the worker
/// (`IORING_SETUP_COOP_TASKRUN`, Linux 5.19) where the kernel offers it.
///
/// A socket read that found nothing waits in the kernel; when the request
/// arrives, the kernel finishes the read on the worker's own thread. By
/// default it interrupts that thread at once if it is running (an
/// inter-processor interrupt), and the CPU that took the request in, which
/// is often the client's, pays for sending it: with one request in flight
/// a connection, about one every two requests (#1015). Without the interrupt the
/// read finishes at the worker's next system call, which it makes on every
/// turn of its loop anyway, and a worker that sleeps is still woken for it.
/// An older kernel refuses the flag, and the ring is then made without it.
pub fn worker_runtime() -> tokio_uring::Builder {
    let mut runtime = tokio_uring::builder();
    if coop_taskrun() {
        runtime.uring_builder(tokio_uring::uring_builder().setup_coop_taskrun());
    }
    runtime
}

/// Whether the kernel makes a ring with `IORING_SETUP_COOP_TASKRUN`, which
/// the workers' rings are then made with (see [`worker_runtime`]). Asked once
/// a process.
pub fn coop_taskrun() -> bool {
    static COOP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *COOP.get_or_init(|| {
        tokio_uring::uring_builder()
            .setup_coop_taskrun()
            .build(2)
            .is_ok()
    })
}

/// Called when a replica sends PSYNC on the io_uring path.
///
/// The outbound (hub → replica) and inbound (REPLCONF ACK) directions run as two
/// concurrent, event-driven consumers sharing one `Rc<TcpStream>` (io_uring's read/write
/// take `&self`, so this is safe within tokio_uring's single-threaded runtime). Each side
/// issues exactly one `read`/`recv` at a time and only starts the next after the previous
/// one actually completes — never on a timer. An earlier version re-issued a fresh 1ms-
/// timeout `read()` on every tick to poll for ACKs; because tokio_uring cannot truly cancel
/// an in-flight op (the buffer must be held until the kernel's completion arrives — see
/// tokio-uring's DESIGN.md), that produced ~1000 abandoned, never-completing reads per
/// second per idle replica, each pinning its buffer forever: unbounded master memory growth
/// with a replica attached, independent of write traffic.
#[allow(clippy::too_many_arguments)]
pub async fn handle_replica_connection_uring(
    stream: Rc<TcpStream>,
    store: store::Store,
    index_store: vector::IndexStore,
    hub_tx: crate::replication::HubTx,
    repl_state: Arc<crate::replication::ReplState>,
    peer_addr: String,
    legacy_sync: bool,
    // The port the replica announced with `REPLCONF listening-port`, if any.
    listening_port: Option<u16>,
    // The IP it announced with `REPLCONF ip-address`, if any.
    ip_address: Option<String>,
    // The cluster node id it gave with `REPLCONF node-id`, if any.
    node_id: Option<String>,
    // The run id it gave with `REPLCONF run-id`, if any.
    run_id: Option<String>,
    // What the replica asked to continue from (`PSYNC <replid> <offset>`).
    psync: Option<crate::replication::PsyncRequest>,
    // It sent `REPLCONF capa vset-quant`.
    vset_quant_announced: bool,
    // It sent `REPLCONF capa slot-imports`.
    slot_imports_announced: bool,
    // It sent `REPLCONF capa kdb-blocks` (#879).
    kdb_blocks_announced: bool,
    // It sent `REPLCONF capa empty-lines`.
    empty_lines_announced: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    use tokio::sync::mpsc;

    // However this ends, the socket is shut down: dropped, the forwarder's and
    // the ACK reader's operations still hold it open (and a stuck write its
    // buffer) until they complete, which for a replica that reads nothing is
    // never. Shut down, they complete at once.
    let _shutdown = ShutdownOnDrop(Rc::clone(&stream));

    // ── 1. The stream queue. Unbounded: bounded queues fill before forwarding runs.
    let (replica_tx, replica_rx) = mpsc::unbounded_channel::<crate::replication::ReplPayload>();
    let replica_id = crate::replication::next_replica_id();
    repl_state.note_replica_node_id(replica_id, node_id);
    repl_state.note_replica_run_id(replica_id, run_id, listening_port);

    // Shared with the hub: it increments this on enqueue, the forwarder below
    // decrements it after each successful flush. Lets the hub evict us if we fall
    // far enough behind instead of queueing an unbounded backlog — see
    // `replication::mod::start_hub`.
    let pending_bytes = Arc::new(crate::replication::ReplicaQueue::default());
    // Frees what is queued however the connection ends, also before the
    // forwarder runs, and says so.
    let replica_rx = crate::replication::QueueRx::new(replica_rx, Arc::clone(&pending_bytes))
        .publishing_to(&repl_state);

    // ── 2. Inbound ACK reader, racing the making of a full sync, then the write of
    // its payload, then the forwarder
    // Exactly one `read()` in flight at a time, re-issued only after it actually
    // completes. Whichever side ends first (peer gone, write failure, hub tx dropped)
    // wins the select and tears the whole connection down; the loser's in-flight op
    // (at most one, only at teardown) is cancelled once — not thousands of times a
    // second the way the old timeout-poll loop cancelled its reads. Started
    // before a full sync is made, so that a replica that closes its side meanwhile
    // is let go of at once.
    let ack_reader = async {
        let mut ack_buf = Vec::with_capacity(128);
        let mut ack_parse_start = 0usize;
        let mut read_buf = vec![0u8; 4096];
        loop {
            let (res, buf) = stream.read(read_buf).await;
            read_buf = buf;
            match res {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    ack_buf.extend_from_slice(&read_buf[..n]);
                    let mut parse_offset = ack_parse_start;
                    while let Some((consumed, cmd)) =
                        crate::resp::parse::parse_resp_command(&ack_buf[parse_offset..])
                    {
                        if let Some(offset) = crate::replication::replica_client::ack_offset(&cmd) {
                            // Out of the writes' order: see `HubTx::send_ack`.
                            let _ = hub_tx.send_ack(replica_id, offset);
                        }
                        parse_offset += consumed;
                    }
                    ack_parse_start = parse_offset;
                    if ack_buf.len() - ack_parse_start
                        > crate::replication::replica_client::ACK_PENDING_MAX
                    {
                        log_warn!(
                            "Replication: replica {replica_id} sent what is not REPLCONF ACK; disconnecting it"
                        );
                        break;
                    }
                    if ack_parse_start > 0 && ack_parse_start > ack_buf.len() / 2 {
                        ack_buf.drain(0..ack_parse_start);
                        ack_parse_start = 0;
                    }
                }
            }
        }
    };
    let mut ack_reader = std::pin::pin!(ack_reader);

    // ── 3. A replica that only lost its connection is sent what it missed.
    // Failing that, take the cut: register with the hub and serialise the
    // dataset at one instant, so every write is in exactly one of {payload,
    // stream}. See `replication::begin_full_sync`.
    let (peer_ip, peer_port) = crate::replication::replica_client::replica_endpoint(
        &peer_addr,
        ip_address,
        listening_port,
    );
    let endpoint = format!("{peer_ip}:{peer_port}");
    let registration = crate::replication::ReplicaRegistration {
        replica_id,
        addr: peer_addr.clone(),
        peer_ip,
        peer_port,
        tx: replica_tx,
        pending_bytes: Arc::clone(&pending_bytes),
        slot_imports: !legacy_sync && repl_state.sends_slot_imports_to(slot_imports_announced),
        kdb_blocks: !legacy_sync && kdb_blocks_announced,
    };
    let full_sync = match crate::replication::request_continuation(
        &hub_tx,
        &repl_state,
        psync.as_ref(),
        registration,
    )
    .await
    {
        Ok(()) => None,
        Err(registration) => {
            let making = crate::cpus::spawn_blocking({
                let store = Arc::clone(&store);
                let repl_state = Arc::clone(&repl_state);
                let hub_tx = hub_tx.clone();
                move || {
                    crate::replication::begin_full_sync(
                        &store,
                        &index_store,
                        &repl_state,
                        &hub_tx,
                        registration,
                    )
                }
            });
            let mut making = std::pin::pin!(making);
            let mut alive = tokio::time::interval(crate::replication::SIGN_OF_LIFE);
            alive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // The first is over at once.
            alive.tick().await;
            let made = loop {
                tokio::select! {
                    made = &mut making => break made,
                    _ = &mut ack_reader => {
                        // Let go of once it has ended: it may be yet to register
                        // the replica.
                        pending_bytes.note_replica_left();
                        let _ = making.await;
                        let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
                        return Ok(());
                    }
                    // One that cannot be sent is the reader's to notice.
                    _ = alive.tick(), if empty_lines_announced && !legacy_sync => {
                        let _ = stream.write_all(b"\n".to_vec()).await;
                    }
                }
            };
            match made {
                Ok(Ok(v)) => Some(v),
                Ok(Err(e)) => {
                    let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
                    return Err(e.into());
                }
                Err(e) => {
                    let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
                    return Err(e.into());
                }
            }
        }
    };

    // A full sync's payload is ready: from here the replica is timed out on
    // its taking it (`ReplState::replica_timed_out`).
    let sync_progress = full_sync
        .as_ref()
        .and_then(|_| repl_state.replica(replica_id));
    if let Some(progress) = &sync_progress {
        progress.note_sync_progress();
    }

    // ── 4. `+CONTINUE`, or `+FULLRESYNC` (omitted for legacy `SYNC`) ──────
    let word = repl_state.psync_words(vset_quant_announced, slot_imports_announced);
    let greeting = match &full_sync {
        None => Some(format!("+CONTINUE {}{word}\r\n", repl_state.repl_id())),
        Some(sync) if !legacy_sync => Some(sync.announcement(&repl_state.repl_id(), &word)),
        Some(_) => None,
    };
    if let Some(greeting) = greeting {
        match write_unless_let_go(&stream, greeting.into_bytes(), &repl_state, replica_id).await {
            Some(Ok(())) => {}
            Some(Err(e)) => {
                let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
                return Err(e.into());
            }
            None => {
                let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
                return Ok(());
            }
        }
    }

    // ── 5. Spawn the outbound forwarder on its own Rc<TcpStream> handle. Gated on
    // `rdb_enqueued_rx` so propagated writes never interleave with the RDB bytes below.
    // Blocks on `recv()` (event-driven) — no polling, no re-issued ops.
    let (rdb_enqueued_tx, rdb_enqueued_rx) = tokio::sync::oneshot::channel::<()>();
    let stream_fwd = Rc::clone(&stream);
    let mut forward_task = tokio_uring::spawn(async move {
        if rdb_enqueued_rx.await.is_err() {
            return;
        }
        let mut replica_rx = replica_rx;
        // Fewer replica-socket writes / wakeups than one write per propagated command.
        const BATCH_MAX_BYTES: usize = 4 * 1024 * 1024;
        loop {
            let first = match replica_rx.recv().await {
                Some(p) => p,
                None => break,
            };
            // Tests: held here while the file `KIVIDB_TEST_STREAM_STALL`
            // names exists (see `replica_client::test_stream_stall`).
            if let Some(path) = crate::replication::replica_client::test_stream_stall() {
                while path.exists() {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
            if pending_bytes.abandoned() {
                // Let go of for falling too far behind: what is queued is
                // freed now, as `replica_rx` is dropped, not sent (see
                // `ReplicaQueue::abandon`).
                return;
            }
            // What is queued now, in one buffer of its size, part of the
            // replica's queue until it is written: see the tokio forwarder
            // (`replica_client`) and `QueueRx::batch`.
            let crate::replication::StreamBatch {
                buf: batch,
                held,
                closed,
            } = replica_rx.batch(first, BATCH_MAX_BYTES);
            let len = batch.len() as u64;
            if closed {
                if pending_bytes.abandoned() {
                    drop(batch);
                } else {
                    let (written, batch) = stream_fwd.write_all(batch).await;
                    drop(batch);
                    if written.is_ok() {
                        crate::stats::TOTAL_NET_REPL_OUTPUT_BYTES
                            .fetch_add(len, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                replica_rx.written(len as usize, held);
                return;
            }
            let (written, batch) = stream_fwd.write_all(batch).await;
            drop(batch);
            replica_rx.written(len as usize, held);
            if written.is_err() {
                break;
            }
            crate::stats::TOTAL_NET_REPL_OUTPUT_BYTES
                .fetch_add(len, std::sync::atomic::Ordering::Relaxed);
        }
    });

    // ── 6. Send the RDB dump, if there is one, then release the forwarder ─
    if let Some(sync) = full_sync {
        if let Some(replica) = &sync_progress {
            replica.set_state(crate::replication::ReplicaState::SendBulk);
        }
        let header = format!("${}\r\n", sync.payload.len()).into_bytes();
        // Given up on a replica that takes no part of it for `repl-timeout`,
        // or that the hub lets go of (its queue past its limit, #542), or
        // that closes its side: the payload and its queue are freed then.
        let ended = tokio::select! {
            sent = write_sync_payload(&stream, header, sync.payload, sync_progress.as_deref()) => {
                sent.err().map(SyncEnd::Failed)
            }
            silent = repl_state.replica_timed_out(replica_id) => Some(if silent {
                SyncEnd::Stalled
            } else {
                SyncEnd::LetGo
            }),
            _ = &mut ack_reader => Some(SyncEnd::Closed),
        };
        if let Some(progress) = &sync_progress {
            progress.note_sync_written();
        }
        if let Some(ended) = ended {
            match &ended {
                SyncEnd::Stalled => log_warn!(
                    "Replication: uring: disconnecting replica {endpoint}: it took no part of its full sync for {} s (repl-timeout)",
                    repl_state.repl_timeout().as_secs()
                ),
                SyncEnd::LetGo => log_warn!(
                    "Replication: uring: replica {endpoint} let go of during its full sync"
                ),
                SyncEnd::Closed => log_warn!(
                    "Replication: uring: replica {endpoint} closed its connection during its full sync"
                ),
                SyncEnd::Failed(_) => {}
            }
            let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
            drop(rdb_enqueued_tx);
            forward_task.abort();
            return match ended {
                SyncEnd::Failed(e) => Err(e.into()),
                _ => Ok(()),
            };
        }
        log_info!("Replication: uring: sent full RDB; streaming queued writes from hub");
    }

    let _ = rdb_enqueued_tx.send(());

    tokio::select! {
        _ = ack_reader => {}
        _ = &mut forward_task => {}
        // A replica that has gone silent, or that the hub has let go of:
        // see `ReplState::replica_timed_out`.
        silent = repl_state.replica_timed_out(replica_id) => {
            if silent {
                log_warn!(
                    "Replication: disconnecting timedout replica {endpoint}: no REPLCONF ACK for {} s (repl-timeout)",
                    repl_state.repl_timeout().as_secs()
                );
            }
        }
    }

    // The forwarder ends with the connection. Left running when the ACK
    // reader, `repl-timeout` or the hub letting go of the replica ended it,
    // it kept the socket open and the replica's queue allocated after the
    // hub had forgotten both.
    forward_task.abort();
    let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
    log_info!("Replication: uring: replica disconnected");
    Ok(())
}

/// Shuts a replica's socket down when dropped (see
/// `handle_replica_connection_uring`).
struct ShutdownOnDrop(Rc<TcpStream>);

impl Drop for ShutdownOnDrop {
    fn drop(&mut self) {
        let _ = self.0.shutdown(std::net::Shutdown::Both);
    }
}

/// Write `buf` to a replica, unless it goes silent or the hub lets go of it
/// first (`None`; see `ReplState::replica_timed_out`).
async fn write_unless_let_go(
    stream: &TcpStream,
    buf: Vec<u8>,
    repl_state: &crate::replication::ReplState,
    replica_id: u64,
) -> Option<std::io::Result<()>> {
    let len = buf.len() as u64;
    tokio::select! {
        (res, _) = stream.write_all(buf) => {
            if res.is_ok() {
                crate::stats::TOTAL_NET_REPL_OUTPUT_BYTES
                    .fetch_add(len, std::sync::atomic::Ordering::Relaxed);
            }
            Some(res)
        },
        _ = repl_state.replica_timed_out(replica_id) => None,
    }
}

/// Why a full sync's payload was not all written to its replica.
enum SyncEnd {
    /// The replica took no part of it for `repl-timeout`.
    Stalled,
    /// The hub let go of the replica (its queue past its limit).
    LetGo,
    /// The replica closed its side of the connection.
    Closed,
    /// A write failed.
    Failed(std::io::Error),
}

/// Write a full sync's `header` and `payload` to its replica, in writes of
/// at most `SYNC_WRITE_MAX` bytes, noting on `progress` each time the
/// replica takes part of it: `repl-timeout` counts from the last
/// (`ReplicaProgress::note_sync_progress`).
async fn write_sync_payload(
    stream: &TcpStream,
    header: Vec<u8>,
    payload: Vec<u8>,
    progress: Option<&crate::replication::ReplicaProgress>,
) -> std::io::Result<()> {
    for mut buf in [header, payload] {
        let len = buf.len();
        let mut at = 0;
        while at < len {
            let end = len.min(at + crate::replication::SYNC_WRITE_MAX);
            let (res, slice) = stream.write(buf.slice(at..end)).submit().await;
            buf = slice.into_inner();
            match res {
                Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    at += n;
                    crate::stats::TOTAL_NET_REPL_OUTPUT_BYTES
                        .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
                    if let Some(progress) = progress {
                        progress.note_sync_progress();
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

#[inline(always)]
fn now_us() -> u64 {
    // For measuring how long a command took, so: a clock that does not go
    // backwards. This was the wall clock, and the difference of two readings
    // of it — a panic in a debug build, and in a release build a command
    // logged as having taken five hundred thousand years, whenever the
    // system clock was set back between them.
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u64
}

#[inline(always)]
fn ascii_eq_ignore_case(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// What [`asleep_until`] needs of a connection.
struct Asleep<'a> {
    stream: &'a Rc<TcpStream>,
    write_guard: &'a Rc<tokio::sync::Mutex<()>>,
    out_buf: &'a mut Vec<u8>,
    subscriptions: Option<&'a crate::pubsub::Subscriptions>,
    watch: &'a PeerWatch,
    carried: &'a mut Vec<u8>,
    carried_from: usize,
    held_elsewhere: usize,
    activity: &'a crate::client_registry::Activity,
    limit: crate::server::HardLimit,
}

/// For a command sent back to wait off its thread: send the replies before
/// it, and then wait, asleep, for `until`, while what the client sends
/// behind it waits behind it. Whether the client is still there is watched
/// as a blocking command's wait watches it (`PeerWatch`): a kill shuts the
/// socket. `None` if it went: nothing is to run for it. See
/// `server::asleep_until`.
async fn asleep_until<F: std::future::Future>(
    until: F,
    a_moment: bool,
    at: Asleep<'_>,
) -> Option<F::Output> {
    let flushed = if at.out_buf.is_empty() {
        true
    } else {
        let payload = std::mem::take(at.out_buf);
        crate::stats::TOTAL_NET_OUTPUT_BYTES
            .fetch_add(payload.len() as u64, std::sync::atomic::Ordering::Relaxed);
        crate::stats::record_write();
        let _w = at.write_guard.lock().await;
        let write = std::pin::pin!(at.stream.write_all(payload));
        let (res, mut returned) = read_while_writing(
            write,
            at.watch,
            crate::server::ReadAhead {
                carried: at.carried,
                carried_from: at.carried_from,
                held_elsewhere: at.held_elsewhere,
            },
            at.activity,
            at.limit,
        )
        .await;
        drop(_w);
        returned.clear();
        *at.out_buf = returned;
        res.is_ok()
    };
    if !flushed {
        return None;
    }
    if let Some(subs) = at.subscriptions {
        subs.flushed();
    }
    tokio::pin!(until);
    let mut gone = at.watch.gone();
    let mut shut = false;
    loop {
        tokio::select! {
            done = &mut until => return Some(done),
            () = &mut gone, if !shut => {
                // It has shut its sending side only: it is owed its replies.
                if !a_moment || peer_has_hung_up(at.watch.fd) {
                    return None;
                }
                shut = true;
            }
            // Killed, or reset, since.
            () = tokio::time::sleep(std::time::Duration::from_millis(100)), if shut => {
                if peer_has_hung_up(at.watch.fd) {
                    return None;
                }
            }
        }
    }
}

/// Have the work a command left for a thread of its own done
/// (`deferred::Offload`, #762), and wait for it, while this thread serves
/// its other connections. The command's reply, or, for a command run again
/// there, that run's.
///
/// `env` is what a command run again runs with; `(db, aof_enabled, resp)`
/// the connection's database, whether the AOF is on, and its protocol.
async fn offloaded(
    offload: crate::deferred::Offload,
    env: Option<crate::deferred::ClientExecEnv>,
    (db, aof_enabled, resp): (usize, bool, u8),
    response: Vec<u8>,
) -> Vec<u8> {
    let could_not = || crate::resp::write::resp_error("ERR the command could not be run");
    match offload {
        crate::deferred::Offload::Rerun(cmd) => {
            let Some(env) = env else {
                return could_not();
            };
            crate::deferred::spawn(move || env.run_sent_here(cmd, db, aof_enabled, resp))
                .await
                .unwrap_or_else(|_| could_not())
        }
        crate::deferred::Offload::Search(cmd) => match env {
            Some(env) => crate::deferred::run_search(cmd, env, (db, aof_enabled, resp)).await,
            None => could_not(),
        },
        crate::deferred::Offload::Room(room) => {
            room.wait().await;
            response
        }
        crate::deferred::Offload::RerunAlone(cmd) => {
            use crate::cpus::BuilderExt as _;
            let Some(env) = env else {
                return could_not();
            };
            let (tx, rx) = tokio::sync::oneshot::channel();
            let started = std::thread::Builder::new()
                .name("kividb-wait".into())
                .spawn_released(move || {
                    let _ = tx.send(env.run_sent_here(cmd, db, aof_enabled, resp));
                });
            if started.is_err() {
                return could_not();
            }
            rx.await.unwrap_or_else(|_| could_not())
        }
        crate::deferred::Offload::Answer(answer) => answer.await.unwrap_or_else(|_| could_not()),
        crate::deferred::Offload::Free(freeing) => {
            let started = std::time::Instant::now();
            let _ = freeing.free_elsewhere().await;
            crate::deferred::count_freed(started.elapsed());
            response
        }
        // Taken before this is asked (`write_value`).
        crate::deferred::Offload::Value(_) => could_not(),
    }
}

/// What [`write_value`] needs of a connection.
struct ValueReply<'a> {
    stream: &'a Rc<TcpStream>,
    write_guard: &'a Rc<tokio::sync::Mutex<()>>,
    /// The replies before the value and the line that begins its own.
    out_buf: &'a mut Vec<u8>,
    limits: &'a crate::output_limits::OutputLimits,
    subscriptions: Option<&'a crate::pubsub::Subscriptions>,
    watch: &'a PeerWatch,
    carried: &'a mut Vec<u8>,
    carried_from: usize,
    held_elsewhere: usize,
    /// What was read ahead and has not run.
    owed: usize,
    activity: &'a crate::client_registry::Activity,
    client_id: u64,
}

/// Write a `GET`'s reply with its value from where it is (`big_reply`), and
/// the replies before it, reading what the client sends meanwhile, to be run
/// after it. Whether the connection goes on: not when the client has gone.
async fn write_value(value: crate::types::SharedBytes, at: ValueReply<'_>) -> bool {
    // The command has run: a pause that let it go does not wait for its client
    // to read the reply.
    crate::pause::went_on(at.client_id);
    let waiting = crate::big_reply::len(at.out_buf, &value);
    crate::stats::TOTAL_NET_OUTPUT_BYTES
        .fetch_add(waiting as u64, std::sync::atomic::Ordering::Relaxed);
    crate::stats::record_write();
    at.activity.note_flush(waiting, at.activity.commands_run());
    at.activity.set_reply_output(waiting);
    let before = std::mem::take(at.out_buf);
    let write = std::pin::pin!(async {
        let _w = at.write_guard.lock().await;
        crate::big_reply::send(at.stream, before, value).await
    });
    let limit = crate::server::HardLimit::new(
        at.limits,
        at.subscriptions.is_some(),
        waiting + at.owed,
        at.client_id,
    );
    let (written, mut before) = read_while_writing(
        write,
        at.watch,
        crate::server::ReadAhead {
            carried: at.carried,
            carried_from: at.carried_from,
            held_elsewhere: at.held_elsewhere,
        },
        at.activity,
        limit,
    )
    .await;
    at.activity.set_reply_output(0);
    before.clear();
    *at.out_buf = before;
    // Nor is one kept that grew to hold a large reply before this one.
    if at.out_buf.capacity() > BIG_BUFFER {
        *at.out_buf = Vec::with_capacity(8192);
    }
    if at.carried.is_empty() {
        // The room it was read ahead into, if nothing came.
        *at.carried = Vec::new();
    }
    if let Some(subs) = at.subscriptions {
        subs.flushed();
    }
    written.is_ok()
}

/// Wait, for an `EXEC` that found scripts running beside others
/// (`tag_locks::exec_alone`), until none does, asleep: see
/// `server::exec_waits_for_scripts`.
#[cfg(feature = "lua")]
async fn exec_waits_for_scripts<W>(waits: W, at: Asleep<'_>) -> Option<W>
where
    W: std::borrow::Borrow<crate::tag_locks::ExecWaits>,
{
    asleep_until(
        crate::tag_locks::scripts_beside_done_then(waits.borrow()),
        false,
        at,
    )
    .await?;
    Some(waits)
}

/// Wait, for a script sent back: see `server::script_waits_for`.
#[cfg(feature = "lua")]
async fn script_waits_for(
    wait: crate::lua_vm_blocking::ScriptWait,
    at: Asleep<'_>,
) -> Option<crate::lua_vm_blocking::ScriptWait> {
    use crate::lua_vm_blocking::ScriptWait;
    match wait {
        ScriptWait::Beside(waits, pins) => exec_waits_for_scripts(waits, at)
            .await
            .map(|waits| ScriptWait::Beside(waits, pins)),
        ScriptWait::Disk(reads) => asleep_until(reads.done(), true, at)
            .await
            .map(ScriptWait::Read),
        ScriptWait::Read(_) => Some(wait),
    }
}

/// Check if a command name (raw bytes, any case) requires connection-level
/// handling that can't go through the normal execute_command path.
/// Uses a first-byte filter so we never allocate a String on the fast path.
#[inline(always)]
/// Await a parked blocking command on the io_uring path.
///
/// Mirrors `server::park_blocking`; separate only because the write differs —
/// `tokio_uring`'s `write_all` takes ownership of the buffer and hands it back,
/// and the fd is shared with the push forwarder so the write must take
/// `write_guard`.
///
/// `Ok(())` means the delivery is stored and the caller should re-dispatch the
/// same command; `Err(reply)` means reply with this instead and move on.
#[allow(clippy::too_many_arguments)]
async fn park_blocking_uring(
    mut wait: crate::commands::blocking::BlockingWait,
    slot: &mut crate::commands::blocking::BlockingSlot,
    stream: &Rc<TcpStream>,
    write_guard: &Rc<tokio::sync::Mutex<()>>,
    out_buf: &mut Vec<u8>,
    subscriptions: Option<&crate::pubsub::Subscriptions>,
    client: (&crate::client_registry::ClientRegistry, u64),
    interrupted: &mut crate::commands::blocking::Interrupted,
    watch: &PeerWatch,
    repl_state: &crate::replication::ReplState,
    carried: &mut Vec<u8>,
    carried_from: usize,
    held_elsewhere: usize,
    activity: &crate::client_registry::Activity,
    limit: crate::server::HardLimit,
) -> Result<(), Vec<u8>> {
    // No wait: a write that got past a `CLIENT PAUSE` before it was set
    // (`blocking::hold_for_pause`). Read again, and held by the pause check.
    if wait.held_by_pause() {
        slot.held_by_pause();
        return Ok(());
    }
    // A command that found a script on its hash tags (`blocking::hold_for_tags`):
    // see `server::wait_for_tags`.
    #[cfg(feature = "lua")]
    if let Some(busy) = wait.take_tags() {
        slot.held_by_pause();
        let turns = asleep_until(
            crate::tag_locks::command_turns(&busy),
            false,
            Asleep {
                stream,
                write_guard,
                out_buf: &mut *out_buf,
                subscriptions,
                watch,
                carried: &mut *carried,
                carried_from,
                held_elsewhere,
                activity,
                limit,
            },
        )
        .await;
        if let Some(turns) = turns {
            slot.hold_tag_turns(turns);
            return Ok(());
        }
        interrupted.gone = true;
        if slot.resuming() {
            slot.make_gone();
            return Ok(());
        }
        slot.release_count();
        return Err(Vec::new());
    }
    // A command whose values are on disk (`blocking::hold_for_disk`): see
    // `server::park_blocking`.
    if let Some(reads) = wait.take_disk() {
        slot.held_by_pause();
        // A client that has gone must not take an element: for a blocking
        // command its end is its end, as while it stands in line.
        let a_moment = !slot.resuming() && !reads.takes;
        // One that waits for room was not shown to `MONITOR` yet.
        let shown = reads.room.is_none();
        let done = asleep_until(
            reads.done(),
            a_moment,
            Asleep {
                stream,
                write_guard,
                out_buf: &mut *out_buf,
                subscriptions,
                watch,
                carried: &mut *carried,
                carried_from,
                held_elsewhere,
                activity,
                limit,
            },
        )
        .await;
        match done {
            // As for a client that is woken in line: its end may be there too,
            // and not have been the arm picked.
            Some(Ok(_)) if !a_moment && peer_has_gone(watch.fd) => {}
            Some(Ok(pins)) => {
                slot.holds(pins);
                if shown {
                    slot.runs_again(activity.commands_run());
                }
                return Ok(());
            }
            Some(Err(e)) => {
                slot.fails(activity.commands_run(), e);
                return Ok(());
            }
            None => {}
        }
        interrupted.gone = true;
        if slot.resuming() {
            slot.make_gone();
            return Ok(());
        }
        slot.release_count();
        return Err(Vec::new());
    }
    if slot.in_resume() && !wait.may_repark() {
        // A resumed handler parked again — it forgot its resume check. Reply as
        // if the wait timed out rather than looping forever.
        slot.clear_resume();
        slot.release_count();
        return Err(crate::resp::write::resp_null_array());
    }

    // Flush replies to anything pipelined ahead of this command before going to
    // sleep, so a client that sent `SET a 1` and `BLPOP k 0` in one packet is
    // not left waiting on the `+OK`.
    if !out_buf.is_empty() {
        let payload = std::mem::take(out_buf);
        crate::stats::TOTAL_NET_OUTPUT_BYTES
            .fetch_add(payload.len() as u64, std::sync::atomic::Ordering::Relaxed);
        crate::stats::record_write();
        // The client is read while it waits, as the connection's own write
        // reads it (#865): while the write lock is held by the task that
        // writes pushes (a subscriber's messages, tracking's invalidations)
        // too, which waits for the client to read them.
        let write = std::pin::pin!(async {
            let _w = write_guard.lock().await;
            stream.write_all(payload).await
        });
        let (res, mut returned) = read_while_writing(
            write,
            watch,
            crate::server::ReadAhead {
                carried,
                carried_from,
                held_elsewhere,
            },
            activity,
            limit,
        )
        .await;
        returned.clear();
        *out_buf = returned;
        if res.is_err() {
            // Socket is gone, or shut down for a limit — don't park on a dead
            // connection.
            interrupted.gone = true;
            slot.release_count();
            return Err(Vec::new());
        }
    }
    // The replies to SUBSCRIBE are out: messages may follow them.
    if let Some(subs) = subscriptions {
        subs.flushed();
    }

    let refused_on_replica = wait.refused_on_replica();
    let only_a_moment = wait.only_a_moment();
    let park_epoch = wait.role_epoch();
    let block_state = wait.take_state();
    #[cfg(debug_assertions)]
    if let Some(delay) = crate::commands::blocking::test_park_delay() {
        tokio::time::sleep(delay).await;
    }
    let (client_registry, client_id) = client;
    // Counted as blocked until the dispatch that resumes it has been counted
    // in `commandstats` (see `server::park_blocking`, #896).
    let mut counted = slot.take_count();
    let (unblock_tx, mut unblock_rx) = tokio::sync::oneshot::channel();
    if !only_a_moment {
        client_registry.set_blocked(client_id, Some(unblock_tx), wait.has_timeout());
    }
    let fd = watch.fd;
    let mut unblockable = !only_a_moment;
    let delivery = if !only_a_moment
        && crate::commands::blocking::ended_by_role_change(
            park_epoch,
            refused_on_replica,
            repl_state,
        ) {
        // This node became a replica before the client was listed as
        // blocked, so the sweep that ends blocked clients passed it by.
        interrupted.role_changed = true;
        None
    } else {
        if !only_a_moment {
            counted.get_or_insert_with(crate::commands::blocking::BlockedCount::enter);
        }
        let waiting = wait.wait();
        tokio::pin!(waiting);
        // Whether the client is still there. A read cannot be raced against
        // the wait on this loop — a submitted read cannot be taken back — so
        // the socket is watched instead: a client that has gone (or been
        // killed, which shuts the socket down) must not be left in line for
        // an element nobody will receive. See `PeerWatch`.
        let mut gone = watch.gone();
        let mut shut = false;
        loop {
            tokio::select! {
                delivery = &mut waiting => {
                    // Woken: what it waited for may be there, for it to take
                    // on the dispatch that resumes it. A client that has
                    // gone in the meantime must not take it, and the watch
                    // below may not have had its turn yet, so the socket is
                    // looked at now.
                    if !only_a_moment && peer_has_gone(fd) {
                        interrupted.gone = true;
                        break None;
                    }
                    #[cfg(debug_assertions)]
                    if delivery.is_some()
                        && let Some(delay) = crate::commands::blocking::test_woken_delay()
                    {
                        tokio::time::sleep(delay).await;
                    }
                    break delivery;
                }
                () = &mut gone, if !shut => {
                    // It has shut its side only, and may be reading still: it
                    // is sent the reply, as if the command had run here.
                    if only_a_moment && !peer_has_hung_up(fd) {
                        shut = true;
                        if let Some(state) = &block_state {
                            state.client_shut();
                        }
                        continue;
                    }
                    interrupted.gone = true;
                    break None;
                }
                // Killed, or reset, since.
                () = tokio::time::sleep(std::time::Duration::from_millis(100)), if shut => {
                    if peer_has_hung_up(fd) {
                        interrupted.gone = true;
                        break None;
                    }
                }
                how = &mut unblock_rx, if unblockable => match how {
                    Ok(how) => {
                        interrupted.unblocked_with_error =
                            how == crate::commands::blocking::Unblock::Error;
                        interrupted.role_changed =
                            how == crate::commands::blocking::Unblock::RoleChange;
                        unblockable = false;
                        break None;
                    }
                    Err(_) => unblockable = false,
                },
            }
        }
    };
    client_registry.set_blocked(client_id, None, false);
    // A `CLIENT UNBLOCK` that took the client off the list just as its
    // wait ended otherwise, woken say, was answered 1: it is done as it
    // said. Otherwise the client went on as woken, and one woken for
    // nothing parked again and stayed blocked. It is sent under the
    // list's lock (`ClientRegistry::unblock`), so by now it is in the
    // channel.
    let unblocked = if unblockable {
        unblock_rx.try_recv().ok()
    } else {
        None
    };
    let delivery = match unblocked {
        Some(how) => {
            interrupted.unblocked_with_error = how == crate::commands::blocking::Unblock::Error;
            interrupted.role_changed = how == crate::commands::blocking::Unblock::RoleChange;
            None
        }
        None => delivery,
    };
    slot.hold_count(counted);
    // Woken, or unblocked otherwise, at the moment this node became a
    // replica: ended as the sweep ends it.
    if !interrupted.gone
        && !only_a_moment
        && crate::commands::blocking::ended_by_role_change(
            park_epoch,
            refused_on_replica,
            repl_state,
        )
    {
        interrupted.unblocked_with_error = false;
        interrupted.role_changed = true;
    }
    // However it ended, the command is dispatched again: with what it was
    // waiting for, or as if its time had run out — which is also how it
    // leaves the line it was standing in — or, its client gone or the role
    // changed, only to leave that line, taking nothing (see
    // `server::park_blocking`).
    // Unblocked with an error, it takes nothing either: its reply is
    // `-UNBLOCKED`, and an element popped for it would be lost (#758).
    if interrupted.gone || interrupted.role_changed || interrupted.unblocked_with_error {
        slot.set_gone(block_state);
    } else {
        slot.set_pending(delivery, block_state);
    }
    Ok(())
}

/// Whether the client at the other end of `fd` has gone: closed its
/// connection, or only its sending side, or reset it — or the socket has
/// been shut down here, which is how a kill ends a connection. Reads
/// nothing: what the client has sent stays where it is.
///
/// Asked of `poll`, for `POLLRDHUP`, and not by peeking at the data: a
/// client that sent more behind a command that waits, and then closed, has
/// those bytes ahead of its end, and a peek finds the bytes and never the
/// end (#384).
fn peer_has_gone(fd: std::os::fd::RawFd) -> bool {
    socket_shows(
        fd,
        libc::POLLRDHUP | libc::POLLHUP | libc::POLLERR | libc::POLLNVAL,
    )
}

/// [`peer_has_gone`], but not of a client that has closed its sending side
/// only: as far as the socket shows, which a client that has closed the whole
/// of its connection looks like until something is written to it.
fn peer_has_hung_up(fd: std::os::fd::RawFd) -> bool {
    socket_shows(fd, libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)
}

fn socket_shows(fd: std::os::fd::RawFd, events: i16) -> bool {
    let mut look = libc::pollfd {
        fd,
        events: libc::POLLRDHUP,
        revents: 0,
    };
    // SAFETY: one `pollfd` that outlives the call, on a descriptor the
    // caller holds open; a timeout of 0 returns at once.
    let ready = unsafe { libc::poll(&mut look, 1, 0) };
    ready > 0 && look.revents & events != 0
}

/// A connection's watch on its client's end of the socket, for when the
/// connection waits on something — a blocking command, `WAIT`, a pause —
/// and does not read: see [`PeerWatch::gone`].
///
/// The socket is registered with the runtime's reactor the first time the
/// connection waits, and stays registered until the connection ends, so a
/// wait costs no `epoll_ctl` of its own: registering and taking it out
/// again around every wait cost a BRPOPLPUSH/LPUSH job about 7% more server
/// CPU than doing it once. A connection that never waits is never
/// registered. One that has waited is told of what arrives on it from then
/// on, which the reactor takes in with the completions it is woken for.
struct PeerWatch {
    fd: std::os::fd::RawFd,
    registered: std::cell::OnceCell<Option<tokio::io::unix::AsyncFd<Watched>>>,
}

/// The descriptor as `AsyncFd` holds it. Dropping it does not close it: it
/// is the connection's.
struct Watched(std::os::fd::RawFd);

impl std::os::fd::AsRawFd for Watched {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        self.0
    }
}

impl PeerWatch {
    fn new(fd: std::os::fd::RawFd) -> Self {
        Self {
            fd,
            registered: std::cell::OnceCell::new(),
        }
    }

    /// Resolves once the client has gone (see [`peer_has_gone`]), and never
    /// while it is there, whatever it sends. Its end is seen when it
    /// arrives, as Redis sees it by going on reading a blocked client.
    ///
    /// Boxed, so that it is polled out of line: the connection's own future,
    /// which every command goes through, is compiled as it was without it.
    /// Kept in it, these waits cost a pipelined SET about half a percent
    /// more instructions with fat LTO, in code that command never runs.
    fn gone(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + '_>> {
        Box::pin(async move {
            // What is already there — the end included — is reported at
            // once, and so is anything that has arrived since an earlier
            // wait: the socket is asked then.
            if let Some(socket) = self.registered() {
                loop {
                    let Ok(mut ready) = socket.readable().await else {
                        break;
                    };
                    if peer_has_gone(self.fd) {
                        return;
                    }
                    ready.clear_ready();
                }
            }
            // No reactor to ask: looked at ten times a second.
            let mut look = tokio::time::interval(std::time::Duration::from_millis(100));
            look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                look.tick().await;
                if peer_has_gone(self.fd) {
                    return;
                }
            }
        })
    }

    /// The socket, registered for reading, which on Linux includes the
    /// peer's end of the stream (`EPOLLRDHUP`); `None` with no reactor to
    /// register it with. One registration, whichever of `gone` and
    /// `read_into` asks first: the two are never waited on at once.
    fn registered(&self) -> Option<&tokio::io::unix::AsyncFd<Watched>> {
        self.registered
            .get_or_init(|| {
                tokio::io::unix::AsyncFd::with_interest(
                    Watched(self.fd),
                    tokio::io::Interest::READABLE,
                )
                .ok()
            })
            .as_ref()
    }

    /// Reads what the client has sent into `carried`, once there is some:
    /// how much, and 0 at the client's end. For a connection whose replies
    /// wait to be written ([`read_while_writing`]). With `recv` and not a
    /// uring read, which could not be taken back once the write was done:
    /// no uring read may be in flight while this reads, or the two would
    /// take the client's bytes out of order.
    async fn read_into(&self, carried: &mut Vec<u8>) -> std::io::Result<usize> {
        loop {
            match self.registered() {
                Some(socket) => {
                    let mut ready = socket.readable().await?;
                    if let Ok(read) = ready.try_io(|_| recv_into(self.fd, carried)) {
                        return read;
                    }
                }
                // No reactor to ask: tried a hundred times a second.
                None => {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    match recv_into(self.fd, carried) {
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        read => return read,
                    }
                }
            }
        }
    }
}

/// One `recv` of what the client has sent, without waiting, into the room
/// at the end of `carried`.
fn recv_into(fd: std::os::fd::RawFd, carried: &mut Vec<u8>) -> std::io::Result<usize> {
    if carried.capacity() - carried.len() < READ_MIN {
        carried.reserve(READ_BUFFER);
    }
    let room = carried.spare_capacity_mut();
    // SAFETY: `room` is `carried`'s, writable for its length; `recv` writes
    // no more than that, on a descriptor the caller holds open.
    let n = unsafe { libc::recv(fd, room.as_mut_ptr().cast(), room.len(), libc::MSG_DONTWAIT) };
    if n < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `recv` wrote the `n` bytes after `carried`'s length.
    unsafe { carried.set_len(carried.len() + n as usize) };
    Ok(n as usize)
}

/// What a [`send_now`] holds until the kernel is done with it: the buffer,
/// and the stream, so that its descriptor stays open (and its number is not
/// reused) for as long as the send may still be submitted.
struct SendNow {
    _stream: Rc<tokio_uring::net::TcpStream>,
    buf: Vec<u8>,
}

struct SendNowOutput;

impl tokio_uring::OneshotOutputTransform for SendNowOutput {
    type Output = (std::io::Result<usize>, Vec<u8>);
    type StoredData = SendNow;

    fn transform_oneshot_output(self, data: SendNow, cqe: io_uring::cqueue::Entry) -> Self::Output {
        let res = if cqe.result() >= 0 {
            Ok(cqe.result() as usize)
        } else {
            Err(std::io::Error::from_raw_os_error(-cqe.result()))
        };
        (res, data.buf)
    }
}

/// One uring `send` of `buf` that does not wait for room in the socket
/// (`MSG_DONTWAIT`): how much of it went, or `WouldBlock` if none could.
/// Never parked in the kernel: done when the ring is next entered.
///
/// A batch of replies goes this way first, and nearly always all of it
/// fits. Only a socket that is full makes the connection read on while it
/// writes the rest (#865): a read submitted with every write, as the loop
/// did before, reached the kernel before the client could have answered
/// the replies it goes with, so the kernel parked it on every turn and woke
/// the thread for it later, where a read submitted a turn later finds the
/// next request there already. That was 10 % of the throughput of plain,
/// unpipelined commands on many connections.
async fn send_now(
    stream: &Rc<tokio_uring::net::TcpStream>,
    buf: Vec<u8>,
) -> (std::io::Result<usize>, Vec<u8>) {
    use std::os::fd::AsRawFd;
    // A batch over 4 GiB goes in parts: the first is a short send.
    let len = buf.len().min(u32::MAX as usize);
    #[cfg(debug_assertions)]
    let len = match test_send_now() {
        TestSend::As => len,
        TestSend::Short => (len / 2).max(1),
        TestSend::None => return (Err(std::io::ErrorKind::WouldBlock.into()), buf),
        TestSend::Interrupted => return (Err(std::io::ErrorKind::Interrupted.into()), buf),
    };
    let sqe = io_uring::opcode::Send::new(
        io_uring::types::Fd(stream.as_raw_fd()),
        buf.as_ptr(),
        len as u32,
    )
    .flags(libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL)
    .build();
    tokio_uring::UnsubmittedOneshot::new(
        SendNow {
            _stream: Rc::clone(stream),
            buf,
        },
        SendNowOutput,
        sqe,
    )
    .submit()
    .await
}

/// Debug builds only, for tests: what `send_now` does with its next batch.
#[cfg(debug_assertions)]
#[derive(Clone, Copy)]
enum TestSend {
    /// Sends it, as a release build does.
    As,
    /// Sends half of it at most: a short send.
    Short,
    /// Sends none of it: `WouldBlock`.
    None,
    /// Sends none of it: `Interrupted`.
    Interrupted,
}

/// `KIVIDB_TEST_SEND_NOW`, a comma-separated cycle of `as`, `short`, `none`
/// and `interrupted` that the batches of every connection take in turn, so
/// that a test meets each way a send without waiting can end, wherever the
/// kernel's socket buffers stand. Unset: every batch `as`.
#[cfg(debug_assertions)]
fn test_send_now() -> TestSend {
    static CYCLE: std::sync::OnceLock<Vec<TestSend>> = std::sync::OnceLock::new();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let cycle = CYCLE.get_or_init(|| {
        std::env::var("KIVIDB_TEST_SEND_NOW")
            .unwrap_or_default()
            .split(',')
            .filter_map(|s| match s.trim() {
                "as" => Some(TestSend::As),
                "short" => Some(TestSend::Short),
                "none" => Some(TestSend::None),
                "interrupted" => Some(TestSend::Interrupted),
                _ => None,
            })
            .collect()
    });
    if cycle.is_empty() {
        return TestSend::As;
    }
    cycle[NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % cycle.len()]
}

/// `write`, a batch of replies being written, with what the client sends
/// meanwhile read into `carried`, to be run after it (#865), as
/// `server::read_while_writing` does on the tokio loop: a client that sends
/// a whole pipeline before it reads a reply is still sending when its first
/// replies fill the socket, and if the connection stopped reading until they
/// were written, each side would wait for the other for good. Past
/// `client-query-buffer-limit` or `limit`, the socket is shut down, which
/// ends the write with an error, and the connection with it.
async fn read_while_writing<T>(
    mut write: std::pin::Pin<&mut dyn std::future::Future<Output = T>>,
    watch: &PeerWatch,
    read_ahead: crate::server::ReadAhead<'_>,
    activity: &crate::client_registry::Activity,
    mut limit: crate::server::HardLimit,
) -> T {
    let mut reading = true;
    loop {
        tokio::select! {
            biased;
            written = &mut write => return written,
            read = watch.read_into(read_ahead.carried), if reading => match read {
                Ok(n) if n > 0 => {
                    crate::stats::TOTAL_NET_INPUT_BYTES
                        .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
                    crate::stats::record_read();
                    activity.touch();
                    activity.note_read(n);
                    if crate::server::carried_too_much(
                        read_ahead.held_elsewhere,
                        read_ahead.carried,
                        read_ahead.carried_from,
                        activity,
                    )
                        || limit.over_after(n)
                    {
                        // SAFETY: the connection's descriptor, open while it runs.
                        unsafe { libc::shutdown(watch.fd, libc::SHUT_RDWR) };
                        reading = false;
                    }
                    // The write's end is seen when the ring is next entered:
                    // a client that sends faster than this reads would be
                    // read on past it, and no other connection served.
                    tokio::task::yield_now().await;
                }
                // The client's end, or an error: the connection's next read
                // sees it again.
                _ => reading = false,
            },
        }
    }
}

/// `wait`, unless the client goes first: `None` then. For `WAIT` and
/// `WAITAOF`, which a client that has gone must not be left in. Boxed, for
/// the reason given at [`PeerWatch::gone`]; the allocation is made only for
/// them.
fn unless_gone<'a, T: 'a>(
    wait: impl std::future::Future<Output = T> + 'a,
    watch: &'a PeerWatch,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<T>> + 'a>> {
    Box::pin(async move {
        tokio::select! {
            biased;
            done = wait => Some(done),
            () = watch.gone() => None,
        }
    })
}

fn needs_slow_path(cmd0: &[u8]) -> bool {
    let first = cmd0.first().copied().unwrap_or(0) | 0x20; // to lowercase
    // Only commands starting with these letters can possibly need interception.
    // s: SUBSCRIBE, SSUBSCRIBE
    // p: PSUBSCRIBE, PSYNC
    // m: MULTI
    // d: DISCARD
    // w: WATCH
    // u: UNWATCH
    // e: EXEC
    // a: AUTH
    if !matches!(
        first,
        b's' | b'p' | b'm' | b'd' | b'w' | b'u' | b'e' | b'a' | b'h' | b'r' | b'c'
    ) {
        return false;
    }
    // Second filter: byte-wise case-insensitive comparison (no UTF-8
    // validation). CLIENT first: none of the rest starts with `c`, so a
    // `c` command runs just this one compare, and every other command in
    // the set runs only the one extra.
    ascii_eq_ignore_case(cmd0, b"CLIENT")
        || ascii_eq_ignore_case(cmd0, b"SUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"PSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"SSUBSCRIBE")
        // See the matching note in server.rs: RESP3 clients handle the
        // UNSUBSCRIBE family inline on the slow path instead of in the RESP2
        // subscriber loop. Length-compares first, so hot commands are unaffected.
        || ascii_eq_ignore_case(cmd0, b"UNSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"PUNSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"SUNSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"PSYNC")
        || ascii_eq_ignore_case(cmd0, b"SYNC")
        || ascii_eq_ignore_case(cmd0, b"MULTI")
        || ascii_eq_ignore_case(cmd0, b"DISCARD")
        || ascii_eq_ignore_case(cmd0, b"WATCH")
        || ascii_eq_ignore_case(cmd0, b"UNWATCH")
        || ascii_eq_ignore_case(cmd0, b"EXEC")
        || ascii_eq_ignore_case(cmd0, b"AUTH")
        || ascii_eq_ignore_case(cmd0, b"RESET")
        || ascii_eq_ignore_case(cmd0, b"HELLO")
        || ascii_eq_ignore_case(cmd0, b"WAITAOF")
        || ascii_eq_ignore_case(cmd0, b"WAIT")
        || ascii_eq_ignore_case(cmd0, b"MONITOR")
        // Answered with nothing when it goes ahead: see `shutdown`.
        || ascii_eq_ignore_case(cmd0, b"SHUTDOWN")
}

/// Eligibility check for MULTI/EXEC's lock-held fast-apply path (see the EXEC arm in
/// `handle_client`). Returns the queued `(key, value)` pairs only when every queued command
/// is an unconditional `SET key value` (exactly 3 args) — the shape a WATCH+CAS retry loop
/// produces — there's at least one WATCHed key (nothing to protect otherwise), and neither
/// MONITOR nor CLIENT TRACKING is active (the fast path skips those side effects entirely
/// rather than risk getting them subtly wrong, so it declines instead when they matter).
/// Anything else falls back to the existing per-command dispatch loop, unchanged.
fn exec_fast_apply_sets(
    watched_keys_empty: bool,
    queue: &[Vec<Vec<u8>>],
) -> Option<Vec<(String, Vec<u8>)>> {
    if watched_keys_empty
        || crate::monitor::MONITOR_COUNT.load(std::sync::atomic::Ordering::Relaxed) > 0
        || crate::tracking::TRACKING_CLIENT_COUNT.load(std::sync::atomic::Ordering::Relaxed) > 0
    {
        return None;
    }
    queue
        .iter()
        .map(|cmd| {
            if cmd.len() == 3 && cmd[0].eq_ignore_ascii_case(b"SET") {
                std::str::from_utf8(&cmd[1])
                    .ok()
                    .map(|k| (k.to_string(), cmd[2].clone()))
            } else {
                None
            }
        })
        .collect()
}

/// A connection's buffer that has grown past this is given back once it is
/// empty, rather than kept.
const BIG_BUFFER: usize = 256 * 1024;

/// How much room a read is given at a time. Like Redis's `PROTO_IOBUF_LEN`,
/// a fresh read asks for a full 32 KiB so a pipelined batch or a large bulk
/// arrives in as few syscalls as possible; the buffer is only ever reserved
/// in these units, so this is also the floor a reclaimed buffer returns to.
const READ_BUFFER: usize = 32 * 1024;
/// A read is only submitted when the buffer has at least this much spare
/// capacity left. Below it, another `READ_BUFFER`-sized chunk is reserved
/// first, so a read never lands in a sliver of free space.
const READ_MIN: usize = 8 * 1024;
/// The room a connection's reads start with, and what its read buffer goes
/// back to once it has gone `UNUSED_TURNS` turns without needing more: a
/// read is always in flight, with its buffer in the kernel, so an idle
/// connection holds this much for reading. A read that fills it makes the
/// next one `READ_BUFFER`'s room.
const READ_SIZE: usize = 4 * 1024;
/// Turns in a row that did not need more than `READ_SIZE` of the read
/// buffer before a grown, empty one goes back to `READ_SIZE`, and the reply
/// buffers with it. A turn needs more when its read fills the room it was
/// given, when the buffer holds more than `READ_SIZE` after the read, or
/// when a request is still partly held at the turn's end. So a client whose
/// requests arrive across several small reads, or that sends a pipelined
/// burst between a few single commands, keeps the size it uses from one
/// request or burst to the next, rather than growing and giving it back
/// each time; one that sends only small requests for this many turns gives
/// it back.
const UNUSED_TURNS: u32 = 16;

/// A connection's subscriptions, made at its first SUBSCRIBE, with the task
/// that writes its messages. On this thread: the stream is not `Send`. It
/// shares the fd with the connection loop and the push task, hence the guard.
fn open_subscriptions(
    pubsub: &PubSubHub,
    client_registry: &crate::client_registry::ClientRegistry,
    client_id: u64,
    stream: &Rc<TcpStream>,
    write_guard: &Rc<tokio::sync::Mutex<()>>,
) -> crate::pubsub::Subscriptions {
    let (mut subs, mut outbox) =
        crate::pubsub::connect(pubsub, std::sync::Arc::clone(client_registry), client_id);
    let stream = Rc::clone(stream);
    let write_guard = Rc::clone(write_guard);
    let registry = std::sync::Arc::clone(client_registry);
    subs.forwarded_by(tokio_uring::spawn(async move {
        while let Some(mut batch) = outbox.next().await {
            let _w = write_guard.lock().await;
            // With the guard held: see `Batch::encode`.
            let frames = batch.encode(registry.get_resp(client_id));
            if frames.is_empty() {
                continue;
            }
            crate::stats::TOTAL_NET_OUTPUT_BYTES
                .fetch_add(frames.len() as u64, std::sync::atomic::Ordering::Relaxed);
            crate::stats::record_write();
            let (res, frames) = stream.write_all(frames).await;
            if res.is_err() {
                break;
            }
            batch.written(frames);
        }
    }));
    subs
}

/// A connection made a monitor, with the task that writes what it is shown.
/// On this thread, sharing the fd as the subscriptions' task does.
fn start_monitoring(
    monitor_registry: &crate::monitor::SharedMonitorRegistry,
    client_registry: &crate::client_registry::ClientRegistry,
    client_id: u64,
    pubsub: &PubSubHub,
    stream: &Rc<TcpStream>,
    write_guard: &Rc<tokio::sync::Mutex<()>>,
) -> crate::monitor::Monitoring {
    let (mut monitoring, mut outbox) = crate::monitor::connect(
        monitor_registry,
        std::sync::Arc::clone(client_registry),
        client_id,
        pubsub.shared_limits(),
    );
    let stream = Rc::clone(stream);
    let write_guard = Rc::clone(write_guard);
    monitoring.forwarded_by(tokio_uring::spawn(async move {
        while let Some(lines) = outbox.next().await {
            let _w = write_guard.lock().await;
            crate::stats::TOTAL_NET_OUTPUT_BYTES
                .fetch_add(lines.len() as u64, std::sync::atomic::Ordering::Relaxed);
            crate::stats::record_write();
            let (res, lines) = stream.write_all(lines).await;
            if res.is_err() {
                break;
            }
            outbox.written(lines);
        }
    }));
    monitoring
}

/// What `receiver` is sent, while it is there: it is lent, and may be taken
/// back meanwhile. Taken out once it has been sent something: it is not to be
/// asked again, here or by who takes it back.
async fn lent<T>(
    receiver: &std::cell::RefCell<Option<tokio::sync::oneshot::Receiver<T>>>,
) -> Result<T, tokio::sync::oneshot::error::RecvError> {
    std::future::poll_fn(|cx| {
        let mut lent = receiver.borrow_mut();
        let Some(asked) = &mut *lent else {
            return std::task::Poll::Pending;
        };
        let sent = std::task::ready!(std::pin::Pin::new(asked).poll(cx));
        *lent = None;
        std::task::Poll::Ready(sent)
    })
    .await
}

/// Another handle on the socket of `stream`, for the worker it moves to.
#[cfg(feature = "lua")]
fn second_handle(stream: &TcpStream) -> std::io::Result<std::net::TcpStream> {
    let fd = std::os::fd::AsRawFd::as_raw_fd(stream);
    // SAFETY: `stream` owns `fd` and outlives this borrow of it.
    let fd = unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) };
    Ok(fd.try_clone_to_owned()?.into())
}

/// The address a client connected to: `laddr` in `CLIENT LIST`.
fn local_address(stream: &TcpStream) -> Option<std::net::SocketAddr> {
    let fd = std::os::fd::AsRawFd::as_raw_fd(stream);
    // SAFETY: `stream` owns `fd` and outlives this borrow of it.
    let fd = unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) };
    socket2::SockRef::from(&fd).local_addr().ok()?.as_socket()
}

/// What is kept for a client for as long as it is connected, whichever
/// worker serves it.
struct Client {
    guard: ClientGuard,
    activity: Arc<crate::client_registry::Activity>,
    query_buffer: Arc<crate::client_registry::QueryBufferMetrics>,
    /// `CLIENT KILL`. `None` once it has been taken along to another worker,
    /// or has come.
    kill_rx: Option<crate::client_registry::KillRx>,
    /// What is pushed to it (`CLIENT TRACKING`). `None` likewise.
    push_tx: tokio::sync::mpsc::Sender<Vec<u8>>,
    push_rx: Option<tokio::sync::mpsc::Receiver<Vec<u8>>>,
}

/// However a connection ends — the client leaving, an error, a kill — what
/// was kept for it goes: the keys it was tracking, and its entry in the
/// registry (which is where a tracking client stops being counted).
struct ClientGuard {
    id: u64,
    registry: crate::client_registry::ClientRegistry,
    tracking: crate::tracking::TrackingTable,
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.tracking.unregister_client(self.id);
        self.registry.unregister(self.id);
    }
}

/// A connection on its way from one worker to another (`script_home`). It
/// leaves between two turns of its loop, with nothing under way and in no
/// state but this: the rest is as it is for a new connection.
#[cfg_attr(not(feature = "lua"), allow(dead_code))]
pub struct Moving {
    /// The worker it goes to.
    pub to: usize,
    client: Client,
    session: Session,
}

/// What a client has set on its connection, as far as one that moves can
/// have set it, and the part of its next request that has arrived: the
/// locals of these names in [`handle_client`].
struct Session {
    selected_db: usize,
    authenticated_user: Option<String>,
    restricted: crate::acl::Restricted,
    acl_epoch_seen: u64,
    resp_version: u8,
    #[cfg(feature = "lua")]
    scripts: crate::script_home::Scripts,
    parse_buf: Vec<u8>,
    parse_start: usize,
    progress: resp::parse::Progress,
    private_query_buffer: bool,
    read_small: bool,
}

/// A connection for another worker to go on with: a handle on its socket
/// (the one its last worker had is closed), the client's address, and the
/// rest.
pub type Leaving = (std::net::TcpStream, String, Box<Moving>);

/// Serve a client until it goes (`None`), or until another worker is to go
/// on serving it, which is then given it as `moved`.
#[allow(clippy::too_many_arguments)]
pub async fn handle_client(
    stream: TcpStream,
    moved: Option<Box<Moving>>,
    store: store::Store,
    lastsave: Arc<RwLock<i64>>,
    aof_tx: crate::aof::AofTx,
    _aof_enabled: bool,
    config: Arc<crate::config::Config>,
    started_at: Arc<Instant>,
    index_store: vector::IndexStore,
    dict_store: vector::DictStore,
    wait_table: Arc<crate::wait_table::WaitTable>,
    ts_index: store::SharedTsIndex,
    pubsub: PubSubHub,
    hub_tx: crate::replication::HubTx,
    repl_state: Arc<crate::replication::ReplState>,
    watch_registry: crate::watch::WatchRegistry,
    client_registry: crate::client_registry::ClientRegistry,
    peer_addr: String,
    acl_store: crate::acl::AclStore,
    acl_log: crate::acl::SharedAclLog,
    slowlog: crate::slowlog::SharedSlowLog,
    latency: crate::latency::SharedLatencyTracker,
    compaction_tx: crate::vector::CompactionTx,
    cluster_state: Arc<crate::cluster::ClusterState>,
    monitor_registry: crate::monitor::SharedMonitorRegistry,
    tracking_table: crate::tracking::TrackingTable,
) -> Result<Option<Leaving>, Box<dyn std::error::Error>> {
    if moved.is_none() {
        let fd = std::os::fd::AsRawFd::as_raw_fd(&stream);
        // SAFETY: `stream` owns `fd` and outlives this borrow of it.
        let fd = unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) };
        crate::listen::keep_alive(socket2::SockRef::from(&fd));
        stream.set_nodelay(true)?;
    }
    // Which client address of a node this client is told in a cluster
    // (#847): its family does not change while it is connected.
    let peer_ipv6 = crate::cluster::is_ipv6_peer(&peer_addr);
    if moved.is_none()
        && let Some(denied) = crate::protected_mode::refusal(&acl_store, &peer_addr)
    {
        let _ = stream.write_all(denied.to_vec()).await;
        return Ok(None);
    }

    // ── Client registry bookkeeping ──────────────────────────────────────
    let new_client = || {
        let client_id = crate::client_registry::next_client_id();
        let (mut client_info, kill_rx) =
            crate::client_registry::ClientInfo::new(client_id, peer_addr.clone());
        // The socket's own address, as Redis shows it (#566): not the bind
        // setting, which can be 0.0.0.0.
        client_info.laddr = local_address(&stream).map_or_else(
            || crate::config::host_port(&config.first_bind_ip(), config.port),
            |a| a.to_string(),
        );
        // Push channel for out-of-band invalidation messages (CLIENT TRACKING).
        let (push_tx, push_rx) =
            tokio::sync::mpsc::channel::<Vec<u8>>(crate::client_registry::PUSH_QUEUE_FRAMES);
        client_info.push_tx = Some(push_tx.clone());
        let activity = Arc::clone(&client_info.activity);
        let query_buffer = Arc::clone(&client_info.query_buffer);
        client_registry.register(client_info);
        Client {
            guard: ClientGuard {
                id: client_id,
                registry: Arc::clone(&client_registry),
                tracking: Arc::clone(&tracking_table),
            },
            activity,
            query_buffer,
            kill_rx: Some(kill_rx),
            push_tx,
            push_rx: Some(push_rx),
        }
    };
    let (client, mut session) = match moved {
        Some(moved) => (moved.client, Some(moved.session)),
        None => (new_client(), None),
    };
    let Client {
        guard: _guard,
        activity,
        query_buffer,
        kill_rx,
        push_tx: _push_tx,
        push_rx,
    } = client;
    let client_id = _guard.id;
    // `CLIENT REPLY`.
    let mut reply_gate = crate::client_registry::ReplyGate::default();

    // ── Connection state ─────────────────────────────────────────────────
    // Small to start with, as a connection that is opened and left idle
    // holds it: see `READ_SIZE`.
    // One that has moved here goes on with its own, and what is in it.
    let mut parse_buf: Vec<u8> = session.as_mut().map_or_else(
        || Vec::with_capacity(READ_SIZE),
        |session| std::mem::take(&mut session.parse_buf),
    );
    // Whether the next read is given `READ_SIZE`'s room rather than
    // `READ_BUFFER`'s; and the turns in a row that did not need more than
    // `READ_SIZE` of the read buffer (see `UNUSED_TURNS`).
    let mut read_small = session.as_ref().is_none_or(|session| session.read_small);
    let mut unused_turns = 0u32;
    // The capacity past which the reply buffer just written is let go of
    // rather than kept: `BIG_BUFFER`, or none when the buffers are given
    // back while a reply larger than `READ_SIZE` waits to be written.
    let mut keep_written = BIG_BUFFER;
    let mut private_query_buffer = session
        .as_ref()
        .is_some_and(|session| session.private_query_buffer);
    let mut last_query_buffer_activity = Instant::now();
    let query_buffer_idle_resize_after =
        std::time::Duration::from_millis(config.query_buffer_idle_resize_after_ms);
    let mut query_buffer_peak = 0usize;
    let mut parse_start = session.as_ref().map_or(0, |session| session.parse_start);
    // How far the request still arriving has been read.
    let mut progress = session.as_mut().map_or_else(Default::default, |session| {
        std::mem::take(&mut session.progress)
    });
    if session.is_none() {
        query_buffer.update(0, 0, private_query_buffer);
    } else {
        let arrived = parse_buf.len() - parse_start;
        query_buffer_peak = arrived.max(progress.minimum_capacity());
        query_buffer.update(
            arrived,
            parse_buf.capacity() - parse_buf.len(),
            private_query_buffer,
        );
    }
    // The reply buffers grow with the replies they are given, and keep that
    // size: a connection that has sent nothing holds none.
    let mut out_buf: Vec<u8> = Vec::new();
    let mut spare_buf: Vec<u8> = Vec::new();
    // Out-of-band pushes (CLIENT TRACKING invalidations, RESP3 pub/sub
    // deliveries) are written by their own task rather than being drained by
    // the read loop.
    //
    // Draining them in the read loop — as this path used to — only flushes
    // after the client sends its *next* command. For an invalidation that is a
    // latency bug; for a pub/sub subscriber it is fatal, because an idle
    // subscriber never sends anything and so never receives anything.
    //
    // The obvious alternative, `select!`-ing over `stream.read()`, is not safe
    // here: tokio_uring cannot cancel an in-flight op, so a losing read arm
    // leaks its buffer until the kernel completes it. That is precisely the bug
    // documented on `handle_replica_connection_uring` above (unbounded memory
    // growth per idle connection). A separate task sidesteps it entirely — the
    // read is never raced.
    //
    // Both writers therefore share the fd, so writes are serialised through
    // `write_guard`. Without it two concurrent `write_all` calls can interleave
    // mid-frame (write_all loops internally on partial writes) and corrupt the
    // stream. Uncontended it is a plain atomic swap, and it is taken once per
    // flush — not per command.
    let stream = Rc::new(stream);
    let write_guard: Rc<tokio::sync::Mutex<()>> = Rc::new(tokio::sync::Mutex::new(()));
    // For seeing that the client has gone while the connection waits on
    // something. Declared after `stream`, so that it is dropped first, and
    // the descriptor it watches is still open when it is taken out of the
    // reactor.
    let peer_watch = PeerWatch::new(std::os::fd::AsRawFd::as_raw_fd(&*stream));
    // After `stream` too: `CLIENT KILL` shuts this descriptor while listed. A
    // connection that has moved here has another than it had.
    let listed_socket = crate::client_registry::ListedSocket::new(
        &client_registry,
        client_id,
        std::os::fd::AsRawFd::as_raw_fd(&*stream),
    );
    // Both this task's queue and the next one's receiver are lent to them, to
    // be taken back should the connection move to another worker. Neither
    // holds anything of theirs but while it runs: a push taken out of the
    // queue is written, or waits, by a task that has or awaits `write_guard`.
    let push_rx = Rc::new(std::cell::RefCell::new(push_rx));
    let kill_rx = Rc::new(std::cell::RefCell::new(kill_rx));
    let push_task = {
        let stream = Rc::clone(&stream);
        let write_guard = Rc::clone(&write_guard);
        let push_rx = Rc::clone(&push_rx);
        tokio_uring::spawn(async move {
            while let Some(msg) = std::future::poll_fn(|cx| match &mut *push_rx.borrow_mut() {
                Some(push_rx) => push_rx.poll_recv(cx),
                None => std::task::Poll::Pending,
            })
            .await
            {
                let _w = write_guard.lock().await;
                crate::stats::TOTAL_NET_OUTPUT_BYTES
                    .fetch_add(msg.len() as u64, std::sync::atomic::Ordering::Relaxed);
                crate::stats::record_write();
                let (res, _) = stream.write_all(msg).await;
                if res.is_err() {
                    break;
                }
            }
        })
    };
    // Stops the forwarder touching the fd once this connection hands off to a
    // replica/monitor/subscriber loop, or ends.
    struct PushTaskGuard(tokio::task::JoinHandle<()>);
    impl Drop for PushTaskGuard {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _push_task = PushTaskGuard(push_task);

    // ── CLIENT KILL ─────────────────────────────────────────────────────────
    //
    // The tokio loop races `kill_rx` against the socket read in a `select!`.
    // That is not available here: tokio_uring cannot cancel an in-flight op, so
    // a losing read arm would leak its buffer until the kernel completes it.
    // Checking `kill_rx` before each read — which is all this path used to do —
    // only fires once the client sends something, so killing an *idle* client
    // did nothing at all and it kept answering PING.
    //
    // Shutting the socket down instead makes the in-flight read complete on its
    // own, which needs no cancellation: the loop then sees `Ok(0)` and exits by
    // the ordinary close path. Redis sends no reply to a killed client either.
    //
    // Except to one that killed itself (`CLIENT KILL … SKIPME no`), which is
    // owed the reply to that command: for it only the reading side is shut,
    // so the reply is written and the read after it is the one that ends.
    let kill_task = {
        let kill_fd = std::os::fd::AsRawFd::as_raw_fd(&*stream);
        let activity = Arc::clone(&activity);
        let kill_rx = Rc::clone(&kill_rx);
        tokio_uring::spawn(async move {
            // Resolves with Err when the sender is dropped at deregistration,
            // i.e. the connection ended on its own — nothing to do then.
            if lent(&kill_rx).await.is_ok() {
                let how = if activity.closes_after_reply() {
                    libc::SHUT_RD
                } else {
                    libc::SHUT_RDWR
                };
                // SAFETY: `kill_fd` belongs to `stream`, which is kept alive by
                // the `Rc` held in this function for as long as this task can
                // run — the guard below aborts it before that `Rc` is dropped.
                unsafe {
                    libc::shutdown(kill_fd, how);
                }
            }
        })
    };
    struct KillTaskGuard(tokio::task::JoinHandle<()>);
    impl Drop for KillTaskGuard {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _kill_task = KillTaskGuard(kill_task);

    // This connection's subscriptions, while it has any. `None` otherwise, so
    // that a connection that never uses pub/sub allocates nothing for it.
    let mut subscriptions: Option<crate::pubsub::Subscriptions> = None;
    // The clock of `client-output-buffer-limit`'s soft limit, for its replies.
    let mut reply_limit = crate::output_limits::ReplyLimit::default();
    // How a blocking command's wait was cut short. See `park_blocking_uring`.
    let mut interrupted = crate::commands::blocking::Interrupted::default();

    let mut selected_db: usize = 0;
    // Tracks whether the current authenticated user has a key/command restriction.
    // Drives RESTRICTED_KEY_CLIENTS/RESTRICTED_CMD_CLIENTS so handler.rs can
    // fast-exit on the common path. Kept in sync via acl::track_restriction_counters.
    // Declared before authenticated_user below because the implicit-default-user
    // path also needs to seed these from the "default" user's actual ACL rules.
    let mut restricted = crate::acl::Restricted::default();
    // The ACL as of when those flags were worked out; see `acl::ACL_EPOCH`.
    // Read first, so a change racing with the lookup below is noticed.
    let mut acl_epoch_seen = crate::acl::ACL_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    // None = not authenticated, Some(name) = authenticated as this user
    let mut authenticated_user: Option<String> = if let Some(session) = &mut session {
        // It moved here, its counts and all.
        selected_db = session.selected_db;
        restricted = std::mem::take(&mut session.restricted);
        acl_epoch_seen = session.acl_epoch_seen;
        session.authenticated_user.clone()
    } else if crate::acl::default_user_is_open(&acl_store) {
        // Connections start implicitly authenticated as "default" when that
        // user needs no password — asked of the user table, where a password
        // from `--requirepass`, from the ACL file or from `ACL SETUSER` all
        // end up, and not of `--requirepass` alone -- but "default" is a real
        // ACL user and can carry
        // its own command/key restrictions (`ACL SETUSER default ... -flushall`).
        // Route through the same counter bookkeeping AUTH uses, or a restricted
        // default user's rules are silently never enforced for connections that
        // never explicitly call AUTH.
        if let Some(user) = acl_store.read().get("default") {
            crate::acl::track_restriction_counters(user, &mut restricted.key, &mut restricted.cmd);
        }
        Some("default".to_string())
    } else {
        None
    };

    // Transaction state — only touched when MULTI/EXEC/WATCH are used.
    use crate::commands::transaction::TxState;
    let mut tx = TxState::new();
    // A command of the batch being answered may have queued an AOF
    // record: its reply waits for it (see `aof::written`).
    let mut aof_wait = false;
    // While the AOF cannot be written: where `AOF_WRITTEN` stood when a
    // command that would be logged came, refused, most likely (see
    // `aof::note_logged_command`).
    let mut aof_refused_from: Option<u64> = None;
    let dirty_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // Negotiated RESP protocol version, updated by HELLO. Kept as local connection
    // state (not read from client_registry per command) so execute_command's
    // per-command null-encoding check doesn't hit the shared client_registry lock
    // on every single command across every worker thread.
    let mut resp_version: u8 = session.as_ref().map_or(2, |session| session.resp_version);
    // Its top bit is `CLIENT NO-TOUCH` (`RESP_NO_TOUCH`): it goes into each
    // command's `Ctx::resp` with the protocol at no cost of its own, and is
    // read back from `client_registry` only after a `CLIENT` (#566). The
    // protocol is `resp_version & RESP_VERSION`.

    enum ConnectionHandoff {
        Replica {
            legacy_sync: bool,
            /// What the replica asked to continue from, if anything.
            psync: Option<crate::replication::PsyncRequest>,
        },
    }
    // `MONITOR` mode, while the connection is in it.
    let mut monitoring: Option<crate::monitor::Monitoring> = None;
    // What a script run for this connection is given: see where it is made.
    #[cfg(feature = "lua")]
    let mut lua_env: Option<crate::lua_vm_blocking::ClientExecEnv> = None;
    // What a command sent to a thread of its own runs with (`offloaded`):
    // the connection as it is now.
    macro_rules! client_env {
        () => {
            crate::deferred::ClientExecEnv::snapshot(
                &store,
                &lastsave,
                crate::deferred::AofBridge::Tokio(aof_tx.clone()),
                &config,
                &started_at,
                &index_store,
                &dict_store,
                &wait_table,
                &ts_index,
                &pubsub,
                &hub_tx,
                &repl_state,
                &watch_registry,
                &client_registry,
                &acl_store,
                &acl_log,
                &slowlog,
                &latency,
                &compaction_tx,
                &cluster_state,
                &monitor_registry,
                &tracking_table,
                &peer_addr,
                client_id,
                resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0,
                authenticated_user.as_deref().unwrap_or("default"),
            )
        };
    }

    // The worker this connection is to move to, once it can (`script_home`).
    #[cfg(feature = "lua")]
    let mut move_to: Option<usize> = None;
    #[cfg(feature = "lua")]
    let mut scripts = session.map_or_else(Default::default, |session| session.scripts);

    // After a `SHUTDOWN` that failed: what follows it in the buffer is read
    // before anything more is, and was not answered before it.
    let mut reparse = false;
    // The read submitted with the last write (#865), reading into
    // `parse_buf` from `early_from`; or how much it read, if it was done
    // while the write went on. Its own handle on the socket, so that the
    // stream itself can be handed on.
    let reader = Rc::clone(&stream);
    let mut early = std::pin::pin!(None);
    let mut early_from = 0usize;
    let mut early_got: Option<usize> = None;
    // What was read while replies waited to be written, with how much of it
    // has been parsed (see `read_while_writing`).
    let mut carried: Vec<u8> = Vec::new();
    let mut carried_from = 0usize;
    // Bytes at `parse_buf`'s end not yet offered to the parser: `carried`'s
    // vector is handed to `parse_buf` whole when it is replayed — the same
    // bytes stay in the one allocation rather than being copied a chunk a
    // turn into a second, doubling, one — and a read's worth is offered a
    // turn, as a chunk moved a turn was (#865).
    let mut unpresented = 0usize;
    // The value of the request that is arriving, cut out of it and read into a
    // block of its own (`big_argument`); and `output_limits::ARGUMENT` while
    // there is one.
    let mut argument: Option<crate::types::SharedBytes> = None;
    let mut argument_due = 0u8;
    loop {
        let was_private_at_read = private_query_buffer;
        // No `kill_rx` check here any more — the watcher task above shuts the
        // socket down, so a kill surfaces as `Ok(0)` from the read below even
        // when the client is idle.
        //
        // The read is never raced away. tokio_uring cannot cancel an in-flight
        // op, so a losing `select!` arm would leak the buffer it owns until the
        // kernel completes it (see the note above); the read submitted with a
        // write is raced against it by reference only, and awaited here
        // whichever finishes first. Reading straight into
        // `parse_buf` — the same zero-copy path an ordinary client uses — keeps
        // the buffer owned by this loop for exactly the duration of the read.
        // The buffers are therefore rebuilt only *between* batches, when this
        // loop owns them and no read or write that points into them is in
        // flight:
        //
        // - a private buffer past the resize threshold, right after a read
        //   completes, once the client was idle for
        //   `query-buffer-idle-resize-after` or its recent peak is under
        //   half of it (below);
        // - a read buffer past `BIG_BUFFER`, at the end of the turn that
        //   leaves it empty;
        // - a grown read buffer, back to `READ_SIZE`, at the end of a turn
        //   that leaves it empty once `UNUSED_TURNS` turns in a row have not
        //   needed more than `READ_SIZE` of it; the reply buffers with it,
        //   the spare one at once (no write is in flight then) and the one
        //   holding this turn's replies at once if those fit in `READ_SIZE`,
        //   or else after they are written, so that a large reply is not
        //   copied just before it is sent.
        //
        // The read submitted with a write takes `parse_buf` with it, so none
        // of these happens while it is pending: it is awaited at the top of
        // the next turn first. An idle client whose oversized buffer is not
        // followed by another read keeps that buffer until the next read
        // opportunity; that is the accepted io_uring tradeoff for not racing
        // the read (Redis shrinks such buffers from its client cron instead).
        //
        // Whether this turn's bytes were moved out of `carried`, already
        // held, rather than read: what is already held is not reserved for
        // again — `parse_buf` would reserve a request's full length while
        // `carried` still holds it, and the client would keep the two (#869).
        let mut fed_from_carried = false;
        let (unparsed, n) = if std::mem::take(&mut reparse) {
            // Only a `SHUTDOWN` that failed reparses, and its turn submitted
            // no read with its write.
            debug_assert!(early.is_none(), "a read in flight on a turn that reparses");
            (parse_buf.len(), 0)
        } else if let Some(read) = early.as_mut().as_pin_mut() {
            // The read submitted with the last write.
            let (res, buffer): (_, tokio_uring::buf::Slice<Vec<u8>>) = read.await;
            early.set(None);
            parse_buf = buffer.into_inner();
            match res {
                Ok(0) | Err(_) => break,
                Ok(n) => (early_from, n),
            }
        } else if let Some(n) = early_got.take() {
            // The same, done while the write went on.
            (early_from, n)
        } else if unpresented > 0 {
            // What `carried`'s vector was handed over as is offered on, a
            // read's worth a turn.
            fed_from_carried = true;
            unpresented = unpresented.saturating_sub(READ_BUFFER);
            (parse_buf.len(), 0)
        } else if !carried.is_empty() {
            // What was read while replies waited, a read's worth a turn, as
            // a read would have brought it: what one turn runs, and so the
            // replies the output limit looks at after it, is no more than a
            // read brings (#865).
            fed_from_carried = true;
            if parse_start == parse_buf.len() {
                // `carried`'s whole vector becomes the parse buffer when
                // nothing of the buffer's is still to run: the read ahead
                // is then replayed out of the allocation it was read into,
                // rather than copied a chunk a turn into a second one that
                // doubles its way up while `carried` still holds the same
                // bytes.
                std::mem::swap(&mut parse_buf, &mut carried);
                parse_start = carried_from;
                // The buffer's own allocation is not kept in `carried`
                // either: what the next wait reads grows its own.
                carried = Vec::new();
                carried_from = 0;
                let remaining = parse_buf.len() - parse_start;
                unpresented = remaining.saturating_sub(READ_BUFFER);
                (parse_start, remaining)
            } else {
                let unparsed = parse_buf.len();
                let to = carried.len().min(carried_from + READ_BUFFER);
                parse_buf.extend_from_slice(&carried[carried_from..to]);
                let n = to - carried_from;
                carried_from = to;
                if carried_from == carried.len() {
                    carried = Vec::new();
                    carried_from = 0;
                } else if carried_from > carried.len() / 2 {
                    // What was moved out of `carried` is given back —
                    // capacity with it — in steps, rather than at the end
                    // (#869).
                    carried = carried.split_off(carried_from);
                    carried_from = 0;
                }
                (unparsed, n)
            }
        } else {
            let spare = parse_buf.capacity() - parse_buf.len();
            if read_small {
                if spare < READ_SIZE / 4 {
                    parse_buf.reserve(READ_SIZE);
                }
            } else if spare < READ_MIN {
                parse_buf.reserve(READ_BUFFER);
            }
            let unparsed = parse_buf.len();
            let room = parse_buf.capacity() - unparsed;
            let (res, buffer) = stream.read(parse_buf.slice(unparsed..)).await;
            parse_buf = buffer.into_inner();
            match res {
                Ok(0) => break,
                Ok(n) => {
                    // A full read means more is waiting: the next has
                    // `READ_BUFFER`'s room.
                    if n == room {
                        read_small = false;
                        unused_turns = 0;
                        // As the Tokio loop does: the room a read brings the
                        // rest of a burst in, whatever a request cut inside
                        // a bulk string reserved.
                        if parse_buf.capacity() < READ_BUFFER {
                            parse_buf.reserve(READ_BUFFER - parse_buf.len());
                        }
                    } else if parse_buf.len() > READ_SIZE {
                        unused_turns = 0;
                    } else {
                        unused_turns = unused_turns.saturating_add(1);
                    }
                    (unparsed, n)
                }
                // cleanup runs below via the break path
                Err(_) => break,
            }
        };
        // What was read ends the buffer. Checked here, before the trim below,
        // which takes the consumed front off a private buffer (#893).
        debug_assert_eq!(parse_buf.len(), unparsed + n);
        // Bytes arrived from the socket: the client is active, so its idle
        // clock restarts. Once per read, not once per command — a pipeline
        // that arrives together is one interaction. EOF and read errors
        // `break` above, so they never reach here.
        activity.touch();
        // Between batches, before the activity timestamp is refreshed: if this
        // client was idle for long enough, reclaim an oversized private buffer
        // now. No read is in flight, so rebuilding `parse_buf` is safe.
        //
        // Only buffers past the resize threshold can be reclaimed, so the
        // clock is read only for those; an ordinary client — whose buffer is
        // the small initial one — pays nothing. This keeps `SET`/`GET` at the
        // floor from a `clock_gettime` on every read.
        if private_query_buffer
            && parse_buf.capacity() > resp::parse::QUERY_BUFFER_RESIZE_THRESHOLD
            && parse_buf.capacity().saturating_sub(parse_buf.len())
                > resp::parse::QUERY_BUFFER_MIN_SPARE_FOR_RESIZE
        {
            let resized = resp::parse::resize_private_query_buffer_after(
                &mut parse_buf,
                parse_start,
                &mut private_query_buffer,
                last_query_buffer_activity.elapsed(),
                query_buffer_idle_resize_after,
                query_buffer_peak,
                progress.minimum_capacity(),
            );
            if resized {
                parse_start = 0;
            }
            query_buffer_peak = parse_buf
                .len()
                .saturating_sub(parse_start)
                .max(progress.minimum_capacity());
        }
        if was_private_at_read {
            last_query_buffer_activity = Instant::now();
        }
        crate::stats::TOTAL_NET_INPUT_BYTES
            .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        crate::stats::record_read();
        activity.note_read(n);

        query_buffer_peak = query_buffer_peak.max(parse_buf.len().saturating_sub(parse_start));
        query_buffer.update(
            parse_buf.len().saturating_sub(parse_start) + carried.len() - carried_from,
            parse_buf.capacity().saturating_sub(parse_buf.len()),
            private_query_buffer,
        );

        let mut parse_offset = parse_start;
        let commands_before = activity.commands_run();
        let mut connection_handoff: Option<ConnectionHandoff> = None;
        let mut quit_requested = false;
        // A `SHUTDOWN` that went ahead: the shutdowns that had failed before
        // it, and whether its reply is not wanted.
        let mut shutdown_wait: Option<(u64, bool)> = None;
        // Outside the parse loop: a park in one turn hands its delivery to
        // the re-dispatch on the next turn.
        let mut blocking_slot = crate::commands::blocking::BlockingSlot::default();
        // An `EXEC` that waited for scripts running beside others, for its
        // dispatch again (`exec_waits_for_scripts`).
        #[cfg(feature = "lua")]
        let mut exec_waits: Option<crate::tag_locks::ExecWaits> = None;
        // An `EXEC` that waited for values on disk its commands need, for its
        // dispatch again: whether they are back.
        let mut exec_read: Option<std::io::Result<crate::store::promote::Pins>> = None;
        // A script that runs alone sent back to wait for the scripts running
        // beside others: what it waits with, for its dispatch again
        // (`lua_vm_blocking::run_lua_vm_blocking`).
        #[cfg(feature = "lua")]
        let mut script_waits: Option<crate::lua_vm_blocking::ScriptWait> = None;
        // What is due before the next command (`output_limits::REDISPATCH`,
        // `WATCH`). REDISPATCH: the next turn dispatches the command of this
        // one again: a parked command resumed, or a write a pause sent back
        // to be held. It is the same command: not recorded, settled or begun
        // again. WATCH: the replies have room to be over an output limit,
        // and are looked at before each command (#893).
        let mut due =
            crate::output_limits::due_at_turn_start(&out_buf, pubsub.limits()) | argument_due;
        // Closed for its output buffer between two commands of this turn.
        let mut output_limit_closed = false;

        // What the client sent that no request can begin with, if it did.
        let mut protocol_error: Option<String> = None;
        // `cmd` borrows `parse_buf` for the whole parse round: what it holds is
        // known only from here, kept as the requests read move what is in it
        // (`resp::parse::Lengths`). What was handed over from `carried` is
        // offered a read's worth a turn: commands start only before
        // `lengths.presented`, which a request that crosses it completes past
        // — as one a read ends within did.
        let mut lengths = resp::parse::Lengths {
            len: parse_buf.len(),
            presented: parse_buf.len() - unpresented,
            queued: parse_buf.len() + carried.len() - carried_from,
            free: parse_buf.capacity().saturating_sub(parse_buf.len()),
        };
        let was_private_query_buffer = private_query_buffer;
        // Write the reply `$response` of a `GET` and the value it left, with the
        // replies before it: see `write_value`. Not one that is not wanted
        // (`CLIENT REPLY OFF`): the line goes with the reply it begins. Nor one
        // to a client held to an output limit, which counts all the replies to
        // what one read brought: that one is built, as any other command's.
        macro_rules! write_value_left {
            ($value:ident, $response:ident, $consumed:ident) => {
                if pubsub.limits().any_for(subscriptions.is_some()) {
                    crate::big_reply::build(&mut $response, &$value);
                } else if !reply_gate.drops_reply() {
                    out_buf.append(&mut $response);
                    let goes_on = Box::pin(write_value(
                        $value,
                        ValueReply {
                            stream: &stream,
                            write_guard: &write_guard,
                            out_buf: &mut out_buf,
                            limits: pubsub.limits(),
                            subscriptions: subscriptions.as_ref(),
                            watch: &peer_watch,
                            owed: carried.len() - carried_from + unpresented,
                            carried: &mut carried,
                            carried_from,
                            held_elsewhere: parse_buf.len() - (parse_offset + $consumed),
                            activity: &activity,
                            client_id,
                        },
                    ))
                    .await;
                    if !goes_on {
                        // Nothing can follow a reply cut short.
                        output_limit_closed = true;
                        break;
                    }
                }
            };
        }
        let first_offset = parse_offset;
        let mut asked_to = 0usize;
        while parse_offset < lengths.presented
            && {
                if parse_offset != first_offset && parse_offset >= asked_to {
                    asked_to = parse_offset
                        + crate::server::ask_for_keys(
                            &parse_buf[parse_offset..],
                            &store[selected_db],
                        );
                }
                true
            }
            && let Some((consumed, mut cmd)) = match if parse_buf.get(parse_offset) == Some(&b'*') {
                progress.next_resp_request(
                    &mut parse_buf,
                    parse_offset,
                    authenticated_user.is_some(),
                )
            } else {
                progress.next_inline_request(&mut parse_buf, parse_offset, &mut lengths)
            } {
                Ok(request) => request,
                Err(e) => {
                    protocol_error = Some(e);
                    None
                }
            }
        {
            private_query_buffer |= progress.take_private_query_buffer();
            if cmd.is_empty() {
                parse_offset += consumed;
                query_buffer.update(
                    lengths.queued.saturating_sub(parse_offset),
                    lengths.free,
                    private_query_buffer,
                );
                continue;
            }
            query_buffer.update(
                lengths.queued.saturating_sub(parse_offset + consumed),
                lengths.free,
                private_query_buffer,
            );
            // Re-read every command: CONFIG SET appendonly yes must take effect
            // on this connection, not only on ones accepted after the toggle.
            // Tokio's loop already loads AOF_ENABLED per command; this parameter
            // was the boot-time snapshot and left post-toggle writes unlogged.
            let aof_enabled = crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
            // The clients the commands before this one woke have looked, if
            // this one reads: it sees what they took (#42). A write does not
            // wait for them, and nor do the replies.
            if blocking_slot.settles_before(cmd[0])
                && let Some(settling) = blocking_slot.settle()
            {
                settling.await;
            }
            // ── QUIT ─────────────────────────────────────────────────────────
            // Reply +OK and close the connection. Handled in the connection
            // loop rather than the dispatch table because closing the socket
            // is a connection-level concern `execute_command` can't express.
            // See the matching comment in `src/server.rs` — QUIT was listed as
            // a special command in both allowlists but had no dispatch arm, so
            // it returned `-ERR unknown command` and left the socket open.
            //
            // Anything pipelined after QUIT is intentionally not executed —
            // the connection is closing, which is what Redis does too.
            //
            // The `len() == 4` gate keeps this off the hot path: it rejects
            // GET/SET/DEL in a single compare, before the byte-wise loop.
            if cmd[0].len() == 4 && ascii_eq_ignore_case(cmd[0], b"QUIT") {
                out_buf.extend_from_slice(b"+OK\r\n");
                parse_offset += consumed;
                quit_requested = true;
                break;
            }
            // For `CLIENT LIST`'s `cmd=` and `db=`, and `tot-cmds`. Not again
            // for a blocked command dispatched once more with what it waited
            // for: it is one command.
            if due == 0 {
                if !blocking_slot.resuming() {
                    activity.record(&cmd, selected_db);
                }
            } else {
                // The value that was read into a block of its own.
                if due & crate::output_limits::ARGUMENT != 0 {
                    use crate::output_limits::{ARGUMENT, GIVEN, REDISPATCH};
                    if due & GIVEN != 0 && due & REDISPATCH == 0 {
                        // That command is over: this is another.
                        due &= !(ARGUMENT | GIVEN);
                        argument = None;
                        argument_due = 0;
                    } else if let (Some(block), Some(value)) = (&argument, cmd.get_mut(2)) {
                        *value = block;
                        blocking_slot.give_argument(block.clone());
                        due |= GIVEN;
                    }
                }
                // `client-output-buffer-limit` after each reply: see the
                // matching arm in `src/server.rs` (#893), which settles a
                // dropped reply first.
                if due & crate::output_limits::REDISPATCH == 0 {
                    reply_gate.settle(&mut out_buf);
                }
                if due & crate::output_limits::WATCH != 0
                    && reply_limit.closes_after_reply(
                        pubsub.limits(),
                        subscriptions.is_some(),
                        out_buf.len(),
                        client_id,
                    )
                {
                    output_limit_closed = true;
                    break;
                }
                if due & crate::output_limits::REDISPATCH == 0 && !blocking_slot.resuming() {
                    activity.record(&cmd, selected_db);
                }
            }
            crate::aof::note_logged_command(&cmd, &mut aof_wait, &mut aof_refused_from);
            // The command before this one is over: its reply is settled, and
            // what it left to tell tracking clients follows it.
            if due & crate::output_limits::REDISPATCH != 0 {
                due &= !crate::output_limits::REDISPATCH;
                // A `CLIENT REPLY SKIP` before it is for the dispatch that
                // replies, not used up by the one that did not.
                reply_gate.again(&out_buf);
            } else {
                reply_gate.settle(&mut out_buf);
                crate::tracking::after_command(
                    &tracking_table,
                    &client_registry,
                    client_id,
                    &activity,
                    &mut out_buf,
                );
                reply_gate.begin(&cmd, &mut out_buf);
            }
            // ── ACL changes reach connections that are already open ──────────────
            // One relaxed load per command when nothing has changed.
            if crate::acl::ACL_EPOCH.load(std::sync::atomic::Ordering::Relaxed) != acl_epoch_seen
                && !crate::acl::resync_connection(
                    &acl_store,
                    authenticated_user.as_deref(),
                    &mut acl_epoch_seen,
                    &mut restricted.key,
                    &mut restricted.cmd,
                )
            {
                // The user this connection authenticated as has been deleted.
                quit_requested = true;
                break;
            }
            // ── CLIENT PAUSE enforcement (async-safe) ────────────────────────────
            // Must be done here, not in execute_command, because std::thread::sleep
            // inside a tokio task blocks the worker thread and prevents UNPAUSE
            // from being processed on another connection.
            //
            // A client that goes while its command is held is let go, and the
            // command is not run: as in Redis, which goes on reading a client
            // a pause holds. A blocking pop run for it once the pause ended
            // would take an element for nobody (#384). Except the dispatch
            // that resumes a command that waited: that one runs, only to
            // leave the line it stood in and pass the turn on, and one whose
            // client has already gone is not held at all — it writes nothing.
            //
            // Boxed, and so polled out of line, for the reason given at
            // `PeerWatch::gone`.
            let _ran = if crate::pause::PAUSE_UNTIL_MS.load(std::sync::atomic::Ordering::Relaxed)
                != 0
                && !(blocking_slot.resuming() && (interrupted.gone || interrupted.role_changed))
            {
                // Held by a pause now, not by the scripts running beside others: what
                // a script sent back waited with holds back none of them meanwhile.
                #[cfg(feature = "lua")]
                if let Some(waits) = &script_waits {
                    waits.release();
                }
                let gated: std::pin::Pin<
                    Box<dyn std::future::Future<Output = Option<Option<crate::pause::Ran>>> + '_>,
                > = Box::pin(crate::pause::gate(
                    &cmd,
                    &tx.queue,
                    client_id,
                    blocking_slot.holds_count(),
                    || peer_watch.gone(),
                ));
                match gated.await {
                    // The gate may have kept a resume waiting after it was
                    // woken and looked at the socket — while the clients an
                    // ended pause let go went on — and the client may have
                    // gone meanwhile: it is looked at again, or the element
                    // would be popped for nobody.
                    Some(ran) if blocking_slot.resuming() && peer_has_gone(peer_watch.fd) => {
                        blocking_slot.make_gone();
                        interrupted.gone = true;
                        ran
                    }
                    Some(ran) => ran,
                    None if blocking_slot.resuming() => {
                        blocking_slot.make_gone();
                        interrupted.gone = true;
                        None
                    }
                    None => {
                        quit_requested = true;
                        break;
                    }
                }
            } else {
                None
            };
            // ══════════════════════════════════════════════════════════════
            // FAST PATH — zero heap allocations, zero string comparisons
            // for the common case: authenticated, no active transaction,
            // and the command doesn't need connection-level interception.
            //
            // This is what the inner loop looked like in v0.1.10.
            // ══════════════════════════════════════════════════════════════
            // Read for each command — one atomic load — and not once per
            // connection: `CONFIG SET slowlog-log-slower-than` has to reach the
            // connections that are already open, the one that issued it included.
            let slowlog_enabled = slowlog.threshold_us() < u64::MAX;
            // A RESP2 connection with subscriptions may run next to nothing:
            // that is decided on the slow path.
            let subscriber_only = subscriptions.is_some() && resp_version & RESP_VERSION == 2;
            if authenticated_user.is_some()
                && !tx.active
                && !subscriber_only
                && !needs_slow_path(cmd[0])
            {
                #[cfg(feature = "lua")]
                if crate::commands::lua_command_runs_long_sync_vm(cmd.as_slice()) {
                    // Made once for the connection and kept: it is two dozen shared
                    // handles, each counted up to copy and down to drop, and a script
                    // needs none of them copied to run on this thread. Made again if
                    // the connection has become another user, or flagged
                    // itself `CLIENT NO-TOUCH`, since (#566).
                    let user_now = authenticated_user.as_deref().unwrap_or("default");
                    if lua_env.as_ref().is_some_and(|env| {
                        env.authenticated_user != user_now
                            || env.no_touch
                                != (resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0)
                    }) {
                        lua_env = None;
                    }
                    let env = &*lua_env.get_or_insert_with(|| {
                        crate::lua_vm_blocking::ClientExecEnv::snapshot(
                            &store,
                            &lastsave,
                            crate::lua_vm_blocking::AofBridge::Tokio(aof_tx.clone()),
                            &config,
                            &started_at,
                            &index_store,
                            &dict_store,
                            &wait_table,
                            &ts_index,
                            &pubsub,
                            &hub_tx,
                            &repl_state,
                            &watch_registry,
                            &client_registry,
                            &acl_store,
                            &acl_log,
                            &slowlog,
                            &latency,
                            &compaction_tx,
                            &cluster_state,
                            &monitor_registry,
                            &tracking_table,
                            &peer_addr,
                            client_id,
                            resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0,
                            authenticated_user.as_deref().unwrap_or("default"),
                        )
                    });
                    let (response, elapsed_us) = crate::lua_vm_blocking::run_lua_vm_blocking(
                        cmd.as_slice(),
                        &mut selected_db,
                        env,
                        aof_enabled,
                        resp_version & RESP_VERSION,
                        &mut script_waits,
                    )
                    .await;
                    // Sent back to wait for the scripts running beside others: asleep,
                    // as an `EXEC` (`exec_waits_for_scripts`); dispatched again after.
                    #[cfg(feature = "lua")]
                    if crate::lua_vm_blocking::waits_for_scripts_beside(&response) {
                        let waits = script_waits
                            .take()
                            .expect("a script sent back holds what it waits with");
                        if std::mem::take(&mut aof_wait) {
                            crate::aof::written(&aof_tx).await;
                        }
                        let limit = crate::server::HardLimit::new(
                            pubsub.limits(),
                            subscriptions.is_some(),
                            out_buf.len() + carried.len() - carried_from + unpresented,
                            client_id,
                        );
                        match Box::pin(script_waits_for(
                            waits,
                            Asleep {
                                stream: &stream,
                                write_guard: &write_guard,
                                out_buf: &mut out_buf,
                                subscriptions: subscriptions.as_ref(),
                                watch: &peer_watch,
                                carried: &mut carried,
                                carried_from,
                                held_elsewhere: parse_buf.len() - (parse_offset + consumed),
                                activity: &activity,
                                limit,
                            },
                        ))
                        .await
                        {
                            Some(waits) => {
                                script_waits = Some(waits);
                                due |= crate::output_limits::REDISPATCH;
                                continue;
                            }
                            None => {
                                quit_requested = true;
                                break;
                            }
                        }
                    }
                    // A script that got past a `CLIENT PAUSE` before it was
                    // set, and did not run (`pause::HELD_IN_GATE`): read
                    // again, and held by the pause check.
                    if crate::pause::is_held(&response) {
                        due |= crate::output_limits::REDISPATCH;
                        continue;
                    }
                    if slowlog_enabled && elapsed_us >= slowlog.threshold_us() {
                        let client_name = client_registry
                            .get(client_id)
                            .map(|info| info.name.clone())
                            .unwrap_or_default();
                        slowlog.record(&cmd, elapsed_us, &peer_addr, client_name);
                    }
                    if let Some(home) = scripts.ran(&cmd, elapsed_us, &activity) {
                        move_to = Some(home);
                    }
                    crate::output_limits::append_reply(
                        &mut out_buf,
                        &response,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }

                if !slowlog_enabled {
                    let mut response = commands::execute_command(Ctx {
                        cmd,
                        store: &store,
                        lastsave: &lastsave,
                        selected_db: &mut selected_db,
                        aof_tx: &aof_tx,
                        aof_enabled,
                        config: &config,
                        started_at: &started_at,
                        index_store: &index_store,
                        dict_store: &dict_store,
                        wait_table: &wait_table,
                        ts_index: &ts_index,
                        pubsub: &pubsub,
                        hub_tx: &hub_tx,
                        repl_state: &repl_state,
                        watch_registry: watch_registry.as_ref(),
                        client_id,
                        client_registry: &client_registry,
                        resp: resp_version,
                        acl_store: &acl_store,
                        acl_log: &acl_log,
                        slowlog: &slowlog,
                        latency: &latency,
                        compaction_tx: &compaction_tx,
                        cluster: &cluster_state,
                        bypass_cluster_check: false,
                        apply_replication: false,
                        skip_write_side_effects: false,
                        peer_addr: &peer_addr,
                        peer_ipv6,
                        monitor_registry: &monitor_registry,
                        authenticated_user: authenticated_user.as_deref().unwrap_or("default"),
                        tracking_table: &tracking_table,
                        blocking: Some(blocking_slot.prime()),
                    });
                    if let Some(mut wait) = blocking_slot.take_parked() {
                        // Before its reply: what its client is told of what it did
                        // before it parked, or stopped to be run again.
                        crate::tracking::put_what_came_before(&mut out_buf);
                        if crate::aof::take_wait(&mut aof_wait, &mut aof_refused_from) {
                            crate::aof::written(&aof_tx).await;
                        }
                        debug_assert!(early.is_none(), "a read in flight while a command parks");
                        // Long work the command left for a thread of its own (#762):
                        // waited for, while this thread serves the others. Not
                        // asleep with the client watched: a client that has shut
                        // its side for writing, having sent all it had, is owed
                        // the replies, as when the command ran here; a killed or
                        // reset one is found when the reply is written.
                        if let Some(value) = wait.take_value() {
                            write_value_left!(value, response, consumed);
                        } else if let Some(offload) = wait.take_offload() {
                            let env = offload.runs_again().then(|| client_env!());
                            // Boxed, as the park below is: cold.
                            let reply = Box::pin(offloaded(
                                offload,
                                env,
                                (selected_db, aof_enabled, resp_version),
                                std::mem::take(&mut response),
                            ))
                            .await;
                            // Run again where a `CLIENT PAUSE` set meanwhile sent it
                            // back: read again, and held by the pause check.
                            if crate::pause::is_held(&reply) {
                                due |= crate::output_limits::REDISPATCH;
                                continue;
                            }
                            response = reply;
                        } else {
                            let limit = crate::server::HardLimit::new(
                                pubsub.limits(),
                                subscriptions.is_some(),
                                out_buf.len() + carried.len() - carried_from + unpresented,
                                client_id,
                            );
                            // Boxed, and so polled out of line: the wait is cold, and the
                            // connection's own future stays the size it is without it.
                            match Box::pin(park_blocking_uring(
                                wait,
                                &mut blocking_slot,
                                &stream,
                                &write_guard,
                                &mut out_buf,
                                subscriptions.as_ref(),
                                (&client_registry, client_id),
                                &mut interrupted,
                                &peer_watch,
                                &repl_state,
                                &mut carried,
                                carried_from,
                                parse_buf.len() - (parse_offset + consumed),
                                &activity,
                                limit,
                            ))
                            .await
                            {
                                // `parse_offset` deliberately not advanced: the same
                                // command is re-dispatched, now carrying the delivery.
                                Ok(()) => {
                                    due |= crate::output_limits::REDISPATCH;
                                    continue;
                                }
                                Err(reply) => response = reply,
                            }
                        }
                    }

                    if interrupted.unblocked_with_error {
                        interrupted.unblocked_with_error = false;
                        response = crate::commands::blocking::UNBLOCKED.to_vec();
                    }
                    if interrupted.gone {
                        // It has left the line; there is nobody to reply to.
                        quit_requested = true;
                        break;
                    }
                    if std::mem::take(&mut interrupted.role_changed) {
                        // This node became a replica: told so, and closed.
                        out_buf.extend_from_slice(crate::commands::blocking::ROLE_CHANGED);
                        quit_requested = true;
                        break;
                    }
                    crate::output_limits::append_reply(
                        &mut out_buf,
                        &response,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }
                let mut waited_from: Option<(u64, u64)> = None;
                let mut response = commands::execute_command(Ctx {
                    cmd,
                    store: &store,
                    lastsave: &lastsave,
                    selected_db: &mut selected_db,
                    aof_tx: &aof_tx,
                    aof_enabled,
                    config: &config,
                    started_at: &started_at,
                    index_store: &index_store,
                    dict_store: &dict_store,
                    wait_table: &wait_table,
                    ts_index: &ts_index,
                    pubsub: &pubsub,
                    hub_tx: &hub_tx,
                    repl_state: &repl_state,
                    watch_registry: watch_registry.as_ref(),
                    client_id,
                    client_registry: &client_registry,
                    resp: resp_version,
                    acl_store: &acl_store,
                    acl_log: &acl_log,
                    slowlog: &slowlog,
                    latency: &latency,
                    compaction_tx: &compaction_tx,
                    cluster: &cluster_state,
                    bypass_cluster_check: false,
                    apply_replication: false,
                    skip_write_side_effects: false,
                    peer_addr: &peer_addr,
                    peer_ipv6,
                    monitor_registry: &monitor_registry,
                    authenticated_user: authenticated_user.as_deref().unwrap_or("default"),
                    tracking_table: &tracking_table,
                    blocking: Some(blocking_slot.prime()),
                });
                if let Some(mut wait) = blocking_slot.take_parked() {
                    // Before its reply: what its client is told of what it did
                    // before it parked, or stopped to be run again.
                    crate::tracking::put_what_came_before(&mut out_buf);
                    // What it took here, read before anything is awaited: another
                    // connection's command has its own time put there meanwhile.
                    let ran = if wait.runs_again() {
                        0
                    } else {
                        crate::cmdstats::last_command_us()
                    };
                    waited_from = Some((ran, now_us()));
                    if crate::aof::take_wait(&mut aof_wait, &mut aof_refused_from) {
                        crate::aof::written(&aof_tx).await;
                    }
                    debug_assert!(early.is_none(), "a read in flight while a command parks");
                    // Long work the command left for a thread of its own (#762):
                    // waited for, while this thread serves the others. Not
                    // asleep with the client watched: a client that has shut
                    // its side for writing, having sent all it had, is owed
                    // the replies, as when the command ran here; a killed or
                    // reset one is found when the reply is written.
                    if let Some(value) = wait.take_value() {
                        write_value_left!(value, response, consumed);
                        // The command's time, without its client's to read the reply.
                        waited_from = Some((ran, now_us()));
                    } else if let Some(offload) = wait.take_offload() {
                        let env = offload.runs_again().then(|| client_env!());
                        // Boxed, as the park below is: cold.
                        let reply = Box::pin(offloaded(
                            offload,
                            env,
                            (selected_db, aof_enabled, resp_version),
                            std::mem::take(&mut response),
                        ))
                        .await;
                        // Run again where a `CLIENT PAUSE` set meanwhile sent it
                        // back: read again, and held by the pause check.
                        if crate::pause::is_held(&reply) {
                            due |= crate::output_limits::REDISPATCH;
                            continue;
                        }
                        response = reply;
                    } else {
                        let limit = crate::server::HardLimit::new(
                            pubsub.limits(),
                            subscriptions.is_some(),
                            out_buf.len() + carried.len() - carried_from + unpresented,
                            client_id,
                        );
                        // Boxed, and so polled out of line: the wait is cold, and the
                        // connection's own future stays the size it is without it.
                        match Box::pin(park_blocking_uring(
                            wait,
                            &mut blocking_slot,
                            &stream,
                            &write_guard,
                            &mut out_buf,
                            subscriptions.as_ref(),
                            (&client_registry, client_id),
                            &mut interrupted,
                            &peer_watch,
                            &repl_state,
                            &mut carried,
                            carried_from,
                            parse_buf.len() - (parse_offset + consumed),
                            &activity,
                            limit,
                        ))
                        .await
                        {
                            // See the note at the non-slowlog site above.
                            Ok(()) => {
                                due |= crate::output_limits::REDISPATCH;
                                continue;
                            }
                            Err(reply) => response = reply,
                        }
                    }
                }

                if interrupted.unblocked_with_error {
                    interrupted.unblocked_with_error = false;
                    response = crate::commands::blocking::UNBLOCKED.to_vec();
                }
                if interrupted.gone {
                    // It has left the line; there is nobody to reply to.
                    quit_requested = true;
                    break;
                }
                if std::mem::take(&mut interrupted.role_changed) {
                    // This node became a replica: told so, and closed.
                    out_buf.extend_from_slice(crate::commands::blocking::ROLE_CHANGED);
                    quit_requested = true;
                    break;
                }
                // What the handler measured, and for a command that waited
                // (`BLPOP`) the wait as well: the clock is not read again
                // around every command for this.
                let elapsed_us = match waited_from {
                    None => crate::cmdstats::last_command_us(),
                    Some((ran, from)) => ran + now_us().saturating_sub(from),
                };

                if elapsed_us >= slowlog.threshold_us() {
                    let client_name = client_registry
                        .get(client_id)
                        .map(|info| info.name.clone())
                        .unwrap_or_default();
                    // The command is still where it was read: it is read
                    // again for the log, now that it has turned out slow,
                    // where every command used to be copied in case it did.
                    if let Ok(Some((_, mut slow_cmd))) =
                        resp::parse::next_request(&mut parse_buf, parse_offset)
                    {
                        if let (Some(block), Some(value)) = (&argument, slow_cmd.get_mut(2))
                            && due & crate::output_limits::GIVEN != 0
                        {
                            *value = block;
                        }
                        slowlog.record(&slow_cmd, elapsed_us, &peer_addr, client_name);
                    }
                }
                crate::output_limits::append_reply(
                    &mut out_buf,
                    &response,
                    &mut due,
                    pubsub.limits(),
                );
                parse_offset += consumed;
                continue;
            }

            // ══════════════════════════════════════════════════════════════
            // SLOW PATH — only reached for auth, transactions, subscribe,
            // psync, or when not yet authenticated. Allocates cmd_name.
            // ══════════════════════════════════════════════════════════════
            let cmd_name = String::from_utf8_lossy(cmd[0]).to_ascii_uppercase();

            // ── Auth gate ─────────────────────────────────────────────────
            if authenticated_user.is_none()
                && !matches!(cmd_name.as_str(), "AUTH" | "QUIT" | "HELLO" | "RESET")
            {
                // As in Redis, nothing goes to the ACL log: no user was
                // refused anything.
                out_buf.extend_from_slice(b"-NOAUTH Authentication required.\r\n");
                parse_offset += consumed;
                continue;
            }

            // ── Permission check: the command, its keys, its channels ─────
            if let Some(ref username) = authenticated_user {
                let denied = acl_store
                    .read()
                    .get(username.as_str())
                    .and_then(|user| crate::acl::check_permission(user, &cmd_name, &cmd).err());
                if let Some(denied) = denied {
                    // As in Redis, a command there is no such command as, or
                    // with the wrong number of arguments, is refused for that
                    // before the user's rules are looked at.
                    let refusal = if !commands::server::is_command(&cmd_name) {
                        commands::handler::unknown_command(&cmd)
                    } else if let Some(wrong) = commands::arity::check(&cmd_name, &cmd) {
                        wrong
                    } else if tx.active && commands::transaction::not_allowed_in_multi(&cmd_name) {
                        crate::resp::write::resp_error(commands::transaction::NOT_IN_MULTI)
                    } else {
                        let _context = tx.active.then(|| crate::acl::log_context("multi"));
                        acl_log.record(
                            denied.reason(),
                            denied.object(),
                            username,
                            &crate::acl::log_client_info(&client_registry, client_id, &peer_addr),
                        );
                        format!("-{}\r\n", denied.message(username)).into_bytes()
                    };
                    // Refused inside MULTI, it is not queued, and EXEC runs nothing, as
                    // for a command refused for any other reason (#159). A refused
                    // EXEC discards the transaction, as in Redis.
                    let reply = commands::transaction::reject(
                        &mut tx,
                        &cmd,
                        watch_registry.as_ref(),
                        &dirty_flag,
                        commands::transaction::Monitored {
                            registry: &monitor_registry,
                            db: selected_db,
                            peer_addr: &peer_addr,
                        },
                        refusal,
                    );
                    if cmd_name == "EXEC" {
                        crate::cluster::routing::transaction_ended(
                            &cluster_state,
                            &client_registry,
                            client_id,
                        );
                    }
                    crate::output_limits::append_reply(
                        &mut out_buf,
                        &reply,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }
            }

            // ── Subscriptions ─────────────────────────────────────────────
            // A subscribed connection stays in this loop, with a task of its
            // own writing its messages. Under RESP3 that is all there is to
            // it; under RESP2 it may run nothing but the commands below while
            // it has subscriptions. Mirrors the tokio loop in server.rs: inside
            // MULTI they are queued, and EXEC runs them (#23).
            if crate::pubsub::is_subscription_command(cmd_name.as_str()) && !tx.active {
                if let Some(refusal) = crate::pubsub::shard_subscribe_refusal(
                    cmd_name.as_str(),
                    &cmd,
                    &cluster_state,
                    peer_ipv6,
                ) {
                    crate::output_limits::append_reply(
                        &mut out_buf,
                        &refusal,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }
                let subs = subscriptions.get_or_insert_with(|| {
                    open_subscriptions(&pubsub, &client_registry, client_id, &stream, &write_guard)
                });
                let reply = subs.handle(&cmd, resp_version & RESP_VERSION);
                crate::output_limits::append_reply(&mut out_buf, &reply, &mut due, pubsub.limits());
                if subs.total() == 0 {
                    subscriptions = None;
                }
                parse_offset += consumed;
                continue;
            }
            if resp_version & RESP_VERSION == 2
                && subscriptions.is_some()
                && let Some(reply) = crate::pubsub::resp2_subscriber_reply(cmd_name.as_str(), &cmd)
            {
                crate::output_limits::append_reply(&mut out_buf, &reply, &mut due, pubsub.limits());
                parse_offset += consumed;
                continue;
            }

            // ── Connection handoffs (break parse loop so `parse_buf` can be drained) ──
            // A replica whose dataset may already be this master's is first
            // offered the fingerprint (see `replication::digest`), and the
            // connection stays a client until it asks again; so is one of a
            // master that lost its dataset (`ReplState::psync_offer`).
            // A replica does not take replicas of its own (#144).
            // Inside MULTI they are refused, as in Redis (`queue_refusal`), and
            // the transaction with them: they do not hand the connection over.
            if (cmd_name == "PSYNC" || cmd_name == "SYNC")
                && !tx.active
                && let Some(why) = repl_state.takes_no_replica(&cluster_state)
            {
                out_buf.extend_from_slice(&crate::resp::write::resp_error(why));
                parse_offset += consumed;
                continue;
            }
            if cmd_name == "PSYNC"
                && !tx.active
                && let Some(offer) = repl_state.psync_offer(
                    &cluster_state,
                    &client_registry,
                    client_id,
                    &cmd,
                    &store,
                )
            {
                crate::output_limits::append_reply(&mut out_buf, &offer, &mut due, pubsub.limits());
                parse_offset += consumed;
                continue;
            }
            if (cmd_name == "PSYNC" || cmd_name == "SYNC") && !tx.active {
                parse_offset += consumed;
                connection_handoff = Some(ConnectionHandoff::Replica {
                    legacy_sync: cmd_name == "SYNC",
                    psync: crate::replication::PsyncRequest::parse(&cmd),
                });
                break;
            }
            // Inside MULTI it is queued, as in Redis, and refused when EXEC
            // runs it (#550).
            if cmd_name == "MONITOR" && !tx.active {
                if monitoring.is_none() {
                    monitoring = Some(start_monitoring(
                        &monitor_registry,
                        &client_registry,
                        client_id,
                        &pubsub,
                        &stream,
                        &write_guard,
                    ));
                    client_registry.update(client_id, |info| info.flags = "O".to_string());
                }
                out_buf.extend_from_slice(b"+OK\r\n");
                parse_offset += consumed;
                continue;
            }

            // A transaction's own commands with the wrong number of
            // arguments are refused before they do anything, as in Redis;
            // and, like any command refused inside MULTI, they take the
            // transaction with them. An EXEC refused so ends it (#550).
            if matches!(
                cmd_name.as_str(),
                "MULTI" | "EXEC" | "DISCARD" | "WATCH" | "UNWATCH" | "RESET"
            ) && let Some(wrong) = commands::arity::check(&cmd_name, &cmd)
            {
                let reply = commands::transaction::reject(
                    &mut tx,
                    &cmd,
                    watch_registry.as_ref(),
                    &dirty_flag,
                    commands::transaction::Monitored {
                        registry: &monitor_registry,
                        db: selected_db,
                        peer_addr: &peer_addr,
                    },
                    wrong,
                );
                if cmd_name == "EXEC" {
                    crate::cluster::routing::transaction_ended(
                        &cluster_state,
                        &client_registry,
                        client_id,
                    );
                }
                crate::output_limits::append_reply(&mut out_buf, &reply, &mut due, pubsub.limits());
                parse_offset += consumed;
                continue;
            }

            // `MULTI` or `EXEC`, as the client wrote it: for MONITOR, below.
            let transaction_word: Option<Vec<u8>> =
                matches!(cmd_name.as_str(), "MULTI" | "EXEC").then(|| cmd[0].to_vec());

            // ── Transaction + Auth commands ───────────────────────────────
            // Queued, inside MULTI: counted when EXEC runs them.
            let queued_here =
                tx.active && matches!(cmd_name.as_str(), "UNWATCH" | "AUTH" | "WAIT" | "WAITAOF");
            // For `INFO commandstats`: the time of the command, less the
            // time a `WAIT` or `WAITAOF` spent blocked (`waited_for`), as
            // Redis counts the work of the call and not the wait of a
            // blocked client.
            let started = Instant::now();
            let mut waited_for = std::time::Duration::ZERO;
            let mut response = match cmd_name.as_str() {
                "MULTI" => {
                    if tx.active {
                        b"-ERR MULTI calls can not be nested\r\n".to_vec()
                    } else {
                        tx.active = true;
                        b"+OK\r\n".to_vec()
                    }
                }

                "DISCARD" => {
                    if !tx.active {
                        b"-ERR DISCARD without MULTI\r\n".to_vec()
                    } else {
                        watch_registry.as_ref().unwatch_all(
                            &tx.watched_keys
                                .iter()
                                .map(|_| Arc::clone(&dirty_flag))
                                .collect::<Vec<_>>(),
                        );
                        tx.reset();
                        dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                        b"+OK\r\n".to_vec()
                    }
                }

                "WATCH" => {
                    if tx.active {
                        b"-ERR WATCH inside MULTI is not allowed\r\n".to_vec()
                    } else if cmd.len() < 2 {
                        b"-ERR wrong number of arguments for 'watch' command\r\n".to_vec()
                    } else {
                        for key in &cmd[1..] {
                            // A key that has already expired is deleted, on
                            // a master, and watched as the absent key it is.
                            // A replica keeps it until its master's `DEL`
                            // comes: it is watched as expired (Redis's
                            // `watchedKey.expired`), and that `DEL` is no
                            // change (#666).
                            let expired =
                                commands::helpers::lazy_expire_key(&store, selected_db, key)
                                    && crate::watch::presence(&store, selected_db, key)
                                        == crate::watch::Presence::Expired;
                            tx.watch_key(selected_db, key, expired);
                            watch_registry.as_ref().watch(
                                selected_db,
                                key,
                                Arc::clone(&dirty_flag),
                                expired,
                            );
                        }
                        b"+OK\r\n".to_vec()
                    }
                }

                // Inside MULTI it is queued, as in Redis: run there, it
                // dropped the watches, and EXEC ran after a watched key
                // had changed (#550).
                "UNWATCH" if !tx.active => {
                    watch_registry.as_ref().unwatch_all(
                        &tx.watched_keys
                            .iter()
                            .map(|_| Arc::clone(&dirty_flag))
                            .collect::<Vec<_>>(),
                    );
                    tx.unwatch_keys();
                    dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                    b"+OK\r\n".to_vec()
                }

                // RESET: the connection as it was when it was opened. The
                // transaction and the watches are dropped, subscriptions and
                // tracking ended, the database is 0, the protocol RESP2, the
                // name gone — and the user is `default` again, if `default`
                // needs no password, or nobody.
                "RESET" => {
                    watch_registry.as_ref().unwatch_all(
                        &tx.watched_keys
                            .iter()
                            .map(|_| Arc::clone(&dirty_flag))
                            .collect::<Vec<_>>(),
                    );
                    tx.reset();
                    dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                    selected_db = 0;
                    resp_version = 2;
                    subscriptions = None;
                    if client_registry
                        .get(client_id)
                        .map(|i| i.tracking)
                        .unwrap_or(false)
                    {
                        tracking_table.disable_tracking();
                    }
                    tracking_table.unregister_client(client_id);
                    monitoring = None;
                    // `HIMPORT` fieldsets are the connection's state (#566).
                    crate::commands::hash_import::forget_client(client_id);
                    client_registry.update(client_id, |info| {
                        info.no_evict = false;
                        info.no_touch = false;
                        info.resp = 2;
                        info.name = String::new();
                        info.tracking = false;
                        info.tracking_bcast = false;
                        info.tracking_optin = false;
                        info.tracking_optout = false;
                        info.tracking_noloop = false;
                        info.tracking_caching_next = None;
                        info.tracking_prefixes.clear();
                        info.tracking_redirect = None;
                        info.tracking_redirect_broken = false;
                        info.asking = false;
                        info.flags = "N".to_string();
                        info.user = "default".to_string();
                    });
                    authenticated_user = if crate::acl::default_user_is_open(&acl_store) {
                        if let Some(user) = acl_store.read().get("default") {
                            crate::acl::track_restriction_counters(
                                user,
                                &mut restricted.key,
                                &mut restricted.cmd,
                            );
                        }
                        Some("default".to_string())
                    } else {
                        crate::acl::clear_restriction_counters(
                            &mut restricted.key,
                            &mut restricted.cmd,
                        );
                        None
                    };
                    b"+RESET\r\n".to_vec()
                }

                "EXEC" => {
                    // What it held while it waited for scripts, if it did:
                    // held until it has run, or let go of if it does not.
                    #[cfg(feature = "lua")]
                    let waited = exec_waits.take();
                    // Whether it waited for its values on disk already: not
                    // twice. One that waited for scripts did so before.
                    let mut read_back = exec_read.take();
                    #[cfg(feature = "lua")]
                    let waited_before = waited.is_some();
                    #[cfg(not(feature = "lua"))]
                    let waited_before = false;
                    // One watching transaction at a time, from its check to
                    // its last command. See `WATCHED_EXEC`.
                    let _one_at_a_time = if tx.active && !tx.watched_keys.is_empty() {
                        Some(commands::transaction::WATCHED_EXEC.lock().await)
                    } else {
                        None
                    };
                    // A watched key whose time ran out while it was watched
                    // has been modified, whether or not anything has got
                    // round to removing it. Removing it now says so.
                    for (db, key) in &tx.watched_keys {
                        commands::helpers::lazy_expire_key(&store, *db, key);
                    }
                    // When it was routed, for the check inside its gates.
                    let mut routed = crate::cluster::routing::Routed::default();
                    let refusal = if !tx.active {
                        None
                    } else if let Some(busy) =
                        commands::transaction::exec_refusal(&cmd, &tx.queue, &repl_state)
                    {
                        // Before anything else, as for any command: a
                        // script has the server.
                        Some(busy)
                    } else if tx.aborted {
                        Some(
                            b"-EXECABORT Transaction discarded because of previous errors.\r\n"
                                .to_vec(),
                        )
                    } else {
                        crate::cluster::routing::exec_refusal(
                            &crate::cluster::routing::Caller {
                                cluster: &cluster_state,
                                registry: &client_registry,
                                client_id,
                                store: &store,
                                db: selected_db,
                                ipv6: peer_ipv6,
                            },
                            &tx.queue,
                            &mut routed,
                        )
                        // A value it needs could not be read: none of it runs.
                        .or_else(|| match &read_back {
                            Some(Err(e)) => Some(commands::handler::disk_error(e)),
                            _ => None,
                        })
                    };
                    if !tx.active {
                        b"-ERR EXEC without MULTI\r\n".to_vec()
                    } else if let Some(refusal) = refusal {
                        // Nothing runs: the transaction is discarded whole.
                        watch_registry.as_ref().unwatch_all(
                            &tx.watched_keys
                                .iter()
                                .map(|_| Arc::clone(&dirty_flag))
                                .collect::<Vec<_>>(),
                        );
                        tx.reset();
                        dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                        refusal
                    } else if !waited_before
                        // One whose watch has failed runs nothing.
                        && !dirty_flag.load(std::sync::atomic::Ordering::Acquire)
                        && crate::store::promote::on()
                        && let Some(reads) = commands::transaction::first(
                            &store,
                            selected_db,
                            &tx.queue,
                            &mut read_back,
                            &activity,
                            &repl_state,
                        )
                    {
                        // Its values on disk are read back, or room comes at
                        // `maxmemory` as others go there, while it holds
                        // nothing, its connection asleep, and it is dispatched
                        // again, whole: as one that waits for scripts, below.
                        drop(_one_at_a_time);
                        if std::mem::take(&mut aof_wait) {
                            crate::aof::written(&aof_tx).await;
                        }
                        let limit = crate::server::HardLimit::new(
                            pubsub.limits(),
                            subscriptions.is_some(),
                            out_buf.len() + carried.len() - carried_from + unpresented,
                            client_id,
                        );
                        match Box::pin(asleep_until(
                            reads.done(),
                            true,
                            Asleep {
                                stream: &stream,
                                write_guard: &write_guard,
                                out_buf: &mut out_buf,
                                subscriptions: subscriptions.as_ref(),
                                watch: &peer_watch,
                                carried: &mut carried,
                                carried_from,
                                held_elsewhere: parse_buf.len() - (parse_offset + consumed),
                                activity: &activity,
                                limit,
                            },
                        ))
                        .await
                        {
                            Some(done) => {
                                exec_read = Some(done);
                                due |= crate::output_limits::REDISPATCH;
                                continue;
                            }
                            None => {
                                quit_requested = true;
                                break;
                            }
                        }
                    } else {
                        // From the check of the watched keys to the last queued
                        // command, the transaction is alone: no other command —
                        // read or write — runs in between. See `command_gate`.
                        // A queued WAIT counts the replicas that have what was
                        // written before this EXEC: each one's target taken after
                        // a hub barrier, as WAIT takes it outside a transaction.
                        // Taken here, before the gates: nothing waits inside them.
                        let wait_targets = if commands::transaction::queues_wait(&tx.queue)
                            && repl_state
                                .connected_replicas
                                .load(std::sync::atomic::Ordering::Relaxed)
                                > 0
                        {
                            let (barrier_tx, barrier_rx) = tokio::sync::oneshot::channel();
                            if hub_tx
                                .send(crate::replication::HubMsg::Barrier(barrier_tx))
                                .is_ok()
                            {
                                let _ = barrier_rx.await;
                            }
                            Some(repl_state.wait_targets())
                        } else {
                            None
                        };
                        // The test hook that holds a write up before its gates
                        // (`pause::test_stall_before_the_gate`).
                        #[cfg(debug_assertions)]
                        for queued in &tx.queue {
                            let queued: Vec<&[u8]> = queued.iter().map(Vec::as_slice).collect();
                            crate::pause::test_stall_before_the_gate(&queued);
                        }
                        #[cfg(not(feature = "lua"))]
                        let _alone = crate::command_gate::enter_alone();
                        // A script running beside others holds the gate for
                        // as long as it runs. Waited for here, the slots of
                        // the gate taken already would hold every thread
                        // they belong to: the connection waits for it
                        // asleep instead, and the `EXEC` is dispatched
                        // again, whole (#882).
                        #[cfg(feature = "lua")]
                        let (_alone, _waited) = match crate::tag_locks::exec_alone(waited) {
                            Ok(taken) => taken,
                            Err(waits) => {
                                // Not held while it waits: another
                                // connection's replies before its own watching
                                // `EXEC` would wait with it. The dispatch
                                // again takes it again; the watches are
                                // checked inside the gates.
                                drop(_one_at_a_time);
                                if std::mem::take(&mut aof_wait) {
                                    crate::aof::written(&aof_tx).await;
                                }
                                let limit = crate::server::HardLimit::new(
                                    pubsub.limits(),
                                    subscriptions.is_some(),
                                    out_buf.len() + carried.len() - carried_from + unpresented,
                                    client_id,
                                );
                                match Box::pin(exec_waits_for_scripts(
                                    waits,
                                    Asleep {
                                        stream: &stream,
                                        write_guard: &write_guard,
                                        out_buf: &mut out_buf,
                                        subscriptions: subscriptions.as_ref(),
                                        watch: &peer_watch,
                                        carried: &mut carried,
                                        carried_from,
                                        held_elsewhere: parse_buf.len() - (parse_offset + consumed),
                                        activity: &activity,
                                        limit,
                                    },
                                ))
                                .await
                                {
                                    Some(waits) => {
                                        exec_waits = Some(waits);
                                        // Held on, over this wait too.
                                        exec_read = read_back;
                                        due |= crate::output_limits::REDISPATCH;
                                        continue;
                                    }
                                    None => {
                                        // Gone: nothing runs, and nobody
                                        // is there to answer.
                                        quit_requested = true;
                                        break;
                                    }
                                }
                            }
                        };
                        // And as one write: a snapshot, a backup or a full sync cuts
                        // before it or after it, never between two of its commands
                        // (#148). The writes it runs are inside this one.
                        let _whole = crate::write_gate::enter();
                        // A `CLIENT PAUSE` set since it passed the pause
                        // check: out of the gates, read again, and held by
                        // that check, the transaction as it was (#629). See
                        // `pause::pause_clients`.
                        if crate::pause::writes_must_check(routed.at())
                            && crate::pause::exec_held_in_gate(&tx.queue)
                        {
                            due |= crate::output_limits::REDISPATCH;
                            continue;
                        }
                        // One time for the whole transaction, as Redis's
                        // `commandTimeSnapshot` (#659): a key or hash field
                        // whose deadline falls while it runs is there for
                        // every command in it, or gone for every one. Taken
                        // alone, so nothing else runs between this moment and
                        // its last command, and no sweep removes a key from
                        // under it (the sweeps take the command gate).
                        let _clock = crate::script_clock::freeze();
                        // A watched key whose time has run out by then has
                        // been modified (Redis's `isWatchedKeyExpired`, by
                        // the same time): checked here as well as above, for
                        // a deadline that fell while this waited for its
                        // gates, and for a replica, where nothing removes it.
                        if commands::transaction::watched_key_expired(
                            &store,
                            &tx,
                            watch_registry.as_ref(),
                            &dirty_flag,
                        ) {
                            dirty_flag.store(true, std::sync::atomic::Ordering::Release);
                        }
                        // A `MIGRATE` is moving one of its keys, or its keys
                        // have left since it was routed (#331): it is given up
                        // whole (`routing::exec_refusal_in_gate`), before it
                        // makes room, as a command routes before it makes room.
                        let in_gate = crate::cluster::routing::exec_refusal_in_gate(
                            &crate::cluster::routing::Caller {
                                cluster: &cluster_state,
                                registry: &client_registry,
                                client_id,
                                store: &store,
                                db: selected_db,
                                ipv6: peer_ipv6,
                            },
                            &tx.queue,
                            routed,
                        );
                        // Room made now, if memory is over the limit, before
                        // any of its commands and before its writes are
                        // grouped, as Redis makes it before the `EXEC`; none
                        // while they run (`eviction::ExecRoom`). A key evicted
                        // that it watches has been modified. If none could be
                        // made and a command queued may add to memory, it is
                        // refused whole.
                        let exec_room = if in_gate.is_some() {
                            Ok(None)
                        } else {
                            crate::eviction::exec_starts(&tx.queue, || {
                                commands::handler::make_room_for_exec(&mut Ctx {
                                    cmd: Vec::new(),
                                    store: &store,
                                    lastsave: &lastsave,
                                    selected_db: &mut selected_db,
                                    aof_tx: &aof_tx,
                                    aof_enabled,
                                    config: &config,
                                    started_at: &started_at,
                                    index_store: &index_store,
                                    dict_store: &dict_store,
                                    wait_table: &wait_table,
                                    ts_index: &ts_index,
                                    pubsub: &pubsub,
                                    hub_tx: &hub_tx,
                                    repl_state: &repl_state,
                                    watch_registry: watch_registry.as_ref(),
                                    client_id,
                                    client_registry: &client_registry,
                                    resp: resp_version,
                                    acl_store: &acl_store,
                                    acl_log: &acl_log,
                                    slowlog: &slowlog,
                                    latency: &latency,
                                    compaction_tx: &compaction_tx,
                                    cluster: &cluster_state,
                                    bypass_cluster_check: false,
                                    apply_replication: false,
                                    skip_write_side_effects: false,
                                    peer_addr: &peer_addr,
                                    peer_ipv6,
                                    monitor_registry: &monitor_registry,
                                    authenticated_user: authenticated_user
                                        .as_deref()
                                        .unwrap_or("default"),
                                    tracking_table: &tracking_table,
                                    blocking: None,
                                })
                            })
                            .map(Some)
                        };
                        let (_exec_room, no_room) = match exec_room {
                            Ok(room) => (room, None),
                            Err(refusal) => (None, Some(refusal)),
                        };
                        // And to replicas and the AOF as one: its writes in the
                        // stream between a `MULTI` and an `EXEC`, its records
                        // written together (#172). Dropped first, while the
                        // gates are still held.
                        let _propagation = crate::replication::PropagationGroup::begin(
                            &repl_state,
                            &hub_tx,
                            &aof_tx,
                        );
                        let refused = in_gate.or(no_room);
                        if refused.is_some()
                            || dirty_flag.load(std::sync::atomic::Ordering::Acquire)
                        {
                            watch_registry.as_ref().unwatch_all(
                                &tx.watched_keys
                                    .iter()
                                    .map(|_| Arc::clone(&dirty_flag))
                                    .collect::<Vec<_>>(),
                            );
                            tx.reset();
                            dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                            // RESP3 has a dedicated null type (`_`); a RESP2-style `*-1` null
                            // array is not guaranteed to be recognized as null by a strict RESP3
                            // parser (redis-py's, e.g., parses it as an empty array instead),
                            // which breaks WATCH-abort detection for RESP3 clients entirely.
                            if let Some(refusal) = refused {
                                refusal
                            } else if resp_version & RESP_VERSION == 3 {
                                crate::resp::write::resp_null_resp3()
                            } else {
                                crate::resp::write::resp_null_array()
                            }
                        } else if let Some(sets) =
                            exec_fast_apply_sets(tx.watched_keys.is_empty(), &tx.queue)
                                // The fast path writes without going through the
                                // per-command ACL check. A user with any
                                // restriction takes the generic path, where each
                                // queued command is checked against the rules in
                                // force now — not the ones in force when it was
                                // queued.
                                .filter(|_| !restricted.key && !restricted.cmd)
                        {
                            // ── Lock-held fast-apply path ────────────────────────────────────
                            // The generic path checks `dirty_flag` unlocked, then dispatches the
                            // queued write through the normal per-command path, which re-acquires
                            // the shard lock internally — there's a real gap between "checked
                            // clean" and "committed" during which another connection's write (on
                            // a different worker thread) can land, get lost by neither side ever
                            // observing the other. That's the lost-update race this closes for the
                            // common single/simple-multi-key CAS shape: acquire every affected
                            // shard's write lock up front (sorted by address so two concurrent
                            // fast-apply EXECs can't deadlock on each other), verify `dirty_flag`
                            // *while holding them*, and only then mutate — so no other writer to
                            // any of these shards can possibly interleave between the check and
                            // the commit. We can't just hold the lock and call the normal
                            // per-command dispatch path here: it would try to re-acquire the same
                            // (non-reentrant) shard lock and deadlock against itself. So this path
                            // applies the mutation directly, then replays the exact same
                            // replication/AOF/watch-notify/monitor/tracking side effects via
                            // `apply_write_side_effects` (shared with the normal path, not a
                            // hand-duplicated copy) so nothing observable differs except the race
                            // being closed.
                            use std::sync::atomic::Ordering as AtomicOrdering;

                            let mut shard_ptrs: Vec<usize> = Vec::new();
                            let mut shards: Vec<&store::Shard> = Vec::new();
                            for (db_idx, key) in tx.watched_keys.iter() {
                                let shard = store::get_shard(&store[*db_idx], key);
                                let ptr = Arc::as_ptr(shard) as usize;
                                if !shard_ptrs.contains(&ptr) {
                                    shard_ptrs.push(ptr);
                                    shards.push(shard);
                                }
                            }
                            for (key, _) in sets.iter() {
                                let shard = store::get_shard(&store[selected_db], key);
                                let ptr = Arc::as_ptr(shard) as usize;
                                if !shard_ptrs.contains(&ptr) {
                                    shard_ptrs.push(ptr);
                                    shards.push(shard);
                                }
                            }
                            let mut order: Vec<usize> = (0..shards.len()).collect();
                            order.sort_by_key(|&i| shard_ptrs[i]);

                            // Hold the write gate across the mutation and its side effects,
                            // like any other write (see `write_gate`). Taken before the
                            // shard locks: gate first, shards second, everywhere.
                            let _write_gate = crate::write_gate::enter();
                            // …and, ahead of the shard locks too, the order of
                            // these keys' writes in the stream (`write_order`).
                            let _write_order = crate::write_order::lock_keys(
                                selected_db,
                                sets.iter().map(|(key, _)| key.as_bytes()),
                            );
                            let mut guards: Vec<(usize, _)> = order
                                .iter()
                                .map(|&i| (shard_ptrs[i], shards[i].write()))
                                .collect();

                            // A handoff that set its pause before the gates were
                            // taken has refused this transaction already
                            // (`routing::exec_refusal_in_gate`); one set since waits
                            // for the write gate before it takes its cut.
                            if dirty_flag.load(AtomicOrdering::Acquire) {
                                drop(guards);
                                watch_registry.as_ref().unwatch_all(
                                    &tx.watched_keys
                                        .iter()
                                        .map(|_| Arc::clone(&dirty_flag))
                                        .collect::<Vec<_>>(),
                                );
                                tx.reset();
                                dirty_flag.store(false, AtomicOrdering::Release);
                                if resp_version & RESP_VERSION == 3 {
                                    crate::resp::write::resp_null_resp3()
                                } else {
                                    crate::resp::write::resp_null_array()
                                }
                            } else {
                                // Each SET is a use, and a modification, of its
                                // key, as the same SET is outside a transaction
                                // (it went unrecorded here) — a `NO-TOUCH`
                                // client's too: writes count as uses (#566).
                                let _access = crate::eviction::recording().then(|| {
                                    crate::store::AccessScope::open(crate::eviction::write_stamp(
                                        std::time::Instant::now(),
                                    ))
                                });
                                for (key, value) in sets.iter() {
                                    let shard = store::get_shard(&store[selected_db], key);
                                    let ptr = Arc::as_ptr(shard) as usize;
                                    if let Some((_, guard)) =
                                        guards.iter_mut().find(|(p, _)| *p == ptr)
                                    {
                                        drop(guard.set_str_expiring(&**key, value, None));
                                    }
                                    // Notify while STILL HOLDING this key's shard lock. Doing this
                                    // after `drop(guards)` below would reopen the exact race this
                                    // path exists to close: another fast-apply EXEC could acquire
                                    // the now-free lock and check `dirty_flag` before this notify
                                    // sets it, observe clean, and overwrite this write.
                                    // notify_written() only touches the (separate) watch-registry
                                    // lock, never the store, so calling it here cannot deadlock
                                    // against the shard lock we're holding.
                                    watch_registry
                                        .as_ref()
                                        .notify_written(selected_db, key.as_bytes());
                                }
                                // A plain SET takes the key's time to live away, in
                                // the same step as it writes the value. Every
                                // shard is let go of before what a SET wrote over
                                // is announced (`store::unlock_together`).
                                store::unlock_together(guards.into_iter().map(|(_, guard)| guard));

                                let count = sets.len();
                                let mut exec_out = format!("*{count}\r\n").into_bytes();
                                for (key, value) in sets.iter() {
                                    let raw_cmd =
                                        [b"SET".to_vec(), key.clone().into_bytes(), value.clone()];
                                    let cmd_ctx = Ctx {
                                        cmd: raw_cmd.iter().map(|v| v.as_slice()).collect(),
                                        store: &store,
                                        lastsave: &lastsave,
                                        selected_db: &mut selected_db,
                                        aof_tx: &aof_tx,
                                        aof_enabled,
                                        config: &config,
                                        started_at: &started_at,
                                        index_store: &index_store,
                                        dict_store: &dict_store,
                                        wait_table: &wait_table,
                                        ts_index: &ts_index,
                                        pubsub: &pubsub,
                                        hub_tx: &hub_tx,
                                        repl_state: &repl_state,
                                        watch_registry: watch_registry.as_ref(),
                                        client_id,
                                        client_registry: &client_registry,
                                        resp: resp_version,
                                        acl_store: &acl_store,
                                        acl_log: &acl_log,
                                        slowlog: &slowlog,
                                        latency: &latency,
                                        compaction_tx: &compaction_tx,
                                        cluster: &cluster_state,
                                        bypass_cluster_check: false,
                                        apply_replication: false,
                                        skip_write_side_effects: false,
                                        peer_addr: &peer_addr,
                                        peer_ipv6,
                                        monitor_registry: &monitor_registry,
                                        authenticated_user: authenticated_user
                                            .as_deref()
                                            .unwrap_or("default"),
                                        tracking_table: &tracking_table,
                                        blocking: None,
                                    };
                                    crate::keyspace_events::notify(
                                        cmd_ctx.pubsub,
                                        *cmd_ctx.selected_db,
                                        crate::keyspace_events::KS_STRING,
                                        "set",
                                        key,
                                    );
                                    commands::handler::apply_write_side_effects(
                                        &cmd_ctx, "SET", b"+OK\r\n",
                                    );
                                    exec_out.extend_from_slice(b"+OK\r\n");
                                }

                                watch_registry.as_ref().unwatch_all(
                                    &tx.watched_keys
                                        .iter()
                                        .map(|_| Arc::clone(&dirty_flag))
                                        .collect::<Vec<_>>(),
                                );
                                tx.reset();
                                dirty_flag.store(false, AtomicOrdering::Release);
                                exec_out
                            }
                        } else {
                            let queued = std::mem::take(&mut tx.queue);
                            let count = queued.len();
                            let mut exec_out = format!("*{count}\r\n").into_bytes();

                            // A plain FLUSHALL here is not counted as lazily freed.
                            let _queued = crate::lazyfree::running_queued();
                            // What the queued commands write to the ACL log is
                            // in context `multi`, as in Redis.
                            let _context = crate::acl::log_context("multi");
                            for queued_cmd in queued {
                                tx.replies.runs(
                                    &queued_cmd[0],
                                    exec_out.len(),
                                    reply_gate.drops_reply(),
                                );
                                let queued_name = queued_cmd
                                    .first()
                                    .map(|name| String::from_utf8_lossy(name).to_ascii_uppercase())
                                    .unwrap_or_default();
                                // SUBSCRIBE and its kind, queued: see the tokio loop (#23).
                                if crate::pubsub::is_subscription_command(&queued_name) {
                                    let args: Vec<&[u8]> =
                                        queued_cmd.iter().map(|b| b.as_slice()).collect();
                                    let subs = subscriptions.get_or_insert_with(|| {
                                        open_subscriptions(
                                            &pubsub,
                                            &client_registry,
                                            client_id,
                                            &stream,
                                            &write_guard,
                                        )
                                    });
                                    exec_out.extend_from_slice(
                                        &subs.handle(&args, resp_version & RESP_VERSION),
                                    );
                                    if subs.total() == 0 {
                                        subscriptions = None;
                                    }
                                    continue;
                                }
                                // Those the connection loop answers itself outside a
                                // transaction, answered as Redis's EXEC answers them
                                // (#550, #499).
                                if matches!(
                                    queued_name.as_str(),
                                    "AUTH" | "HELLO" | "UNWATCH" | "MONITOR" | "WAIT" | "WAITAOF"
                                ) {
                                    let args: Vec<&[u8]> =
                                        queued_cmd.iter().map(|b| b.as_slice()).collect();
                                    let reply = if queued_name == "AUTH" {
                                        commands::login::Login {
                                            acl_store: &acl_store,
                                            acl_log: &acl_log,
                                            client_registry: &client_registry,
                                            client_id,
                                            peer_addr: &peer_addr,
                                            user: &mut authenticated_user,
                                            key_restricted: &mut restricted.key,
                                            cmd_restricted: &mut restricted.cmd,
                                        }
                                        .auth(&args)
                                    } else if queued_name == "HELLO" {
                                        commands::login::Login {
                                            acl_store: &acl_store,
                                            acl_log: &acl_log,
                                            client_registry: &client_registry,
                                            client_id,
                                            peer_addr: &peer_addr,
                                            user: &mut authenticated_user,
                                            key_restricted: &mut restricted.key,
                                            cmd_restricted: &mut restricted.cmd,
                                        }
                                        .hello(
                                            &args,
                                            &mut resp_version,
                                            &repl_state,
                                            cluster_state.enabled,
                                        )
                                    } else {
                                        commands::transaction::connection_reply_in_exec(
                                            &queued_name,
                                            &args,
                                            &commands::transaction::InExec {
                                                acl_store: &acl_store,
                                                acl_log: &acl_log,
                                                user: authenticated_user
                                                    .as_deref()
                                                    .unwrap_or("default"),
                                                peer_addr: &peer_addr,
                                                client_registry: &client_registry,
                                                client_id,
                                                repl_state: &repl_state,
                                                wait_targets: wait_targets.as_deref(),
                                            },
                                        )
                                        .unwrap_or_default()
                                    };
                                    crate::cmdstats::record(
                                        &queued_name,
                                        &args,
                                        &reply,
                                        std::time::Duration::ZERO,
                                    );
                                    exec_out.extend_from_slice(&reply);
                                    continue;
                                }
                                let raw_cmd = queued_cmd.clone();
                                let _exec_slices: Vec<&[u8]> =
                                    queued_cmd.iter().map(|b| b.as_slice()).collect();

                                #[cfg(feature = "lua")]
                                let (resp, elapsed_us) = {
                                    let cmd_start = std::time::Instant::now();
                                    let r = commands::execute_command(Ctx {
                                        cmd: _exec_slices,
                                        store: &store,
                                        lastsave: &lastsave,
                                        selected_db: &mut selected_db,
                                        aof_tx: &aof_tx,
                                        aof_enabled,
                                        config: &config,
                                        started_at: &started_at,
                                        index_store: &index_store,
                                        dict_store: &dict_store,
                                        wait_table: &wait_table,
                                        ts_index: &ts_index,
                                        pubsub: &pubsub,
                                        hub_tx: &hub_tx,
                                        repl_state: &repl_state,
                                        watch_registry: watch_registry.as_ref(),
                                        client_id,
                                        client_registry: &client_registry,
                                        resp: resp_version,
                                        acl_store: &acl_store,
                                        acl_log: &acl_log,
                                        slowlog: &slowlog,
                                        latency: &latency,
                                        compaction_tx: &compaction_tx,
                                        cluster: &cluster_state,
                                        bypass_cluster_check: false,
                                        apply_replication: false,
                                        skip_write_side_effects: false,
                                        peer_addr: &peer_addr,
                                        peer_ipv6,
                                        monitor_registry: &monitor_registry,
                                        authenticated_user: authenticated_user
                                            .as_deref()
                                            .unwrap_or("default"),
                                        tracking_table: &tracking_table,
                                        blocking: None,
                                    });
                                    (r, cmd_start.elapsed().as_micros() as u64)
                                };

                                #[cfg(not(feature = "lua"))]
                                let (resp, elapsed_us) = {
                                    let cmd_start = std::time::Instant::now();
                                    let queued_borrowed: Vec<&[u8]> =
                                        queued_cmd.iter().map(|b| b.as_slice()).collect();
                                    let r = commands::execute_command(Ctx {
                                        cmd: queued_borrowed,
                                        store: &store,
                                        lastsave: &lastsave,
                                        selected_db: &mut selected_db,
                                        aof_tx: &aof_tx,
                                        aof_enabled,
                                        config: &config,
                                        started_at: &started_at,
                                        index_store: &index_store,
                                        dict_store: &dict_store,
                                        wait_table: &wait_table,
                                        ts_index: &ts_index,
                                        pubsub: &pubsub,
                                        hub_tx: &hub_tx,
                                        repl_state: &repl_state,
                                        watch_registry: watch_registry.as_ref(),
                                        client_id,
                                        client_registry: &client_registry,
                                        resp: resp_version,
                                        acl_store: &acl_store,
                                        acl_log: &acl_log,
                                        slowlog: &slowlog,
                                        latency: &latency,
                                        compaction_tx: &compaction_tx,
                                        cluster: &cluster_state,
                                        bypass_cluster_check: false,
                                        apply_replication: false,
                                        skip_write_side_effects: false,
                                        peer_addr: &peer_addr,
                                        peer_ipv6,
                                        monitor_registry: &monitor_registry,
                                        authenticated_user: authenticated_user
                                            .as_deref()
                                            .unwrap_or("default"),
                                        tracking_table: &tracking_table,
                                        blocking: None,
                                    });
                                    (r, cmd_start.elapsed().as_micros() as u64)
                                };

                                if elapsed_us >= slowlog.threshold_us() {
                                    slowlog.record(
                                        &raw_cmd,
                                        elapsed_us,
                                        &peer_addr,
                                        // The name now: a queued CLIENT SETNAME
                                        // or HELLO may have changed it.
                                        client_registry
                                            .get(client_id)
                                            .map(|info| info.name.clone())
                                            .unwrap_or_default(),
                                    );
                                }

                                exec_out.extend_from_slice(&resp);
                                // A queued `CLIENT NO-TOUCH` takes hold with
                                // the command after it (#566).
                                if queued_name == "CLIENT" {
                                    resp_version = with_no_touch(
                                        resp_version,
                                        client_registry.get_no_touch(client_id),
                                    );
                                }
                            }

                            watch_registry.as_ref().unwatch_all(
                                &tx.watched_keys
                                    .iter()
                                    .map(|_| Arc::clone(&dirty_flag))
                                    .collect::<Vec<_>>(),
                            );
                            tx.reset();
                            dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                            exec_out
                        }
                    }
                }

                // AUTH and HELLO: inside MULTI they are queued, and run
                // when EXEC runs the transaction, as in Redis (#550).
                "AUTH" if !tx.active => commands::login::Login {
                    acl_store: &acl_store,
                    acl_log: &acl_log,
                    client_registry: &client_registry,
                    client_id,
                    peer_addr: &peer_addr,
                    user: &mut authenticated_user,
                    key_restricted: &mut restricted.key,
                    cmd_restricted: &mut restricted.cmd,
                }
                .auth(&cmd),

                "HELLO" if !tx.active => {
                    let reply = commands::login::Login {
                        acl_store: &acl_store,
                        acl_log: &acl_log,
                        client_registry: &client_registry,
                        client_id,
                        peer_addr: &peer_addr,
                        user: &mut authenticated_user,
                        key_restricted: &mut restricted.key,
                        cmd_restricted: &mut restricted.cmd,
                    }
                    .hello(
                        &cmd,
                        &mut resp_version,
                        &repl_state,
                        cluster_state.enabled,
                    );
                    // Counted here: the commands below are not.
                    crate::cmdstats::record("HELLO", &cmd, &reply, started.elapsed());
                    crate::output_limits::append_reply(
                        &mut out_buf,
                        &reply,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }

                // WAITAOF and WAIT: inside MULTI they are queued, and EXEC
                // answers them without waiting, as in Redis (#499).
                "WAITAOF" if !tx.active => {
                    if cmd.len() < 4 {
                        b"-ERR wrong number of arguments for 'waitaof' command\r\n".to_vec()
                    } else if let Some(refusal) =
                        crate::replication::stale::refusal(&repl_state, "WAITAOF", &cmd)
                    {
                        refusal
                    } else if let Err(refusal) = crate::replication::waitaof_args(&cmd) {
                        refusal
                    } else if !aof_enabled
                        && !crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
                    {
                        // Nothing goes to an AOF, so nothing is on disk by
                        // one: it answered that the write was (#137). On at
                        // the start, or turned on since by `CONFIG SET`.
                        let num_local = std::str::from_utf8(cmd[1])
                            .ok()
                            .and_then(|s| s.parse::<i64>().ok())
                            .unwrap_or(0);
                        if num_local != 0 {
                            b"-ERR WAITAOF cannot be used when numlocal is set but appendonly is disabled.\r\n"
                                .to_vec()
                        } else {
                            b"*2\r\n:0\r\n:0\r\n".to_vec()
                        }
                    } else {
                        let timeout_ms: u64 =
                            std::str::from_utf8(cmd.get(3).copied().unwrap_or(b"0"))
                                .ok()
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(0);

                        let target = crate::aof::waitaof_target();

                        crate::aof::request_flush();

                        let deadline = tokio::time::Instant::now()
                            + tokio::time::Duration::from_millis(if timeout_ms == 0 {
                                u64::MAX
                            } else {
                                timeout_ms
                            });
                        let role_epoch = crate::commands::blocking::role_changes(&repl_state);

                        let blocked_at = Instant::now();
                        let waited = unless_gone(
                            async {
                                loop {
                                    // Ended, as every blocked client is, when
                                    // this node becomes a replica (#591).
                                    if crate::commands::blocking::role_changes(&repl_state)
                                        != role_epoch
                                    {
                                        break crate::commands::blocking::ROLE_CHANGED.to_vec();
                                    }
                                    let fsynced = crate::aof::AOF_FSYNCED
                                        .load(std::sync::atomic::Ordering::Relaxed);
                                    if fsynced >= target || tokio::time::Instant::now() >= deadline
                                    {
                                        break if fsynced >= target {
                                            b"*2\r\n:1\r\n:0\r\n".to_vec()
                                        } else {
                                            b"*2\r\n:0\r\n:0\r\n".to_vec()
                                        };
                                    }
                                    // tokio-uring submits queued I/O when the worker
                                    // parks. A busy yield loop can prevent that.
                                    tokio::time::sleep(tokio::time::Duration::from_millis(1)).await;
                                }
                            },
                            &peer_watch,
                        )
                        .await;
                        waited_for = blocked_at.elapsed();
                        match waited {
                            Some(reply) if reply == crate::commands::blocking::ROLE_CHANGED => {
                                crate::output_limits::append_reply(
                                    &mut out_buf,
                                    &reply,
                                    &mut due,
                                    pubsub.limits(),
                                );
                                quit_requested = true;
                                break;
                            }
                            Some(reply) => reply,
                            // The client has gone: there is nobody to answer.
                            None => {
                                quit_requested = true;
                                break;
                            }
                        }
                    }
                }

                "WAIT" if !tx.active => {
                    let stale = (cmd.len() == 3)
                        .then(|| crate::replication::stale::refusal(&repl_state, "WAIT", &cmd))
                        .flatten();
                    match stale.map_or_else(
                        || crate::replication::wait_args(&cmd, repl_state.is_slave()),
                        Err,
                    ) {
                        Err(refusal) => refusal,
                        Ok((wanted, timeout_ms)) => {
                            // A blocked client while it waits, as in Redis:
                            // `b` in CLIENT LIST, counted in
                            // `blocked_clients`, and ended by CLIENT UNBLOCK.
                            let (unblock_tx, unblock_rx) = tokio::sync::oneshot::channel();
                            let _blocked = (wanted > 0).then(|| {
                                client_registry.blocked_in(client_id, unblock_tx, timeout_ms > 0)
                            });
                            // Counted in `blocked_clients` until the command
                            // has been counted in `commandstats`, after this
                            // arm (#896).
                            if wanted > 0 {
                                blocking_slot.hold_count(Some(
                                    crate::commands::blocking::BlockedCount::enter(),
                                ));
                            }
                            let blocked_at = Instant::now();
                            let waited = unless_gone(
                                crate::replication::wait_for_replicas(
                                    &repl_state,
                                    &hub_tx,
                                    wanted,
                                    timeout_ms,
                                    unblock_rx,
                                ),
                                &peer_watch,
                            )
                            .await;
                            waited_for = blocked_at.elapsed();
                            match waited {
                                Some(end) if end.close => {
                                    // This master became a replica: told so,
                                    // and closed, as Redis closes it.
                                    crate::output_limits::append_reply(
                                        &mut out_buf,
                                        &end.reply,
                                        &mut due,
                                        pubsub.limits(),
                                    );
                                    parse_offset += consumed;
                                    quit_requested = true;
                                    break;
                                }
                                Some(end) => end.reply,
                                // The client has gone: there is nobody to answer.
                                None => {
                                    quit_requested = true;
                                    break;
                                }
                            }
                        }
                    }
                }

                _ if tx.active => {
                    // Inside a transaction — queue, don't execute. In a
                    // cluster the command is routed now: one that belongs to
                    // another node is refused, and takes the transaction
                    // with it.
                    //
                    // So is one that is no command at all, or has the wrong
                    // number of arguments, or arrives while a script has the
                    // server busy.
                    let refusal = commands::transaction::queue_refusal(
                        &cmd_name,
                        &cmd,
                        config.enable_debug_command,
                        &peer_addr,
                        &repl_state,
                    )
                    .or_else(|| {
                        crate::cluster::routing::queue_refusal(
                            &crate::cluster::routing::Caller {
                                cluster: &cluster_state,
                                registry: &client_registry,
                                client_id,
                                store: &store,
                                db: selected_db,
                                ipv6: peer_ipv6,
                            },
                            &cmd,
                        )
                    });
                    match refusal {
                        Some(refusal) => {
                            tx.aborted = true;
                            refusal
                        }
                        None => {
                            tx.queue_command(&cmd);
                            if crate::server::transaction_past_limit(&tx, client_id) {
                                out_buf.extend_from_slice(b"+QUEUED\r\n");
                                parse_offset += consumed;
                                quit_requested = true;
                                break;
                            }
                            b"+QUEUED\r\n".to_vec()
                        }
                    }
                }

                // Fallthrough: normal command that happened to match
                // needs_slow_path (e.g. AUTH when already authenticated
                // but first byte matched 'a').
                _ => {
                    let raw_cmd = cmd.clone();

                    #[cfg(feature = "lua")]
                    let (result, elapsed_us) =
                        if crate::commands::lua_command_runs_long_sync_vm(cmd.as_slice()) {
                            // Made once for the connection and kept: it is two dozen shared
                            // handles, each counted up to copy and down to drop, and a script
                            // needs none of them copied to run on this thread. Made again if
                            // the connection has become another user, or
                            // flagged itself `CLIENT NO-TOUCH`, since (#566).
                            let user_now = authenticated_user.as_deref().unwrap_or("default");
                            if lua_env.as_ref().is_some_and(|env| {
                                env.authenticated_user != user_now
                                    || env.no_touch
                                        != (resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0)
                            }) {
                                lua_env = None;
                            }
                            let env = &*lua_env.get_or_insert_with(|| {
                                crate::lua_vm_blocking::ClientExecEnv::snapshot(
                                    &store,
                                    &lastsave,
                                    crate::lua_vm_blocking::AofBridge::Tokio(aof_tx.clone()),
                                    &config,
                                    &started_at,
                                    &index_store,
                                    &dict_store,
                                    &wait_table,
                                    &ts_index,
                                    &pubsub,
                                    &hub_tx,
                                    &repl_state,
                                    &watch_registry,
                                    &client_registry,
                                    &acl_store,
                                    &acl_log,
                                    &slowlog,
                                    &latency,
                                    &compaction_tx,
                                    &cluster_state,
                                    &monitor_registry,
                                    &tracking_table,
                                    &peer_addr,
                                    client_id,
                                    resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0,
                                    authenticated_user.as_deref().unwrap_or("default"),
                                )
                            });
                            crate::lua_vm_blocking::run_lua_vm_blocking(
                                cmd.as_slice(),
                                &mut selected_db,
                                env,
                                aof_enabled,
                                resp_version & RESP_VERSION,
                                &mut script_waits,
                            )
                            .await
                        } else {
                            let cmd_start = std::time::Instant::now();
                            let r = commands::execute_command(Ctx {
                                cmd,
                                store: &store,
                                lastsave: &lastsave,
                                selected_db: &mut selected_db,
                                aof_tx: &aof_tx,
                                aof_enabled,
                                config: &config,
                                started_at: &started_at,
                                index_store: &index_store,
                                dict_store: &dict_store,
                                wait_table: &wait_table,
                                ts_index: &ts_index,
                                pubsub: &pubsub,
                                hub_tx: &hub_tx,
                                repl_state: &repl_state,
                                watch_registry: watch_registry.as_ref(),
                                client_id,
                                client_registry: &client_registry,
                                resp: resp_version,
                                acl_store: &acl_store,
                                acl_log: &acl_log,
                                slowlog: &slowlog,
                                latency: &latency,
                                compaction_tx: &compaction_tx,
                                cluster: &cluster_state,
                                bypass_cluster_check: false,
                                apply_replication: false,
                                skip_write_side_effects: false,
                                peer_addr: &peer_addr,
                                peer_ipv6,
                                monitor_registry: &monitor_registry,
                                authenticated_user: authenticated_user
                                    .as_deref()
                                    .unwrap_or("default"),
                                tracking_table: &tracking_table,
                                blocking: None,
                            });
                            (r, cmd_start.elapsed().as_micros() as u64)
                        };

                    #[cfg(not(feature = "lua"))]
                    let (result, elapsed_us) = {
                        let cmd_start = std::time::Instant::now();
                        let r = commands::execute_command(Ctx {
                            cmd,
                            store: &store,
                            lastsave: &lastsave,
                            selected_db: &mut selected_db,
                            aof_tx: &aof_tx,
                            aof_enabled,
                            config: &config,
                            started_at: &started_at,
                            index_store: &index_store,
                            dict_store: &dict_store,
                            wait_table: &wait_table,
                            ts_index: &ts_index,
                            pubsub: &pubsub,
                            hub_tx: &hub_tx,
                            repl_state: &repl_state,
                            watch_registry: watch_registry.as_ref(),
                            client_id,
                            client_registry: &client_registry,
                            resp: resp_version,
                            acl_store: &acl_store,
                            acl_log: &acl_log,
                            slowlog: &slowlog,
                            latency: &latency,
                            compaction_tx: &compaction_tx,
                            cluster: &cluster_state,
                            bypass_cluster_check: false,
                            apply_replication: false,
                            skip_write_side_effects: false,
                            peer_addr: &peer_addr,
                            peer_ipv6,
                            monitor_registry: &monitor_registry,
                            authenticated_user: authenticated_user.as_deref().unwrap_or("default"),
                            tracking_table: &tracking_table,
                            blocking: None,
                        });
                        (r, cmd_start.elapsed().as_micros() as u64)
                    };

                    // Not a write a pause sent back: it is timed when it runs.
                    if elapsed_us >= slowlog.threshold_us() && !crate::pause::is_held(&result) {
                        let client_name = client_registry
                            .get(client_id)
                            .map(|info| info.name.clone())
                            .unwrap_or_default();

                        slowlog.record(&raw_cmd, elapsed_us, &peer_addr, client_name);
                    }

                    result
                }
            };
            // Sent back to wait for the scripts running beside others: asleep,
            // as an `EXEC` (`exec_waits_for_scripts`); dispatched again after.
            #[cfg(feature = "lua")]
            if crate::lua_vm_blocking::waits_for_scripts_beside(&response) {
                let waits = script_waits
                    .take()
                    .expect("a script sent back holds what it waits with");
                if std::mem::take(&mut aof_wait) {
                    crate::aof::written(&aof_tx).await;
                }
                let limit = crate::server::HardLimit::new(
                    pubsub.limits(),
                    subscriptions.is_some(),
                    out_buf.len() + carried.len() - carried_from + unpresented,
                    client_id,
                );
                match Box::pin(script_waits_for(
                    waits,
                    Asleep {
                        stream: &stream,
                        write_guard: &write_guard,
                        out_buf: &mut out_buf,
                        subscriptions: subscriptions.as_ref(),
                        watch: &peer_watch,
                        carried: &mut carried,
                        carried_from,
                        held_elsewhere: parse_buf.len() - (parse_offset + consumed),
                        activity: &activity,
                        limit,
                    },
                ))
                .await
                {
                    Some(waits) => {
                        script_waits = Some(waits);
                        due |= crate::output_limits::REDISPATCH;
                        continue;
                    }
                    None => {
                        quit_requested = true;
                        break;
                    }
                }
            }
            // A write that got past a `CLIENT PAUSE` before it was set, and
            // went no further (`pause::HELD_IN_GATE`): read again, and held.
            if crate::pause::is_held(&response) {
                due |= crate::output_limits::REDISPATCH;
                continue;
            }
            // `SHUTDOWN` that goes ahead is answered with nothing, and the
            // commands after it are not run: the batch ends here, its
            // replies are sent, and the connection waits (below).
            if let Some(failed_before) = crate::shutdown::take_requested() {
                shutdown_wait = Some((failed_before, reply_gate.drops_reply()));
                parse_offset += consumed;
                break;
            }
            // The other commands answered here, and not by `execute_command`,
            // are counted as well (`HELLO` counts itself, as it replies in
            // several places).
            if !queued_here
                && matches!(
                    cmd_name.as_str(),
                    "DISCARD" | "WATCH" | "UNWATCH" | "RESET" | "AUTH" | "WAIT" | "WAITAOF"
                )
            {
                // None of them has subcommands, so the name is all `record` needs.
                crate::cmdstats::record(
                    &cmd_name,
                    &[cmd_name.as_bytes()],
                    &response,
                    started.elapsed().saturating_sub(waited_for),
                );
                // A `WAIT` that was counted as blocked stops being, now it is.
                blocking_slot.release_count();
            }
            // MONITOR sees a transaction as it ran: `MULTI`, the commands —
            // each shown as it was run — and then `EXEC`.
            if let Some(word) = &transaction_word {
                crate::monitor::feed(
                    &monitor_registry,
                    &[word.as_slice()],
                    selected_db,
                    &peer_addr,
                );
                // And they are commands, to be counted.
                crate::cmdstats::record(
                    &cmd_name,
                    &[word.as_slice()],
                    &response,
                    std::time::Duration::ZERO,
                );
            }
            if matches!(cmd_name.as_str(), "EXEC" | "DISCARD") {
                let replies = std::mem::take(&mut tx.replies);
                if !replies.is_empty() && cmd_name == "EXEC" {
                    response = reply_gate.exec(&replies, response);
                }
                crate::cluster::routing::transaction_ended(
                    &cluster_state,
                    &client_registry,
                    client_id,
                );
            }
            // `CLIENT NO-TOUCH` writes the flag in the registry; the loop's
            // copy — what each command's `Ctx` carries — is read back only
            // after the command that can change it (#566). A `CLIENT` queued
            // in a transaction is read back as `EXEC` runs it, above, so an
            // `EXEC` does not pay for a registry lookup here.
            if cmd_name == "CLIENT" {
                resp_version = with_no_touch(resp_version, client_registry.get_no_touch(client_id));
            }
            crate::output_limits::append_reply(&mut out_buf, &response, &mut due, pubsub.limits());
            parse_offset += consumed;
        }
        private_query_buffer |= progress.take_private_query_buffer();
        if private_query_buffer && !was_private_query_buffer {
            last_query_buffer_activity = Instant::now();
        }
        let reserve_hint = progress.take_reserve_hint();
        if private_query_buffer
            && !was_private_query_buffer
            && parse_buf.capacity() < resp::parse::PRIVATE_QUERY_BUFFER_MIN_CAPACITY
        {
            parse_buf.reserve(
                resp::parse::PRIVATE_QUERY_BUFFER_MIN_CAPACITY.saturating_sub(parse_buf.len()),
            );
        }
        if reserve_hint > parse_buf.capacity()
            && !fed_from_carried
            && !crate::big_argument::is_cut(
                &parse_buf[parse_offset..],
                crate::big_argument::MIN_ON_RING,
            )
        {
            parse_buf.reserve(reserve_hint.saturating_sub(parse_buf.len()));
        }
        query_buffer_peak = query_buffer_peak.max(reserve_hint);
        reply_gate.settle(&mut out_buf);
        crate::tracking::after_command(
            &tracking_table,
            &client_registry,
            client_id,
            &activity,
            &mut out_buf,
        );
        // Told what was wrong with it, and then the connection is closed:
        // there is no telling where in this stream the next request starts.
        if let Some(e) = protocol_error {
            log_verbose!(
                "Client id={client_id}: protocol error: {e} — closing the connection. The \
                 client sent something that is not RESP: often a wrong port, TLS on a \
                 plaintext port, or HTTP"
            );
            out_buf.extend_from_slice(format!("-ERR Protocol error: {e}\r\n").as_bytes());
            quit_requested = true;
        }

        // A request that crosses `lengths.presented` completes past it — as one
        // a read ends within did — so the turn can have run into the
        // un-offered tail: no more of it is left than is unconsumed.
        unpresented = unpresented.min(parse_buf.len() - parse_offset);
        parse_start = parse_offset;
        if parse_start == parse_buf.len() {
            parse_buf.clear();
            parse_start = 0;
            // A buffer that grew to hold one large request is given back at the
            // end of the batch that finished it, rather than kept at that size
            // for the life of the connection. This is the batch boundary: the
            // request has been parsed and answered, no read is in flight, and
            // `parse_buf` is owned by this loop — so rebuilding it cannot
            // invalidate a pending io_uring operation. It happens here even if
            // the client then goes idle, which is what the idle-driven resize
            // above cannot reach: that one only runs after the *next* read.
            if parse_buf.capacity() > BIG_BUFFER {
                parse_buf = Vec::with_capacity(READ_BUFFER);
                query_buffer_peak = 0;
            }
            // `UNUSED_TURNS` turns without needing more than `READ_SIZE`,
            // and nothing left to parse: the read buffer goes back to
            // `READ_SIZE`, and the reply buffers with it, so a connection
            // that went quiet after a burst does not keep the burst's
            // buffers in its reads. Once: a connection whose buffers are
            // small already does no more than the comparison.
            if unused_turns >= UNUSED_TURNS && parse_buf.capacity() > READ_SIZE {
                parse_buf = Vec::with_capacity(READ_SIZE);
                read_small = true;
                private_query_buffer = false;
                query_buffer_peak = 0;
                // The spare buffer is empty: the last write is done.
                if out_buf.len() <= READ_SIZE {
                    out_buf.shrink_to(READ_SIZE);
                    spare_buf = Vec::new();
                } else {
                    // This turn's replies are left where they are: the
                    // buffer that holds them is let go of once they are
                    // written, and this one takes the next turn's.
                    spare_buf = Vec::with_capacity(READ_SIZE);
                    keep_written = 0;
                }
            }
        } else {
            // A request partly held: the buffer is in use.
            unused_turns = 0;
            if crate::server::request_past_limit(
                &progress,
                &parse_buf[parse_start..],
                argument.as_ref().map_or(0, |value| value.len()),
                &tx,
                &cluster_state,
                client_id,
            ) {
                quit_requested = true;
            }
            if progress.minimum_capacity() >= crate::big_argument::MIN_ON_RING {
                due |= crate::output_limits::CUT;
            }
            if parse_start > 0 && parse_start > parse_buf.len() / 2 {
                let remaining = parse_buf.len() - parse_start;
                parse_buf.copy_within(parse_start.., 0);
                parse_buf.truncate(remaining);
                parse_start = 0;
            }
        }
        query_buffer.update(
            parse_buf.len().saturating_sub(parse_start) + carried.len() - carried_from,
            parse_buf.capacity().saturating_sub(parse_buf.len()),
            private_query_buffer,
        );

        // Flush output — swap with spare to avoid malloc/free per write cycle.
        // Pushes are no longer drained here; the forwarder task owns them, so
        // they reach the client immediately instead of waiting for the next
        // command. The guard keeps the two writers from interleaving.
        activity.note_flush(out_buf.len(), commands_before);
        activity.note_tx(tx.active.then_some(tx.queue.len()), tx.watched_keys.len());
        // Replies to writes go out once their records are in the AOF (#147).
        if crate::aof::take_wait(&mut aof_wait, &mut aof_refused_from) {
            crate::aof::written(&aof_tx).await;
        }
        // What its commands woke and nothing has waited for yet stays for
        // the next command that reads; looks done by now are forgotten.
        blocking_slot.forget_looked();
        // `client-output-buffer-limit` (#774): replies over the hard limit,
        // or over the soft limit for longer than its seconds, end the
        // connection unwritten, as Redis drops such a client and its output.
        // Already closed for it, between two commands (#893).
        if output_limit_closed {
            break;
        }
        let mut write_within = None;
        if pubsub.limits().may_exceed(out_buf.len()) {
            use crate::output_limits::{Class, Verdict};
            let class = if subscriptions.is_some() {
                Class::PubSub
            } else {
                Class::Normal
            };
            match reply_limit.check(pubsub.limits(), class, out_buf.len()) {
                Verdict::Write => {}
                Verdict::WriteWithin(time) => write_within = Some((time, class)),
                Verdict::Close => {
                    crate::output_limits::note_disconnect(client_id, class, out_buf.len() as u64);
                    break;
                }
            }
        }
        if !out_buf.is_empty() {
            std::mem::swap(&mut out_buf, &mut spare_buf);
            crate::stats::TOTAL_NET_OUTPUT_BYTES
                .fetch_add(spare_buf.len() as u64, std::sync::atomic::Ordering::Relaxed);
            crate::stats::record_write();
            let shown = spare_buf.len() >= crate::client_registry::REPLY_OUTPUT_SHOWN_FROM;
            if shown {
                activity.set_reply_output(spare_buf.len());
            }
            let _w = match write_guard.try_lock() {
                Ok(w) => w,
                // The task that writes pushes (a subscriber's messages,
                // tracking's invalidations) has the socket, and waits for
                // the client to read them. The client is read meanwhile, as
                // while the connection's own replies wait (#865): one that
                // sends a pipeline before it reads would otherwise wait for
                // the connection, and the connection for it, for good. Not
                // when this turn hands the connection on: its bytes are the
                // replication link's then.
                Err(_) if connection_handoff.is_none() => {
                    let limit = crate::server::HardLimit::new(
                        pubsub.limits(),
                        subscriptions.is_some(),
                        spare_buf.len() + carried.len() - carried_from + unpresented,
                        client_id,
                    );
                    let lock = std::pin::pin!(write_guard.lock());
                    Box::pin(read_while_writing(
                        lock,
                        &peer_watch,
                        crate::server::ReadAhead {
                            carried: &mut carried,
                            carried_from,
                            held_elsewhere: parse_buf.len() - parse_start,
                        },
                        &activity,
                        limit,
                    ))
                    .await
                }
                Err(_) => write_guard.lock().await,
            };
            debug_assert!(early.is_none(), "a read in flight before this turn's write");
            let waiting = spare_buf.len();
            let (res, returned) = match write_within {
                // Sent at once, if the socket has room for it all, as it
                // nearly always has (`send_now`). Not when this turn ends the
                // connection or hands it on, nor while there is still read
                // ahead to run — whether still in `carried` or already handed
                // to `parse_buf` but not yet offered, since what the early
                // read would land is past the un-offered tail.
                None if unpresented == 0
                    && carried.is_empty()
                    && !quit_requested
                    && shutdown_wait.is_none()
                    && connection_handoff.is_none() =>
                {
                    let (sent, spare_buf) = send_now(&stream, spare_buf).await;
                    match sent {
                        Ok(n) if n == spare_buf.len() => (Ok(()), spare_buf),
                        Err(e)
                            if !matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                            ) =>
                        {
                            (Err(e), spare_buf)
                        }
                        // The socket is full (or the send was interrupted):
                        // the client may be sending while its replies wait
                        // (#865). The read the next turn makes is submitted
                        // before the rest is written, so that the two reach
                        // the kernel together; if it finishes first, the
                        // client is read on while the rest is written.
                        sent => {
                            let sent = sent.unwrap_or(0);
                            #[cfg(debug_assertions)]
                            if sent == 0 {
                                crate::stats::DEBUG_SENDS_NONE
                                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            } else {
                                crate::stats::DEBUG_SENDS_SHORT
                                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                            if parse_buf.capacity().saturating_sub(parse_buf.len()) < READ_MIN {
                                parse_buf.reserve(READ_BUFFER);
                            }
                            early_from = parse_buf.len();
                            early.set(Some(
                                reader.read(std::mem::take(&mut parse_buf).slice(early_from..)),
                            ));
                            // The rest, from where the send stopped: written
                            // out of the same buffer, not copied to its front.
                            let mut write = std::pin::pin!(async {
                                let (res, rest) = stream.write_all(spare_buf.slice(sent..)).await;
                                (res, rest.into_inner())
                            });
                            let read = early.as_mut().as_pin_mut().expect("submitted above");
                            tokio::select! {
                                biased;
                                written = &mut write => written,
                                (got, buffer) = read => {
                                    early.set(None);
                                    parse_buf = buffer.into_inner();
                                    match got {
                                        Ok(n) if n > 0 => {
                                            early_got = Some(n);
                                            let limit = crate::server::HardLimit::new(
                                                pubsub.limits(),
                                                subscriptions.is_some(),
                                                waiting + n,
                                                client_id,
                                            );
                                            Box::pin(read_while_writing(
                                                write,
                                                &peer_watch,
                                                crate::server::ReadAhead {
                                                    carried: &mut carried,
                                                    carried_from,
                                                    held_elsewhere: parse_buf.len() - parse_start,
                                                },
                                                &activity,
                                                limit,
                                            ))
                                            .await
                                        }
                                        // The client's end, or an error: the
                                        // next turn's read sees it again.
                                        _ => write.await,
                                    }
                                }
                            }
                        }
                    }
                }
                // Read ahead still to run, from a write that waited: the client
                // is read while this one is written too. Not when this turn
                // hands the connection on, whose bytes are the replication
                // link's. The read ahead is `carried`'s or, already handed to
                // `parse_buf`, the tail not yet offered.
                None if (!carried.is_empty() || unpresented > 0)
                    && connection_handoff.is_none() =>
                {
                    let limit = crate::server::HardLimit::new(
                        pubsub.limits(),
                        subscriptions.is_some(),
                        waiting + carried.len() - carried_from + unpresented,
                        client_id,
                    );
                    let write = std::pin::pin!(stream.write_all(spare_buf));
                    Box::pin(read_while_writing(
                        write,
                        &peer_watch,
                        crate::server::ReadAhead {
                            carried: &mut carried,
                            carried_from,
                            held_elsewhere: parse_buf.len() - parse_start,
                        },
                        &activity,
                        limit,
                    ))
                    .await
                }
                None => stream.write_all(spare_buf).await,
                Some((time, class)) => {
                    let limit = crate::server::HardLimit::new(
                        pubsub.limits(),
                        subscriptions.is_some(),
                        waiting + carried.len() - carried_from + unpresented,
                        client_id,
                    );
                    let write = std::pin::pin!(stream.write_all(spare_buf));
                    let write = Box::pin(read_while_writing(
                        write,
                        &peer_watch,
                        crate::server::ReadAhead {
                            carried: &mut carried,
                            carried_from,
                            held_elsewhere: parse_buf.len() - parse_start,
                        },
                        &activity,
                        limit,
                    ));
                    match tokio::time::timeout(time, write).await {
                        Ok(written) => written,
                        Err(_) => {
                            crate::output_limits::note_disconnect(client_id, class, waiting as u64);
                            // The write still holds the socket open until
                            // it completes, which for a client that reads
                            // nothing is never: shut down, it ends at once.
                            let _ = stream.shutdown(std::net::Shutdown::Both);
                            break;
                        }
                    }
                }
            };
            drop(_w);
            if shown {
                activity.set_reply_output(0);
            }
            reply_limit.drained();
            spare_buf = returned;
            spare_buf.clear();
            // Nor is one that grew to hold one large reply, or one written
            // after the buffers were given back (`keep_written`).
            if spare_buf.capacity() > keep_written {
                spare_buf = Vec::with_capacity(keep_written.min(65536));
                keep_written = BIG_BUFFER;
            }
            // Out of the loop rather than returned from, so that what the
            // connection holds after it is let go of too.
            if res.is_err() {
                break;
            }
        }
        // The replies to SUBSCRIBE are out: messages may follow them.
        if let Some(subs) = &subscriptions {
            subs.flushed();
        }

        // QUIT: the +OK is on the wire now, so drop the connection.
        if quit_requested {
            return Ok(None);
        }

        // A turn that gave a command the value read for it, or that ends inside
        // the next `SET`'s: cut out of the request and read here, if nothing
        // else of the connection is under way (`big_argument`).
        if due & (crate::output_limits::GIVEN | crate::output_limits::CUT) != 0 {
            if due & crate::output_limits::GIVEN != 0 {
                argument = None;
                argument_due = 0;
            }
            if due & crate::output_limits::CUT != 0
                && argument.is_none()
                && unpresented == 0
                && carried.is_empty()
                && early.is_none()
                && early_got.is_none()
                && shutdown_wait.is_none()
                && connection_handoff.is_none()
                && let Some((block, besides)) = crate::big_argument::cut(
                    &mut parse_buf,
                    parse_start,
                    crate::big_argument::MIN_ON_RING,
                )
            {
                progress.argument_cut_out();
                let request = &parse_buf[parse_start..];
                let import =
                    crate::cluster::migration::is_import_data(&cluster_state, request, client_id);
                let reads = crate::big_argument::Reads {
                    activity: &activity,
                    query_buffer: &query_buffer,
                    besides,
                    counted: if import {
                        0
                    } else {
                        block.wanted() + 2 + tx.queued_bytes()
                    },
                    client_id,
                };
                // Boxed, and so polled out of line, as the other cold waits.
                let read = crate::big_argument::receive(&stream, block, reads);
                match Box::pin(read).await {
                    Some(value) => argument = Some(value),
                    None => break,
                }
                argument_due = crate::output_limits::ARGUMENT;
            }
        }

        // Its scripts are better run by another worker (`script_home`). It
        // goes there now if nothing of it is under way here: every request
        // that has all arrived has been answered, the answers are written, no
        // read has been submitted, nothing is being pushed to it, and it is in
        // no state that `Session` does not hold. If not, it stays, until its
        // scripts are looked at again.
        #[cfg(feature = "lua")]
        if move_to.is_some()
            && let Some(to) = move_to.take()
            && unpresented == 0
            && carried.is_empty()
            && early.is_none()
            && early_got.is_none()
            && argument.is_none()
            && !tx.active
            && tx.watched_keys.is_empty()
            && subscriptions.is_none()
            && monitoring.is_none()
            && shutdown_wait.is_none()
            && connection_handoff.is_none()
            && reply_gate.is_open()
            && let Ok(_writing) = write_guard.try_lock()
            && !client_registry.is_tracking(client_id)
        {
            scripts.moved(to);
            if let Ok(handle) = second_handle(&stream) {
                crate::stats::scripts::connection_moved();
                let moving = Moving {
                    to,
                    client: Client {
                        guard: _guard,
                        activity,
                        query_buffer,
                        // Taken: the tasks that had them wait for nothing now.
                        kill_rx: kill_rx.take(),
                        push_tx: _push_tx,
                        push_rx: push_rx.take(),
                    },
                    session: Session {
                        selected_db,
                        authenticated_user,
                        restricted,
                        acl_epoch_seen,
                        resp_version,
                        scripts,
                        parse_buf,
                        parse_start,
                        progress,
                        private_query_buffer,
                        read_small,
                    },
                };
                return Ok(Some((handle, peer_addr, Box::new(moving))));
            }
        }

        // SHUTDOWN: what came before it is on the wire now. The connection
        // stays open, and silent, until the process exits after its final
        // save; if the shutdown fails or is aborted instead, that is the
        // reply, and what was pipelined after it is read next.
        if let Some((failed_before, silent)) = shutdown_wait {
            // Boxed: a cold wait, kept out of the connection future.
            Box::pin(crate::shutdown::failed_after(failed_before)).await;
            if !silent {
                out_buf.extend_from_slice(&crate::resp::write::resp_error(
                    crate::shutdown::FAILED_REPLY,
                ));
            }
            reparse = true;
            continue;
        }

        match connection_handoff {
            None => {}
            Some(ConnectionHandoff::Replica { legacy_sync, psync }) => {
                parse_buf.drain(0..parse_start);

                let listening_port = client_registry
                    .get(client_id)
                    .map(|info| info.replica_listening_port)
                    .filter(|p| *p != 0);
                let ip_address = client_registry
                    .get(client_id)
                    .map(|info| info.replica_ip_address)
                    .filter(|ip| !ip.is_empty());
                let node_id = client_registry
                    .get(client_id)
                    .and_then(|info| info.replica_node_id);
                let run_id = client_registry
                    .get(client_id)
                    .and_then(|info| info.replica_run_id);
                let vset_quant_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_vset_quant == Some(true));
                let slot_imports_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_slot_imports);
                let kdb_blocks_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_kdb_blocks);
                let empty_lines_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_empty_lines);
                // A replica's link from here: `flags=S`, `TYPE replica`, as
                // Redis lists it (#595). `CLIENT KILL` shuts its socket, as
                // any client's, which ends the link.
                client_registry.update(client_id, |info| info.flags = "S".to_string());
                // Out of the reactor while the descriptor is surely open.
                drop(peer_watch);
                drop(listed_socket);
                handle_replica_connection_uring(
                    stream,
                    Arc::clone(&store),
                    Arc::clone(&index_store),
                    hub_tx.clone(),
                    Arc::clone(&repl_state),
                    peer_addr.clone(),
                    legacy_sync,
                    listening_port,
                    ip_address,
                    node_id,
                    run_id,
                    psync,
                    vset_quant_announced,
                    slot_imports_announced,
                    kdb_blocks_announced,
                    empty_lines_announced,
                )
                .await?;

                return Ok(None);
            }
        }
    }
    // What was kept for tracking goes with `_guard`.
    Ok(None)
}

#[cfg(test)]
mod lent_tests {
    /// A receiver that has been sent what it waited for is not there to be
    /// taken along, nor asked again.
    #[tokio::test]
    async fn a_receiver_is_not_asked_again_once_it_was_sent_to() {
        let pending = |receiver: &std::cell::RefCell<_>| {
            let mut asked = std::pin::pin!(super::lent::<()>(receiver));
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            std::future::Future::poll(asked.as_mut(), &mut cx).is_pending()
        };
        let (kill, killed) = tokio::sync::oneshot::channel();
        let receiver = std::cell::RefCell::new(Some(killed));
        assert!(pending(&receiver));
        // Taken along to another worker, it is asked there.
        let receiver = std::cell::RefCell::new(receiver.take());
        kill.send(()).unwrap();
        assert!(!pending(&receiver));
        assert!(receiver.borrow().is_none());
        // And from there to a third.
        let receiver = std::cell::RefCell::new(receiver.take());
        assert!(pending(&receiver));
    }
}

#[cfg(test)]
mod worker_runtime_tests {
    use std::future::Future;
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    /// A read that waits in the kernel completes on a worker's ring, both when
    /// the request arrives while the worker sleeps and while it is busy
    /// without a system call (the read then finishes at its next one).
    #[test]
    fn a_waiting_read_completes_asleep_and_busy() {
        // Where io_uring is not allowed (a container with Docker's default
        // seccomp profile refuses `io_uring_setup`) there is no ring to read on.
        if let Err(e) = tokio_uring::uring_builder().build(2) {
            eprintln!("skipped: io_uring is not available here ({e})");
            return;
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let peer = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            for i in 0..2u8 {
                std::thread::sleep(Duration::from_millis(20));
                s.write_all(&[i]).unwrap();
                let mut echo = [0u8; 1];
                s.read_exact(&mut echo).unwrap();
                assert_eq!(echo[0], i);
            }
        });
        super::worker_runtime().start(async move {
            let stream = tokio_uring::net::TcpStream::connect(addr).await.unwrap();
            for busy in [false, true] {
                let mut read = std::pin::pin!(stream.read(vec![0u8; 1]));
                // Polled once: the read is queued, and goes in when the worker
                // next parks (the sleep).
                std::future::poll_fn(|cx| {
                    assert!(read.as_mut().poll(cx).is_pending());
                    std::task::Poll::Ready(())
                })
                .await;
                tokio::time::sleep(Duration::from_millis(1)).await;
                if busy {
                    // The request arrives (after 20 ms) while this spins.
                    let until = Instant::now() + Duration::from_millis(60);
                    while Instant::now() < until {
                        std::hint::spin_loop();
                    }
                }
                let (n, buf) = tokio::time::timeout(Duration::from_secs(10), read)
                    .await
                    .expect("the read completes");
                assert_eq!(n.unwrap(), 1);
                let (sent, _) = stream.write(buf).submit().await;
                assert_eq!(sent.unwrap(), 1);
            }
        });
        peer.join().unwrap();
    }
}
