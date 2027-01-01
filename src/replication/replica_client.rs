// src/replication/replica_client.rs
//
// Replica handshake and replication stream.
//
// Sequence:
//   1. TCP connect to master
//   2. AUTH [user] <pass>              →  +OK        (only with masterauth)
//   3. PING                            →  +PONG
//   4. REPLCONF listening-port <port>  →  +OK
//   5. REPLCONF capa psync2            →  +OK
//   6. PSYNC <repl_id> <offset+1>      →  +CONTINUE: the stream carries on
//      (PSYNC ? -1 the first time)         from where this replica is; skip to 9
//                                      →  +FULLRESYNC <repl_id> <offset>
//   7. Read the payload: "$<len>\r\n" then <len> raw bytes → staging store
//   8. Dataset guard, then swap staging in
//   9. Command stream: parse RESP inline, execute each write command
//
// Every step is bounded by `repl-timeout`. On any failure the session ends,
// the link is reported down, and the outer loop retries.

use crate::config::Config;
use crate::cpus::BuilderExt as _;
use crate::replication::{FullSyncGuard, HubTx, LinkState, ReplState};
use crate::resp::parse::parse_resp_command;
use crate::store::{self, SharedTsIndex, Store};
use crate::vector::{CompactionTx, DictStore, IndexStore};
use crate::wait_table::WaitTable;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

/// Owns the replica link state for the *current* replication task only.
///
/// Link state lives in one shared `ReplState`, but during a re-point
/// (`REPLICAOF` issued while already a slave) two sessions briefly coexist:
/// the newly-spawned task connects and starts streaming from the new master
/// before the superseded task notices its epoch is stale and returns. Without
/// the generation check here, the stale task's `Drop` fires *after* the new
/// task is up and marks the link down — so a replica that is fully caught up
/// and streaming from its new master reports `master_link_status:down`
/// indefinitely (found live: both sessions completed their handshake
/// successfully per the connection log, yet the flag stuck at `false`).
///
/// Every transition therefore only touches the shared state while this
/// guard's generation is still the live one. A superseded task's guard is a
/// no-op instead of overwriting whatever the current generation has set.
struct SlaveUpstreamGuard {
    rs: Arc<ReplState>,
    generation: u64,
}

impl SlaveUpstreamGuard {
    /// A connection attempt is starting. The link is *not* up yet: it is up
    /// once the dataset has been synced and the stream is flowing, which is
    /// [`Self::mark_synced`].
    fn connect(repl_state: &Arc<ReplState>, generation: u64) -> Self {
        let guard = Self {
            rs: Arc::clone(repl_state),
            generation,
        };
        guard.set(LinkState::Connecting);
        guard
    }

    fn set(&self, state: LinkState) {
        if self.rs.generation() == self.generation {
            self.rs.set_link_state(state);
        }
    }

    fn mark_syncing(&self) {
        self.set(LinkState::Sync);
    }

    fn mark_synced(&self) {
        self.set(LinkState::Connected);
    }
}

impl Drop for SlaveUpstreamGuard {
    fn drop(&mut self) {
        self.set(LinkState::Connect);
    }
}

/// Everything a replication client needs, bundled so it can be started from
/// anywhere: `--replicaof` at boot, `REPLICAOF`, `CLUSTER REPLICATE`, and the
/// cluster bus when a failover re-points this node.
#[derive(Clone)]
pub struct ReplicaStarter {
    pub store: Store,
    pub index_store: IndexStore,
    pub dict_store: DictStore,
    pub wait_table: Arc<WaitTable>,
    pub ts_index: SharedTsIndex,
    pub config: Arc<Config>,
    pub compaction_tx: CompactionTx,
    pub repl_state: Arc<ReplState>,
    pub hub_tx: HubTx,
    /// The server's own pub/sub hub, client registry, tracking table and
    /// monitor registry. Replicated writes are applied against these so that
    /// clients connected to the *replica* see their effects — keyspace
    /// notifications, `PUBLISH`es relayed from the master, client-side-cache
    /// invalidations, `MONITOR` lines. Applied against private stand-ins (as
    /// they used to be) all of that went nowhere.
    pub pubsub: crate::pubsub::PubSubHub,
    pub client_registry: crate::client_registry::ClientRegistry,
    pub tracking_table: crate::tracking::TrackingTable,
    pub monitor_registry: crate::monitor::SharedMonitorRegistry,
}

impl ReplicaStarter {
    pub fn from_ctx(ctx: &crate::commands::ctx::Ctx<'_>) -> Self {
        Self {
            pubsub: ctx.pubsub.clone(),
            client_registry: Arc::clone(ctx.client_registry),
            tracking_table: Arc::clone(ctx.tracking_table),
            monitor_registry: Arc::clone(ctx.monitor_registry),
            store: Arc::clone(ctx.store),
            index_store: Arc::clone(ctx.index_store),
            dict_store: Arc::clone(ctx.dict_store),
            wait_table: Arc::clone(ctx.wait_table),
            ts_index: Arc::clone(ctx.ts_index),
            config: Arc::clone(ctx.config),
            compaction_tx: ctx.compaction_tx.clone(),
            repl_state: Arc::clone(ctx.repl_state),
            hub_tx: ctx.hub_tx.clone(),
        }
    }

    /// Become a replica of `host:port`, starting now.
    ///
    /// The role change is synchronous: by the time this returns the node is a
    /// replica — read-only, reporting `role:slave` and the new master's
    /// address — even if that master is unreachable. It used to stay a
    /// writable `master` until the first sync succeeded, so a node told to
    /// follow a master that was down kept accepting writes it would later
    /// throw away.
    ///
    /// The client itself runs on its own thread and runtime, so it competes
    /// with neither the tokio workers nor the io_uring ones, and can be
    /// started from places that have no runtime at all.
    pub fn start(&self, host: String, port: u16) {
        let commit = self.repl_state.dataset_commit.lock();
        self.start_holding(commit, host, port);
    }

    /// [`Self::start`] for `REPLICAOF host port`. Inside a write of this
    /// thread (`EXEC`) the epoch is claimed only if `dataset_commit` is free
    /// within a moment (`ReplState::dataset_commit_for_command`): a full
    /// sync putting a dataset in place holds it while it cuts through the
    /// write gate, and that cut waits for this write to end. `Err` then,
    /// nothing changed.
    pub fn start_from_command(&self, host: String, port: u16) -> Result<(), String> {
        let commit = self.repl_state.dataset_commit_for_command()?;
        self.start_holding(commit, host, port);
        Ok(())
    }

    /// [`Self::start`] with `dataset_commit` already held by the caller
    /// (`commit`, from `ReplState::dataset_commit_for_command`). Held until
    /// the node follows `host:port` (`ReplState::is_already_following`):
    /// the bus, which starts a session when the cluster view names a master
    /// this node does not follow, looks again under it. Taken before the
    /// write gate is cut (`become_slave` cuts it on a master), as a full
    /// sync takes them.
    pub fn start_holding(&self, commit: parking_lot::MutexGuard<'_, ()>, host: String, port: u16) {
        let generation = self.repl_state.begin_replication_epoch_holding(&commit);
        crate::aof::failpoint("replica-start");
        self.repl_state.set_master_addr(&host, port);
        self.repl_state.become_slave();
        drop(commit);
        self.start_from(generation, host, port);
    }

    fn start_from(&self, generation: u64, host: String, port: u16) {
        self.repl_state.set_link_state(LinkState::Connect);
        // As Redis ends them: a client blocked on a master waits for what
        // only a master is written (#591). Counted first: a command that
        // parks from here on, before it is listed as blocked, sees the
        // count change and ends as the sweep would have ended it.
        crate::commands::blocking::note_role_change(&self.repl_state);
        let ended = self.client_registry.end_blocked_for_role_change();
        if ended > 0 {
            log_info!("Replication: ended {ended} blocked client(s): this node is now a replica");
        }

        let starter = self.clone();
        let spawned = std::thread::Builder::new()
            .name("kividb-replica".into())
            .spawn_released(move || {
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt.block_on(start_replica(starter, host, port, generation)),
                    Err(e) => log_error!("Replication: could not start replication runtime: {e}"),
                }
            });
        if let Err(e) = spawned {
            log_error!("Replication: could not start replication thread: {e}");
        }
    }
}

/// Why a replication session ended without an I/O error.
enum SessionEnd {
    /// The master closed the connection.
    MasterClosed,
    /// A newer `REPLICAOF` or a promotion took over; this task must stop.
    Superseded,
    /// `CLIENT KILL` ended the link to the master; it is made again.
    Killed,
}

#[derive(Debug)]
enum SessionError {
    /// Something went wrong talking to the master; retry soon.
    Link(String),
    /// The dataset guard refused the full resync. The local dataset is intact.
    Refused(String),
    /// The master lost its dataset, and this replica, which holds it, is
    /// taking over rather than syncing from it. The local dataset is intact.
    TakingOver(String),
    /// The master sent what this replica can't hold: a dataset it refuses to
    /// load whole for what is in it (a type, or a set member's TTL, it has
    /// nowhere to keep), or a write it can't apply (a KeyDB member TTL on a
    /// set, KeyDB's `RREPLAY`). Following on would lose data, so it doesn't;
    /// it says why, in the log and in `INFO replication`. The same master
    /// sends the same again, and each try is a full sync on it, so it tries
    /// again after a minute, then less and less often (see
    /// [`unfollowable_delay`]). A payload cut short, or one that fails its
    /// checksum, is a broken link, not this.
    Unfollowable(String),
    /// See [`SessionEnd::Superseded`].
    Superseded,
}

impl From<std::io::Error> for SessionError {
    fn from(e: std::io::Error) -> Self {
        SessionError::Link(e.to_string())
    }
}

impl From<String> for SessionError {
    fn from(e: String) -> Self {
        SessionError::Link(e)
    }
}

/// How often a waiting replication task re-checks whether it has been
/// superseded. Bounds how long a task blocked on an unreachable master can
/// outlive the `REPLICAOF` that replaced it.
const EPOCH_CHECK_INTERVAL: Duration = Duration::from_millis(200);

/// Delay between connection attempts. One second, as in Redis: a master that
/// comes back should be picked up promptly.
const RECONNECT_DELAY: Duration = Duration::from_secs(1);

/// How long to wait after the `n`th refusal in a row of what the master
/// sent ([`SessionError::Unfollowable`], from 0): a minute, doubling up to
/// ten. It is decided by what the master holds, and the master sends it
/// again until someone changes that.
fn unfollowable_delay(n: u32) -> Duration {
    Duration::from_secs((60u64 << n.min(4)).min(600))
}

/// Delay after the dataset guard refuses a sync. Retrying sooner would only
/// re-download a payload that will be refused again; the operator has to act.
const REFUSED_RETRY_DELAY: Duration = Duration::from_secs(10);

/// Run the replication client until this node is promoted or re-pointed.
///
/// `my_generation` is the replication epoch [`ReplicaStarter::start`] claimed
/// for this task. Any later `REPLICAOF` or promotion bumps the epoch, and this
/// task stops at its next check — that is what makes re-pointing a replica
/// work while its role stays `"slave"` throughout.
pub async fn start_replica(
    starter: ReplicaStarter,
    master_host: String,
    master_port: u16,
    my_generation: u64,
) {
    let repl_state = Arc::clone(&starter.repl_state);
    let mut failures: u64 = 0;
    // Refusals in a row of what the master sent (`Unfollowable`).
    let mut unfollowable: u32 = 0;

    loop {
        if repl_state.generation() != my_generation {
            log_info!(
                "Replication: Superseded by a newer REPLICAOF (epoch {my_generation} → {}) — \
                 stopping replication client for {master_host}:{master_port}",
                repl_state.generation()
            );
            return;
        }
        if !repl_state.is_slave() {
            log_info!("Replication: No longer a replica — stopping replication client");
            return;
        }

        // A master that stays down is retried every second; say so once, then
        // once a minute, rather than once per attempt.
        let verbose = failures == 0 || failures.is_multiple_of(60);
        if verbose {
            log_info!("Replication: Connecting to master {master_host}:{master_port}...");
        }

        let delay = match run_replication_session(
            &starter,
            &master_host,
            master_port,
            my_generation,
            verbose,
        )
        .await
        {
            Ok(SessionEnd::Superseded) | Err(SessionError::Superseded) => {
                log_info!(
                    "Replication: Replication session for {master_host}:{master_port} superseded — \
                     stopping replication client"
                );
                return;
            }
            Ok(SessionEnd::MasterClosed) => {
                log_warn!("Replication: Master closed the connection — reconnecting");
                failures = 0;
                unfollowable = 0;
                RECONNECT_DELAY
            }
            Ok(SessionEnd::Killed) => {
                log_warn!(
                    "Replication: The link to the master was killed (CLIENT KILL) — reconnecting"
                );
                failures = 0;
                unfollowable = 0;
                RECONNECT_DELAY
            }
            Err(SessionError::Link(e)) => {
                unfollowable = 0;
                if verbose {
                    log_warn!(
                        "Replication: Replication link to {master_host}:{master_port} failed: {e} — \
                         retrying every {}s",
                        RECONNECT_DELAY.as_secs()
                    );
                }
                failures += 1;
                RECONNECT_DELAY
            }
            Err(SessionError::Refused(reason)) => {
                // Loud on purpose: this node is deliberately not in sync, and
                // nothing else about it will say why.
                let first = repl_state
                    .full_syncs_refused
                    .fetch_add(1, Ordering::Relaxed)
                    == 0;
                note_refusal(&repl_state, my_generation, &reason);
                if first || verbose {
                    // In cluster mode `REPLICAOF` is refused: a replica is
                    // made a master by taking its master's slots over.
                    let promote = if repl_state.in_cluster() {
                        "`CLUSTER FAILOVER TAKEOVER` on this replica (it keeps its dataset and \
                         takes over its master's slots)"
                    } else {
                        "`REPLICAOF NO ONE`"
                    };
                    log_error!(
                        "Replication: FULL RESYNC REFUSED from {master_host}:{master_port}: \
                         {reason}. The local dataset has been kept and this replica is NOT in \
                         sync. If the master's dataset really is the one to keep, run \
                         `CONFIG SET replica-full-sync-guard off` on this replica (it retries \
                         every {}s, and the guard stays off until it is set back); otherwise \
                         promote this node with {promote}.",
                        REFUSED_RETRY_DELAY.as_secs()
                    );
                }
                failures += 1;
                REFUSED_RETRY_DELAY
            }
            Err(SessionError::Unfollowable(reason)) => {
                // Every time: a minute or more apart, and each says why this
                // replica is not in sync.
                let delay = unfollowable_delay(unfollowable);
                unfollowable = unfollowable.saturating_add(1);
                note_refusal(&repl_state, my_generation, &reason);
                log_error!(
                    "Replication: NOT following {master_host}:{master_port}: {reason}. This \
                     replica is NOT in sync; it tries again in {}s.",
                    delay.as_secs()
                );
                failures += 1;
                delay
            }
            Err(SessionError::TakingOver(reason)) => {
                let first = repl_state
                    .full_syncs_refused
                    .fetch_add(1, Ordering::Relaxed)
                    == 0;
                note_refusal(&repl_state, my_generation, &reason);
                if first || verbose {
                    log_error!(
                        "Replication: NOT syncing from {master_host}:{master_port}: {reason}. \
                         The local dataset has been kept."
                    );
                }
                failures += 1;
                // Soon again: the takeover is being decided, and asked for
                // again if it fails.
                RECONNECT_DELAY
            }
        };

        // Sleep in short steps so a promotion or re-point stops this task
        // promptly instead of after the full delay — and so an operator who
        // has just relaxed the guard does not wait out a refusal backoff.
        let guard_setting = |rs: &ReplState| {
            (
                rs.full_sync_guard(),
                rs.full_sync_guard_ratio.load(Ordering::Relaxed),
            )
        };
        let guard_at_sleep = guard_setting(&repl_state);
        let wake = Instant::now() + delay;
        while Instant::now() < wake {
            if delay == REFUSED_RETRY_DELAY && guard_setting(&repl_state) != guard_at_sleep {
                break;
            }
            tokio::time::sleep(EPOCH_CHECK_INTERVAL.min(delay)).await;
            if repl_state.generation() != my_generation {
                log_info!("Replication: Superseded during reconnect backoff — stopping");
                return;
            }
            if !repl_state.is_slave() {
                log_info!("Replication: Role changed during reconnect backoff — stopping");
                return;
            }
        }
    }
}

/// Record `reason` as why this replica is not in sync (`INFO`'s
/// `last_sync_refusal`), unless a promotion or a re-point has superseded
/// this task since: `become_master` clears it, under the same lock.
fn note_refusal(repl_state: &ReplState, my_generation: u64, reason: &str) {
    let _commit = repl_state.dataset_commit.lock();
    if repl_state.generation() == my_generation && repl_state.is_slave() {
        *repl_state.last_sync_refusal.write() = Some(reason.to_string());
    }
}

/// The dataset stands at no point of the stream that is known: the next session asks for
/// all of it. False, and nothing changed, if another session has superseded this one:
/// the position is that one's.
///
/// Under the locks a new epoch is claimed with and a dataset put in place, in the order
/// a promotion takes them. They may be held for a cut of the write gate: called with no
/// gate held.
fn lose_position(repl_state: &ReplState, my_generation: u64) -> bool {
    let _commit = repl_state.dataset_commit.lock();
    let _applying = repl_state.apply_lock.lock();
    if repl_state.generation() != my_generation {
        return false;
    }
    repl_state.set_resync_point(None);
    true
}

/// Await `fut`, giving up if it takes longer than `timeout` or if this task is
/// superseded in the meantime.
///
/// This is what keeps a replica from waiting forever on a master that has
/// vanished without closing the connection — powered off, partitioned, or
/// behind a firewall that now drops its packets. Such a peer produces no error
/// at all; the only signal is the absence of a reply.
async fn guarded<T, E: std::fmt::Display>(
    fut: impl std::future::Future<Output = Result<T, E>>,
    timeout: Duration,
    repl_state: &ReplState,
    my_generation: u64,
    what: &str,
) -> Result<T, SessionError> {
    // Checked before each wait as well as during it: on a link that keeps
    // delivering, the timer below never fires, and a session that had been
    // superseded would read a whole payload before noticing.
    if repl_state.generation() != my_generation {
        return Err(SessionError::Superseded);
    }
    tokio::pin!(fut);
    let deadline = Instant::now() + timeout;
    loop {
        tokio::select! {
            res = &mut fut => {
                return res.map_err(|e| SessionError::Link(format!("{what}: {e}")));
            }
            _ = tokio::time::sleep(EPOCH_CHECK_INTERVAL) => {
                if repl_state.generation() != my_generation {
                    return Err(SessionError::Superseded);
                }
                if Instant::now() >= deadline {
                    return Err(SessionError::Link(format!(
                        "{what}: no response from master within {}s",
                        timeout.as_secs()
                    )));
                }
            }
        }
    }
}

/// How much of the memory for a reply is readied (zeroed) at a time.
const READY_AT_ONCE: usize = 1 << 20;

/// Readies the next part of `buf`, which is to hold a reply of `len` bytes
/// and is filled so far. The memory for the whole reply is asked for once,
/// the first time, and it is an error if it is refused: the reply is never
/// copied to a larger buffer. Its pages are touched a part at a time, as
/// the reply comes, so what is resident follows what has been received, and
/// no call holds the thread for the size of a large payload.
fn more_room(buf: &mut Vec<u8>, len: usize) -> Result<(), std::collections::TryReserveError> {
    if buf.capacity() < len {
        buf.try_reserve_exact(len - buf.len())?;
    }
    buf.resize(len.min(buf.len() + READY_AT_ONCE), 0);
    Ok(())
}

/// Ask the kernel to notice a dead peer too, as a second line of defence.
///
/// The application-level timeout needs the master to send heartbeats, which a
/// master running an older build does not. These options need no cooperation:
/// keepalive probes an otherwise idle connection, and on Linux
/// `TCP_USER_TIMEOUT` caps how long written-but-unacknowledged data (our
/// `REPLCONF ACK`s) may sit before the socket is failed — without it that cap
/// is the kernel's retransmission limit, about 15 minutes.
fn tune_replication_socket(stream: &TcpStream, timeout: Duration) {
    let sock = socket2::SockRef::from(stream);
    let keepalive = socket2::TcpKeepalive::new()
        .with_time(Duration::from_secs(15))
        .with_interval(Duration::from_secs(5));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let keepalive = keepalive.with_retries(3);
    let _ = sock.set_tcp_keepalive(&keepalive);
    #[cfg(target_os = "linux")]
    let _ = sock.set_tcp_user_timeout(Some(timeout));
    #[cfg(not(target_os = "linux"))]
    let _ = timeout;
}

async fn run_replication_session(
    starter: &ReplicaStarter,
    host: &str,
    port: u16,
    my_generation: u64,
    verbose: bool,
) -> Result<SessionEnd, SessionError> {
    let ReplicaStarter {
        store,
        index_store,
        dict_store,
        wait_table,
        ts_index,
        config,
        compaction_tx,
        repl_state,
        ..
    } = starter;

    if test_link_down() {
        tokio::time::sleep(Duration::from_millis(100)).await;
        return Err(SessionError::Link(
            "no link to the master (KIVIDB_TEST_REPLICA_LINK_DOWN)".into(),
        ));
    }
    let timeout = repl_state.repl_timeout();
    let upstream = SlaveUpstreamGuard::connect(repl_state, my_generation);

    // `[::1]:6379`: an IPv6 master's address in brackets.
    let addr = crate::config::host_port(host, port);
    let stream = guarded(
        TcpStream::connect(&addr),
        timeout,
        repl_state,
        my_generation,
        "connect",
    )
    .await?;
    stream.set_nodelay(true)?;
    tune_replication_socket(&stream, timeout);
    // How the link is listed among this node's clients, once it streams.
    let link_addrs = (
        stream
            .peer_addr()
            .map_or_else(|_| addr.clone(), |a| a.to_string()),
        stream
            .local_addr()
            .map(|a| a.to_string())
            .unwrap_or_default(),
    );

    // Over TLS with `tls-replication` (or `tls-cluster`): see `node_tls`.
    type Reader = Box<dyn tokio::io::AsyncRead + Unpin + Send>;
    type Writer = Box<dyn tokio::io::AsyncWrite + Unpin + Send>;
    let (reader, mut writer): (Reader, Writer) = if crate::node_tls::replication() {
        let tls = guarded(
            crate::node_tls::connect_async(host, stream),
            timeout,
            repl_state,
            my_generation,
            "TLS handshake",
        )
        .await?;
        let (r, w) = tokio::io::split(tls);
        (Box::new(r), Box::new(w))
    } else {
        let (r, w) = stream.into_split();
        (Box::new(r), Box::new(w))
    };
    let mut reader = BufReader::new(reader);

    // ── Phase 0: AUTH, when the master requires it ───────────────────────
    let (master_user, master_auth) = repl_state.master_credentials();
    if !master_auth.is_empty() {
        // As the default user when no user is given: `AUTH <password>`
        // is refused by a master that has no password (#135).
        let user = if master_user.is_empty() {
            "default"
        } else {
            master_user.as_str()
        };
        let parts = vec!["AUTH", user, master_auth.as_str()];
        send_command(&mut writer, &parts).await?;
        let reply = guarded(
            read_line(&mut reader),
            timeout,
            repl_state,
            my_generation,
            "AUTH",
        )
        .await?;
        if !reply.starts_with("+OK") {
            return Err(SessionError::Link(format!(
                "master rejected AUTH: {}",
                reply.trim_start_matches('-')
            )));
        }
    }

    // ── Phase 1: PING ────────────────────────────────────────────────────
    crate::server::write_whole(&mut writer, b"*1\r\n$4\r\nPING\r\n").await?;
    let pong = guarded(
        read_line(&mut reader),
        timeout,
        repl_state,
        my_generation,
        "PING",
    )
    .await?;
    if pong.starts_with("-NOAUTH") {
        return Err(SessionError::Link(
            "master requires authentication — set `masterauth` (and `masteruser` for an ACL \
             user) on this replica"
                .into(),
        ));
    }
    if !pong.starts_with("+PONG") && !pong.starts_with("$4") {
        return Err(SessionError::Link(format!("expected PONG, got: {pong}")));
    }
    // If the master sent a bulk PONG ($4\r\nPONG), consume the second line
    if pong.starts_with("$4") {
        let _ = guarded(
            read_line(&mut reader),
            timeout,
            repl_state,
            my_generation,
            "PING",
        )
        .await?;
    }

    // ── Phase 2: REPLCONF listening-port ────────────────────────────────
    // The port clients reach *this* node on, so the master's `INFO` and `ROLE`
    // list the replica by an address someone can actually connect to rather
    // than this connection's ephemeral source port. As in Redis, that is the
    // TLS port when the replica replicates over TLS, and it is when there is
    // no plaintext port (port 0); otherwise the plaintext port. Both as they
    // are now: `CONFIG SET` moves them.
    let listening_port = if config.replica_announced_port != 0 {
        config.replica_announced_port
    } else {
        use crate::listen::{Kind, current_port, server_of};
        let plain = current_port(server_of(config), Kind::Plain);
        let tls = current_port(server_of(config), Kind::Tls);
        if tls != 0 && (plain == 0 || crate::node_tls::replication()) {
            tls
        } else {
            plain
        }
    };
    send_command(
        &mut writer,
        &["REPLCONF", "listening-port", &listening_port.to_string()],
    )
    .await?;
    expect_ok(
        &mut reader,
        "REPLCONF listening-port",
        timeout,
        repl_state,
        my_generation,
    )
    .await?;

    // ── Phase 2a: REPLCONF ip-address ───────────────────────────────────
    // A refusal does not end the link, as in Redis.
    let announce_ip = repl_state.replica_announce_ip();
    if !announce_ip.is_empty() {
        send_command(&mut writer, &["REPLCONF", "ip-address", &announce_ip]).await?;
        let reply = guarded(
            read_line(&mut reader),
            timeout,
            repl_state,
            my_generation,
            "REPLCONF ip-address",
        )
        .await?;
        if let Some(why) = reply.strip_prefix('-') {
            log_warn!("Replication: The master refused REPLCONF ip-address: {why}");
        }
    }

    // ── Phase 2b: REPLCONF node-id ──────────────────────────────────────
    // In cluster mode, this node's cluster id: the master tells its replicas'
    // links apart by it, whatever address and port they come from (NAT, an
    // announced address, TLS). Any answer is taken: a master of an earlier
    // release answers +OK to every option, and matches links by address.
    if let Some(node_id) = repl_state.my_node_id() {
        send_command(&mut writer, &["REPLCONF", "node-id", &node_id]).await?;
        guarded(
            read_line(&mut reader),
            timeout,
            repl_state,
            my_generation,
            "REPLCONF node-id",
        )
        .await?;
    }

    // ── Phase 2c: REPLCONF run-id ───────────────────────────────────────
    // This process's run id: the master counts the links of one replica
    // (its run id and the port it announced) as one replica, the newest
    // taking the others' place, whatever address they come from. Any answer is taken, as for `node-id`.
    send_command(
        &mut writer,
        &["REPLCONF", "run-id", crate::stats::RUN_ID.as_str()],
    )
    .await?;
    guarded(
        read_line(&mut reader),
        timeout,
        repl_state,
        my_generation,
        "REPLCONF run-id",
    )
    .await?;

    // ── Phase 3: REPLCONF capa psync2 ───────────────────────────────────
    send_command(&mut writer, &["REPLCONF", "capa", "psync2"]).await?;
    expect_ok(
        &mut reader,
        "REPLCONF capa",
        timeout,
        repl_state,
        my_generation,
    )
    .await?;

    // ── Phase 3b: which release the master is ───────────────────────────
    // A `FT.DROPINDEX … DD` in the stream is run as the master that sent it
    // ran it: a 1.2.0 release candidate deleted the documents and left each
    // replica to delete its own; 1.1 and before kept them (see
    // `replication::dd_deleted_by`). Releases since send the deletes and
    // never `DD`. A master that does not say is taken to have kept them.
    send_command(&mut writer, &["INFO", "server"]).await?;
    let head = guarded(
        read_line(&mut reader),
        timeout,
        repl_state,
        my_generation,
        "INFO server",
    )
    .await?;
    let mut master_info = None;
    if let Some(len) = head.strip_prefix('$').and_then(|n| n.parse::<usize>().ok()) {
        let len = len
            .checked_add(2)
            .ok_or_else(|| SessionError::Link(format!("INFO server: bad reply length: {head}")))?;
        let mut body = Vec::new();
        while body.len() < len {
            let filled = body.len();
            more_room(&mut body, len).map_err(|_| {
                SessionError::Link(format!("INFO server: no memory for {len} bytes"))
            })?;
            guarded(
                reader.read_exact(&mut body[filled..]),
                timeout,
                repl_state,
                my_generation,
                "INFO server",
            )
            .await?;
        }
        master_info = Some(String::from_utf8_lossy(&body).into_owned());
    }
    let master_version = master_info.as_deref().and_then(|info| {
        info.lines()
            .find_map(|line| line.strip_prefix("kividb_version:"))
            .map(|version| version.trim().to_string())
    });
    // Asked only of a master whose `PSYNC` reply does not say.
    let info_keeps_vset_quant = crate::replication::vset_quant_kept_by(master_info.as_deref());
    // Unknown again until this master's `PSYNC` reply.
    repl_state
        .master_keeps_vset_quant
        .store(false, Ordering::Relaxed);
    repl_state.master_dd_deletes.store(
        master_version
            .as_deref()
            .is_some_and(crate::replication::dd_deleted_by),
        std::sync::atomic::Ordering::Relaxed,
    );
    // Whether the master sends a `DEL` for every key it expires (KiviDB
    // since 1.1.3, Redis always). One that does not (1.1.2 and before) is
    // followed as replicas followed every master before 1.1.3: this node
    // expires keys by its own clock, and deletes them here only (a replica
    // propagates nothing). Otherwise none it expired would ever go (#231).
    let propagates = crate::replication::expiry_propagated_by(master_info.as_deref());
    let master_uptime = master_info
        .as_deref()
        .and_then(crate::replication::uptime_in);
    if !propagates {
        log_info!(
            "Replication: The master (KiviDB {}) does not send the deletion of the keys it \
             expires: this replica expires keys itself while it follows it",
            master_version.as_deref().unwrap_or("?")
        );
        repl_state.expiry_sweep_owed.store(true, Ordering::Relaxed);
    } else if master_info.is_none() {
        log_info!(
            "Replication: The master did not answer INFO server: it is taken to send the \
             deletion of every key it expires, and this replica expires none itself"
        );
    }
    repl_state
        .master_propagates_expiry
        .store(propagates, Ordering::Relaxed);
    // The same for hash fields. A master that sends none (KiviDB 1.2.0 and
    // before, or one that did not answer) is followed as before: this node
    // expires fields by its own clock.
    let propagates_fields = crate::replication::field_expiry_propagated_by(master_info.as_deref());
    if !propagates_fields {
        log_info!(
            "Replication: The master does not say it sends the deletion of the hash fields it \
             expires: this replica expires hash fields itself while it follows it"
        );
        repl_state
            .field_expiry_sweep_owed
            .store(true, Ordering::Relaxed);
    }
    repl_state
        .master_propagates_field_expiry
        .store(propagates_fields, Ordering::Relaxed);

    // ── Phase 4: PSYNC ───────────────────────────────────────────────────
    // If this node's dataset is a known position in a master's stream — it
    // was following one and lost the connection, or was restarted cleanly —
    // ask for the stream from there. The master continues if it is that
    // master and still has what follows in its backlog; otherwise it answers
    // with a full resync, exactly as it does to `PSYNC ? -1`.
    //
    // A master that cannot continue may offer the fingerprint of its dataset
    // instead (see `replication::digest`): if this node's dataset has the
    // same one, it holds exactly what that master started with, and asks to
    // be continued from there. Masters that do not know the capability
    // answer it with an error, which is fine.
    //
    // And a master that came back without its dataset says so
    // (`+LOSTDATA <its node id>`) to a replica that takes that word, instead
    // of offering a sync: see `ClusterState::check_dataset_at_start`.
    //
    // And the imports a cluster master has under way (`slot-imports`,
    // #741), unless a test has this node act as an earlier release.
    //
    // And that it reads a compressed snapshot (`kdb-blocks`, #879), which a
    // master of 1.2 or earlier does not know, and passes over.
    //
    // And that it passes over empty lines while it waits (`empty-lines`).
    let mut capas = vec![
        "REPLCONF",
        "capa",
        "dataset-digest",
        "capa",
        "lost-data",
        "capa",
        "vset-quant",
        "capa",
        crate::replication::KDB_BLOCKS_CAPA,
        "capa",
        crate::replication::EMPTY_LINES_CAPA,
    ];
    if !crate::replication::hides_slot_imports_capability() {
        capas.extend(["capa", crate::replication::SLOT_IMPORTS_CAPA]);
    }
    send_command(&mut writer, &capas).await?;
    let _ = guarded(
        read_line(&mut reader),
        timeout,
        repl_state,
        my_generation,
        "REPLCONF capa dataset-digest",
    )
    .await?;
    // Where this node's dataset stands, kept aside: `resume` below may be
    // replaced by what a fingerprint offer leads to.
    let held = repl_state.resync_point.lock().clone();
    let mut resume = held.clone();
    let (ask_id, ask_offset) = match &resume {
        Some(point) => (point.repl_id.clone(), (point.offset + 1).to_string()),
        None => ("?".to_string(), "-1".to_string()),
    };
    send_command(&mut writer, &["PSYNC", &ask_id, &ask_offset]).await?;
    // The master takes its cut before replying, which on a large dataset is
    // not instant. Redis sends empty lines meanwhile (`read_awaited_line`);
    // a master that sends nothing is bounded by the same timeout.
    let mut fullresync =
        read_awaited_line(&mut reader, timeout, repl_state, my_generation, "PSYNC").await?;
    // The master lost its dataset in a restart. If this node holds what it
    // had, this node takes over from it (the master serves nothing until
    // then); otherwise it says it has nothing to keep by asking again, and
    // is sent the master's dataset as usual.
    if let Some(node) = fullresync.trim().strip_prefix("+LOSTDATA ") {
        let node = node.trim().to_string();
        let local_keys = count_keys(store);
        let ours = repl_state
            .stream_origin()
            .is_none_or(|origin| origin == node);
        if local_keys > 0 && ours && repl_state.full_sync_guard() != FullSyncGuard::Off {
            let reason = format!(
                "the master lost its dataset in a restart, and this replica holds {local_keys} \
                 keys of it"
            );
            let reason = if repl_state.request_take_over(&node, &reason) {
                format!("{reason}; taking over from it")
            } else {
                reason
            };
            return Err(SessionError::TakingOver(reason));
        }
        send_command(&mut writer, &["PSYNC", "?", "-1"]).await?;
        resume = None;
        fullresync =
            read_awaited_line(&mut reader, timeout, repl_state, my_generation, "PSYNC").await?;
    }
    if let Some(offer) = fullresync.trim().strip_prefix("+DIGEST ") {
        let mut parts = offer.split_whitespace();
        let offered = parts.next().map(str::to_string).zip(
            parts
                .next()
                .and_then(|hex| u64::from_str_radix(hex, 16).ok()),
        );
        let ours = {
            let store = store.clone();
            use crate::replication::digest::{TO_COMPARE, dataset_digest};
            let digest =
                crate::cpus::spawn_blocking(move || dataset_digest(&store, TO_COMPARE)).await;
            match digest {
                Ok(Ok(digest)) => Some(digest),
                Ok(Err(e)) => {
                    log_info!("Replication: This dataset has no fingerprint to compare: {e}");
                    None
                }
                Err(_) => None,
            }
        };
        let (ask_id, ask_offset) = match offered {
            Some((id, digest)) if ours == Some(digest) && id.len() == 40 => {
                log_info!(
                    "Replication: This dataset is the master's at the start of its stream {id} \
                     — asking to be continued from there"
                );
                resume = Some(crate::replication::ResyncPoint {
                    repl_id: id.clone(),
                    offset: 0,
                    db: 0,
                });
                (id, "1".to_string())
            }
            _ => {
                resume = None;
                ("?".to_string(), "-1".to_string())
            }
        };
        send_command(&mut writer, &["PSYNC", &ask_id, &ask_offset]).await?;
        fullresync =
            read_awaited_line(&mut reader, timeout, repl_state, my_generation, "PSYNC").await?;
    }
    let tok: Vec<&str> = fullresync.split_whitespace().collect();
    let cmd0 = tok
        .first()
        .map(|s| s.trim_start_matches('+').to_ascii_uppercase())
        .unwrap_or_default();
    // Before any of the stream is applied, logged or recorded.
    let keeps_vset_quant = if crate::replication::psync_reply_keeps_vset_quant(&fullresync) {
        true
    } else {
        let syncs = cmd0 == "FULLRESYNC" || cmd0 == "CONTINUE";
        if syncs && !info_keeps_vset_quant {
            log_info!(
                "Replication: The master (KiviDB {}) did not offer vset-quant: this replica \
                 stores its vector sets as f32, as an older master did",
                master_version
                    .as_deref()
                    .unwrap_or("?, no INFO server answer")
            );
        }
        info_keeps_vset_quant
    };
    repl_state
        .master_keeps_vset_quant
        .store(keeps_vset_quant, Ordering::Relaxed);
    // What this node knew of its master's slot imports holds for this
    // session only if the master tells of them, and the dataset is not
    // replaced (#741).
    let marked = !crate::replication::hides_slot_imports_capability()
        && crate::replication::psync_reply_has_slot_imports(&fullresync);
    if cmd0 == "FULLRESYNC" || cmd0 == "CONTINUE" {
        repl_state.slot_imports_event(crate::replication::SlotImportsEvent::Session {
            marked,
            full: cmd0 == "FULLRESYNC",
        });
    }
    // A dataset sent in full by a master that sends the markers is followed
    // by them: its claim of its slots (if it keeps one), then its imports.
    // Nothing is acknowledged until the first marker after the dataset has
    // been read (the claim comes first when there is one): an
    // acknowledgement of the dataset's writes then comes from a replica that
    // holds the claim too.
    let mut ack_held = marked && cmd0 == "FULLRESYNC";

    // The stream as it will be read below: what has arrived and is not yet
    // applied, how many bytes have arrived in all, and which database the
    // next command is for.
    let mut repl_buf: Vec<u8> = Vec::with_capacity(4096);
    let mut temp = [0u8; 16 * 1024];
    let mut selected_db = 0usize;
    let mut offset: u64;

    if cmd0 == "CONTINUE" {
        let Some(point) = resume else {
            return Err(SessionError::Link(
                "master answered +CONTINUE to a request for a full resync".into(),
            ));
        };
        selected_db = point.db;
        let prelude_len = {
            let buffered = reader.buffer();
            let len = buffered.len();
            repl_buf.extend_from_slice(buffered);
            reader.consume(len);
            len
        };
        offset = point.offset + prelude_len as u64;
        // A master that was this one's sibling, promoted since, continues
        // the old stream under its own id; so does one a dataset digest
        // says this node is at the start of, under the id it announces —
        // the id a replica that asked `PSYNC ? -1` had nothing kept of at
        // all. Either way, what is kept as where this dataset stands is
        // that stream's id, and the place it is continued from (#109).
        //
        // Under the lock `become_master` takes to read where the stream
        // stood, the generation checked in it: the reply can have arrived
        // after this node stopped being a replica (`REPLICAOF NO ONE`, a
        // failover), `guarded` having last looked before the await. Then
        // the point this would write is not this node's to keep.
        if let Some(id) = tok.get(1).filter(|id| id.len() == 40) {
            let _applying = repl_state.apply_lock.lock();
            if repl_state.generation() != my_generation {
                return Ok(SessionEnd::Superseded);
            }
            let old = repl_state.resync_point.lock().clone();
            if let Some(old) = old.as_ref().filter(|p| p.repl_id != *id) {
                log_info!("Replication: The master continues {} as {id}", old.repl_id);
            }
            repl_state.set_resync_point(Some(crate::replication::ResyncPoint {
                repl_id: id.to_string(),
                offset: point.offset,
                db: point.db,
            }));
        }
        repl_state.set_stream_origin(repl_state.cluster_master_node());
        log_info!(
            "Replication: Partial resync: continuing from offset {} — no dataset transfer",
            point.offset
        );
        // This dataset may hold keys that went past their time under a
        // master that sent no `DEL`s (a release before 1.1.3, followed by
        // this node or by the one that wrote what it loaded at startup):
        // this master, which does send them, will never send theirs. Before
        // anything of its stream is applied (its writes find the keys as
        // they are here), the keys whose time ended before this master
        // started are deleted. A later one is its to expire: it was alive
        // at its start, and its `DEL` comes in the stream. Only this node's
        // clock is read, against the master's uptime: no clock of the
        // master's. The uptime is whole seconds, rounded down: a second
        // more is taken off.
        if propagates && repl_state.expiry_sweep_owed.load(Ordering::Relaxed) {
            match master_uptime {
                Some(uptime) => {
                    let before = crate::commands::helpers::now_ms()
                        .saturating_sub(uptime.saturating_add(1).saturating_mul(1000));
                    let (store, index_store) = (Arc::clone(store), Arc::clone(index_store));
                    let deleted = crate::cpus::spawn_blocking(move || {
                        crate::commands::helpers::expire_keys_due_before(
                            &store,
                            &index_store,
                            before,
                        )
                    })
                    .await
                    .unwrap_or(0);
                    if deleted > 0 {
                        log_info!(
                            "Replication: Deleted {deleted} keys that expired before the master \
                             started, which no master would have sent the deletion of"
                        );
                    }
                    repl_state.expiry_sweep_owed.store(false, Ordering::Relaxed);
                }
                None => log_info!(
                    "Replication: The master did not say how long it has been up: keys \
                     already past their time are left for its deletions"
                ),
            }
        }
        // The same for hash fields past their deadline.
        if propagates_fields
            && repl_state.field_expiry_sweep_owed.load(Ordering::Relaxed)
            && let Some(uptime) = master_uptime
        {
            let before = crate::commands::helpers::now_ms()
                .saturating_sub(uptime.saturating_add(1).saturating_mul(1000));
            let store = Arc::clone(store);
            let index_store = Arc::clone(index_store);
            let (removed, all) = crate::cpus::spawn_blocking(move || {
                crate::field_expiry::expire_fields_due_before(&store, &index_store, before)
            })
            .await
            .unwrap_or((0, false));
            if removed > 0 {
                log_info!(
                    "Replication: Removed {removed} hash fields whose deadline passed before \
                     the master started, which no master would have sent the deletion of"
                );
            }
            // Not a write of the stream before all of them are gone: one of such a
            // field would find it there, and its master's did not. Again when the
            // link is, from where it was.
            if !all {
                return Err(SessionError::Link(
                    "fields past their deadline could not be read from disk to be removed".into(),
                ));
            }
            repl_state
                .field_expiry_sweep_owed
                .store(false, Ordering::Relaxed);
        }
    } else {
        if tok.len() < 3 || cmd0 != "FULLRESYNC" {
            return Err(SessionError::Link(format!(
                "expected +FULLRESYNC or +CONTINUE, got: {fullresync}"
            )));
        }
        let master_repl_id = tok[1].to_string();
        let master_offset: u64 = tok[2].parse().map_err(|_| {
            format!(
                "expected numeric replication offset after FULLRESYNC, got `{}`",
                tok[2]
            )
        })?;
        if verbose {
            log_info!("Replication: Full resync from {master_repl_id} offset={master_offset}");
        }
        // A node standing to replace its master, or that the cluster has
        // made a master already, takes no dataset from it. Looked at again
        // before the dataset is touched, below, with the lock a promotion
        // claims its slots under.
        if let Some(why) = repl_state.cluster_promoting() {
            return Err(SessionError::TakingOver(why.to_string()));
        }
        upstream.mark_syncing();
        // From here until it has loaded the payload and streamed, this node
        // does not stand for election: it may soon hold part of the
        // master's dataset, or none of it.
        // Put back as it was if the sync ends before the dataset is touched.
        let mut started = FullSyncStart::begin(repl_state, my_generation);
        // The node this replica's dataset came from, the master the cluster
        // has it follow, under a replication id whose stream does not
        // continue the one this dataset is a position in (or with no
        // position known): it restarted without that stream. A dataset
        // much smaller than this one is then not this one's successor,
        // whatever the guard's mode, and however long this replica was cut
        // off; see `full_sync_refusal_with`. A master flushed on purpose
        // keeps its replication id, and the replica goes on following it. Such a
        // refusal also has this replica take over, but only from a master
        // that cannot have served writes of its own since: see
        // `may_take_over`. Otherwise it is left to an operator.
        let master_node = repl_state.cluster_master_node();
        let take_over = may_take_over(
            started.in_step_ms,
            crate::replication::unix_ms(),
            repl_state.repl_timeout().as_millis() as u64,
            master_uptime,
        );
        let lost = LostHistory::of(
            master_node,
            repl_state.stream_origin(),
            held.as_ref().map(|point| point.repl_id.as_str()),
            &master_repl_id,
            take_over,
        );

        // ── Phase 5: Receive the payload ─────────────────────────────────────
        // Format: $<len>\r\n<len bytes>
        // Note: no trailing \r\n after the payload (unlike normal bulk strings)
        // Redis sends it once its snapshot is made, and empty lines until then.
        let rdb_header = read_awaited_line(
            &mut reader,
            timeout,
            repl_state,
            my_generation,
            "payload header",
        )
        .await?;
        if !rdb_header.starts_with('$') {
            return Err(SessionError::Link(format!(
                "expected payload bulk header, got: {rdb_header}"
            )));
        }
        let rdb_len: usize = rdb_header[1..]
            .trim()
            .parse()
            .map_err(|_| format!("bad payload length: {rdb_header}"))?;
        if verbose {
            log_info!("Replication: Receiving full-sync payload ({rdb_len} bytes)...");
        }

        // Read in pieces so the timeout measures *silence*, not total transfer
        // time: a large payload on a slow link is fine, a stalled one is not.
        // Its memory is readied as the payload arrives (see `more_room`).
        let mut rdb_bytes = Vec::new();
        let mut filled = 0usize;
        while filled < rdb_len {
            if filled == rdb_bytes.len() {
                more_room(&mut rdb_bytes, rdb_len).map_err(|_| {
                    SessionError::Link(format!(
                        "no memory for a {rdb_len}-byte payload, {filled} bytes into it"
                    ))
                })?;
            }
            let n = guarded(
                reader.read(&mut rdb_bytes[filled..]),
                timeout,
                repl_state,
                my_generation,
                "payload",
            )
            .await?;
            if n == 0 {
                return Err(SessionError::Link(format!(
                    "master closed the connection {filled} bytes into a {rdb_len}-byte payload"
                )));
            }
            filled += n;
            crate::stats::TOTAL_NET_REPL_INPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
            repl_state.note_master_io();
        }

        // ── Phase 6: Load into staging, check, swap ──────────────────────────
        // Nothing below touches the live dataset until the payload has parsed
        // completely and the guard has passed. A payload that fails to parse used
        // to be logged and then treated as an empty dataset, which was swapped in
        // over the live one.
        //
        // `repl-diskless-load` decides what happens to the old dataset meanwhile.
        // Kept until the new one is loaded (`swapdb`), a full resync needs memory
        // for two datasets — a replica sized for one is killed for it, on every
        // restart. Dropped first (the default, as in Redis), it needs memory for
        // one.
        //
        // Dropping first is done only for a payload that has been *read through
        // to the end* (`verify_snapshot`): every key and value parsed, nothing
        // kept. A transfer the master did not finish never gets this far — the
        // read above fails — and a payload that cannot be read is found out
        // here, with the old dataset still in place. Either way the replica
        // carries on serving what it had. (v1.0.4 did not: a full sync that
        // failed part-way left the replica with no keys at all.)
        // The last look at the epoch before the live dataset is touched, and
        // the lock that keeps the epoch from changing until the master's
        // dataset is in place (see `ReplState::dataset_commit`). A session
        // superseded by a promotion or a re-point stops here, with the local
        // dataset as it was.
        let commit = repl_state.dataset_commit.lock();
        if repl_state.generation() != my_generation || !repl_state.is_slave() {
            return Err(SessionError::Superseded);
        }
        if let Some(why) = repl_state.cluster_promoting() {
            return Err(SessionError::TakingOver(why.to_string()));
        }
        crate::aof::failpoint("full-sync-commit");
        let local_keys = count_keys(store);
        let is_kdb = crate::snapshot::blocks::is_kdb(&rdb_bytes);
        if crate::snapshot::blocks::is_compressed(&rdb_bytes) {
            log_info!(
                "Replication: the master sent a compressed snapshot of {} bytes (kdb-blocks)",
                rdb_bytes.len()
            );
        }
        let verified_keys =
            if local_keys > 0 && is_kdb && repl_state.flush_before_load.load(Ordering::Relaxed) {
                Some(
                    crate::snapshot::verify_snapshot(rdb_bytes.as_slice()).map_err(|e| {
                        payload_refusal(e, |e| {
                            format!(
                                "full-sync payload is not a valid KDB image ({e}); the local \
                                 dataset is untouched"
                            )
                        })
                    })?,
                )
            } else {
                None
            };
        // Cleared when this guard drops, so an error anywhere below cannot leave
        // the replica answering `LOADING` forever.
        let syncing;
        let staged = match verified_keys {
            Some(incoming_keys) => {
                guard_full_sync(repl_state, local_keys, incoming_keys, &lost)?;
                started.dataset_touched();
                // The dataset is about to be replaced: it is no position in
                // any stream until the new one is in.
                repl_state.set_resync_point(None);
                syncing = SyncInProgress::begin(repl_state);
                repl_state.dataset_replacing.store(true, Ordering::SeqCst);
                {
                    let _cut = crate::write_gate::cut();
                    let empty = store::new_store(config.databases);
                    touch_watches_of_replaced(store, &empty);
                    store::swap_kv_with_staging(store, &empty);
                    crate::aof::log_superseded();
                    index_store.write().clear();
                    dict_store.write().clear();
                    ts_index.write().clear();
                    wait_table.clear();
                    // `empty` now holds the old dataset, and takes it with
                    // it.
                }
                crate::commands::memory::purge_allocator();
                log_warn!(
                    "Replication: Dropped the {local_keys} local keys before loading {incoming_keys} \
                     from the master"
                );
                if let Some(delay) = test_load_delay() {
                    std::thread::sleep(delay);
                }
                // A test's load that does not complete, the dataset dropped.
                if crate::aof::injected_failure("full-sync-load") {
                    return Err(SessionError::Link(
                        "full sync: the load failed (test failpoint full-sync-load)".to_string(),
                    ));
                }
                load_full_sync_payload(&rdb_bytes, config.databases)?
            }
            None => {
                let staged = load_full_sync_payload(&rdb_bytes, config.databases)?;
                guard_full_sync(repl_state, local_keys, staged.keys, &lost)?;
                repl_state.set_resync_point(None);
                syncing = SyncInProgress::begin(repl_state);
                staged
            }
        };
        drop(rdb_bytes);

        // The master's libraries, in place of this node's, before the dataset
        // is: a failure here leaves the dataset as it was, and the master's
        // command stream, which may call them, comes after.
        crate::snapshot::restore_functions(staged.functions)
            .map_err(|e| SessionError::Link(format!("full sync: {e}")))?;
        // The live dataset is replaced from here (already dropped, with
        // `repl-diskless-load` dropping it first).
        started.dataset_touched();
        // Before writes are held, as some may have to be read from disk.
        let ts_labels = crate::store::ts_labels(&staged.store)
            .map_err(|e| SessionError::Link(format!("full sync: {e}")))?;
        {
            // Stop the world for the swap, the same way a checkpoint does, so a
            // local AOF record cannot straddle it.
            let _cut = crate::write_gate::cut();
            touch_watches_of_replaced(store, &staged.store);
            store::swap_kv_with_staging(store, &staged.store);
            // Its links are the master's: with rules kept as 1.1 kept them,
            // this node links them if it is promoted, and writes no image
            // that says they are as written.
            crate::snapshot::note_dataset_links(staged.ts_links);
            // The open log is of the dataset this replaced (#350).
            crate::aof::log_superseded();
            index_store.write().clear();
            dict_store.write().clear();
            *ts_index.write() = ts_labels;
            wait_table.clear();
        }
        // The node now holds exactly the master's snapshot, not a dataset
        // in part. It may be promoted by hand (`CLUSTER FAILOVER`,
        // `TAKEOVER`) should the master be lost before it streams, once any
        // search indexes are rebuilt (`rebuilding_indexes`), and stands in an
        // automatic election only by the age rule: `in_step_ms` stays 0 until
        // it has streamed. Only the moments between a dataset dropped first
        // and the master's loaded in its place (`repl-diskless-load` dropping
        // first) leave the flag set.
        repl_state
            .full_sync_unfinished
            .store(false, Ordering::SeqCst);
        repl_state.dataset_replacing.store(false, Ordering::SeqCst);
        // The hashes with field TTLs are the ones just received.
        crate::field_expiry::rescan(store);
        *repl_state.last_sync_refusal.write() = None;
        log_info!(
            "Replication: Full sync loaded: {} keys ({} with a TTL), replacing {local_keys} local keys",
            staged.keys,
            staged.keys_with_ttl
        );
        // The swap dropped the entire previous dataset. Those are small allocations
        // that glibc parks in its arenas, so without this the replica keeps the old
        // dataset's footprint resident on top of the new one.
        drop(staged.store);
        crate::commands::memory::purge_allocator();

        // ── Phase 7: Command stream ──────────────────────────────────────────
        // After the payload the master sends a continuous stream of RESP-encoded
        // write commands. Anything already buffered behind the payload is the
        // start of that stream and counts toward the offset.
        let prelude_len = {
            let buffered = reader.buffer();
            let len = buffered.len();
            repl_buf.extend_from_slice(buffered);
            reader.consume(len);
            len
        };
        offset = master_offset.saturating_add(prelude_len as u64);
        // The dataset now in place is the master's at `master_offset`; nothing
        // of the stream has been applied to it yet.
        repl_state.set_resync_point(Some(crate::replication::ResyncPoint {
            repl_id: master_repl_id.clone(),
            offset: master_offset,
            db: 0,
        }));
        // Nothing before this offset is continuable; an older watermark is another numbering.
        repl_state
            .vset_quant_dropped_until
            .store(master_offset, Ordering::Relaxed);
        repl_state
            .full_sync_base
            .store(master_offset, Ordering::Relaxed);
        repl_state.set_stream_origin(repl_state.cluster_master_node());
        // Every key in it that this master expires is sent as a `DEL`, if
        // it sends them at all: nothing is left for a sweep.
        if propagates {
            repl_state.expiry_sweep_owed.store(false, Ordering::Relaxed);
        }
        if propagates_fields {
            repl_state
                .field_expiry_sweep_owed
                .store(false, Ordering::Relaxed);
        }
        // No promotion until the search indexes are rebuilt: counted before
        // the commit lock is let go, so that a promotion (a `TAKEOVER`, an
        // election) that takes it next finds the rebuild, and counted off
        // when what is handed to the rebuild's thread is dropped, whether
        // the rebuild ran or not, and whether or not this session is still
        // there.
        struct Rebuilding(Arc<ReplState>);
        impl Drop for Rebuilding {
            fn drop(&mut self) {
                self.0.rebuilding_indexes.fetch_sub(1, Ordering::SeqCst);
                log_info!("Replication: Search indexes rebuilt after the full sync");
            }
        }
        let rebuilding = (!staged.index_schemas.is_empty()).then(|| {
            repl_state.rebuilding_indexes.fetch_add(1, Ordering::SeqCst);
            Rebuilding(Arc::clone(repl_state))
        });
        // The dataset is the master's from here on; a promotion now finds it
        // whole and stops this session at its next look at the epoch.
        drop(commit);

        // Rebuild what the payload describes but does not contain: search indexes
        // are sent as definitions and rebuilt here from the values. That can take
        // a while, so the socket is drained into `repl_buf` meanwhile — otherwise
        // the master's queue for this replica grows until it is evicted for
        // falling behind, and the resync starts over.
        crate::vector::restore_dictionaries(index_store, staged.dictionaries);
        if let Some(rebuilding) = rebuilding {
            let schemas = staged.index_schemas;
            let orders = staged.document_orders;
            let store_bg = Arc::clone(store);
            let index_bg = Arc::clone(index_store);
            log_info!(
                "Replication: Rebuilding {} search index(es) from the synced dataset",
                schemas.len()
            );
            let rebuild = crate::cpus::spawn_blocking(move || {
                let _rebuilding = rebuilding;
                crate::vector::register_index_schemas(
                    &index_bg,
                    &schemas,
                    &std::collections::HashMap::new(),
                );
                // The master's order of the documents, which the rebuild gives
                // them.
                crate::vector::restore_document_orders(&index_bg, orders);
                for schema in &schemas {
                    let def = match index_bg.read().get(&schema.name) {
                        Some(d) => d.clone(),
                        None => continue,
                    };
                    let db_i = def.db_index.min(store_bg.len().saturating_sub(1));
                    crate::vector::backfill_from_db(&store_bg[db_i], &def);
                }
            });
            tokio::pin!(rebuild);
            loop {
                tokio::select! {
                    res = &mut rebuild => {
                        if let Err(e) = res {
                            log_error!("Replication: index rebuild after full sync failed: {e}");
                        }
                        break;
                    }
                    res = reader.get_mut().read(&mut temp) => {
                        let n = res?;
                        if n == 0 {
                            return Ok(SessionEnd::MasterClosed);
                        }
                        repl_buf.extend_from_slice(&temp[..n]);
                        offset += n as u64;
                        crate::stats::TOTAL_NET_REPL_INPUT_BYTES
                            .fetch_add(n as u64, Ordering::Relaxed);
                        repl_state.note_master_io();
                    }
                }
            }
        }

        drop(syncing);

        // Rebase this node's AOF onto the dataset we just received.
        //
        // A full resync replaces the entire store. The AOF does not follow: left
        // alone it would hold whatever this node logged *before* the resync, and
        // the incoming stream would then append on top of it — a log that replays
        // to a dataset this node never had. On a first-time replica the failure is
        // the mirror image: the AOF holds only the stream, and none of the keys the
        // payload delivered, so replaying it loses everything that existed at sync
        // time.
        //
        // Checkpoint writes dump.kdb and resets the AOF to an empty delta, which is
        // what dump-then-AOF recovery expects. The stream then appends onto that
        // delta.
        //
        // Done before entering the stream, not concurrently with it: the swap
        // discards whatever is queued for the writer (correct only while writes are
        // quiesced), so the stream must not be appending yet.
        if crate::aof::AOF_ENABLED.load(Ordering::Relaxed) {
            let store_for_rewrite = Arc::clone(store);
            let index_for_rewrite = Arc::clone(index_store);
            let repl_state_for_rewrite = Arc::clone(repl_state);
            log_info!("Replication: AOF is on — rebasing it onto the synced dataset");
            // A test makes the rebase fail while `inject.replica-aof-rebase`
            // is in the data directory.
            let injected = crate::aof::injected_failure_for_now("replica-aof-rebase");
            let rebased = crate::cpus::spawn_blocking(move || {
                if injected {
                    return Err(std::io::Error::other("failed by a test"));
                }
                crate::replication::save_dataset(
                    &store_for_rewrite,
                    &index_for_rewrite,
                    &repl_state_for_rewrite,
                )
            })
            .await;
            if !matches!(rebased, Ok(Ok(()))) {
                // The stream is about to append to an AOF that does not describe
                // the synced dataset. Say so loudly rather than log onto a base
                // that was never rebased; and while acknowledgements wait for
                // the AOF, acknowledge nothing of the stream until a checkpoint
                // has written the dataset out (see `AckPoint`).
                crate::aof::log_set_apart();
                log_error!(
                    "Replication: post-sync AOF rebase failed ({rebased:?}); this replica's AOF \
                 does not match its dataset — run BGREWRITEAOF before relying on it. Until a \
                 rewrite succeeds, a replica whose acknowledgements wait for its AOF \
                 acknowledges nothing of the stream"
                );
            }
        }
    }

    // One amortized scaffold for millions of APPLYs — rebuilding this per instruction was tens of μs each.
    let repl_apply = ReplicationApplyEnv::new(starter);
    // `selected_db` persists across commands — SELECT in the stream mutates it.

    // How far the stream has been *applied*: what has arrived, less the
    // incomplete command still sitting in `repl_buf`. This is the offset
    // reported, acknowledged, and continued from.
    let mut applied = offset - repl_buf.len() as u64;
    if !publish_applied(repl_state, my_generation, applied) {
        return Ok(SessionEnd::Superseded);
    }

    let ack_interval = Duration::from_secs(1);
    // What may be acknowledged: what has been applied, or, while
    // acknowledgements wait for the AOF, what this node's AOF holds of it.
    // The first acknowledgement of the session too: after a full sync, once
    // the AOF rebased onto the dataset is written; after a partial one, what
    // the last session knew its AOF to hold, at once, so that the master,
    // which counts the replica online from the start, hears from it while
    // the first barrier waits for the disk.
    let stream = repl_state
        .resync_point
        .lock()
        .as_ref()
        .map(|point| point.repl_id.clone());
    let mut on_disk = AckPoint::carried(repl_state, stream, cmd0 == "CONTINUE", applied);
    // The offset last acknowledged in this session.
    let mut last_sent: Option<u64> = None;
    if !ack_held && let Some(at) = on_disk.point(applied) {
        send_ack(&mut writer, at, timeout).await?;
        last_sent = Some(at);
    }
    let mut last_ack = Instant::now();
    // An acknowledgement owed since the markers were read.
    let mut ack_owed = false;

    // The link is up from here: synced, and about to stream. Listed among
    // the clients as the master (`flags=M`), as Redis lists it.
    let mut master_link = crate::client_registry::MasterLink::register(
        &starter.client_registry,
        link_addrs.0,
        link_addrs.1,
    );
    upstream.mark_synced();
    repl_state.note_master_io();
    log_info!("Replication: Synced with {addr}. Entering command stream.");

    // Silence detection. A healthy master is never quiet for long — it writes
    // a PING into the stream every `repl-ping-replica-period` — so a link with
    // no bytes for `repl-timeout` is a dead one. The deadline is only armed
    // once a heartbeat has actually been seen, because a master running an
    // older build sends none: timing *that* out would tear down a healthy idle
    // link every minute and force a full resync each time. Against such a
    // master the kernel-level options set in `tune_replication_socket` are
    // what notice a dead peer.
    let mut last_io = Instant::now();
    let mut heartbeats_seen = false;
    // Bytes already in `repl_buf` (the prelude, or what arrived during the
    // index rebuild) must be applied before blocking on the socket.
    let mut pending_input = !repl_buf.is_empty();
    // How far into `repl_buf` a transaction still arriving has been looked
    // through for its `EXEC` (`transaction_at`).
    let mut transaction_scanned = 0usize;

    loop {
        if test_link_down() {
            return Err(SessionError::Link(
                "the link to the master is cut (KIVIDB_TEST_REPLICA_LINK_DOWN)".into(),
            ));
        }
        // Nothing is written to `repl_offset` on the way out, here or below:
        // every batch has already published its position, and a session that
        // has been superseded has no position to publish. A promoted node's
        // offset is its own stream's by then, and a re-pointed one's is the
        // new session's. Writing the old position over it took back the
        // writes a promoted master had taken meanwhile; the next full sync
        // restarted the backlog at the shorter offset, and replicas continued
        // before it were later sent the stream from the middle of a command.
        if repl_state.generation() != my_generation {
            log_info!(
                "Replication: Command stream from {addr} superseded (epoch {my_generation}) — \
                 dropping connection"
            );
            return Ok(SessionEnd::Superseded);
        }

        // Whether this turn found the socket drained: the read came back with
        // less than it could hold, or with nothing for a while. Once what was
        // read is applied, the replica has all the master has sent so far.
        let mut drained = false;
        if !pending_input {
            let inner = reader.get_mut();
            // `AsyncReadExt::read` is cancel-safe for a TcpStream — on the timeout
            // branch nothing has been consumed from the socket, so re-issuing the
            // read on the next iteration loses no bytes. `Tick` = the epoch-check
            // tick fired with no data available; fall through to the ACK heartbeat
            // below rather than `continue`, or an idle replica would stop ACKing.
            let read_n = tokio::select! {
                res = inner.read(&mut temp) => Woke::Read(res?),
                _ = tokio::time::sleep(EPOCH_CHECK_INTERVAL) => Woke::Tick,
                // This node's AOF holds the stream up to an offset to
                // acknowledge: acknowledged below.
                () = on_disk.settled(), if on_disk.waiting() => Woke::OnDisk,
                // `CLIENT KILL` of the master link: dropped where it stands,
                // between commands, and continued from there.
                () = master_link.killed() => {
                    log_info!("Replication: Link to {addr} killed by CLIENT KILL");
                    return Ok(SessionEnd::Killed);
                }
            };
            match read_n {
                Woke::Read(0) => {
                    return Ok(SessionEnd::MasterClosed);
                }
                Woke::Read(n) => {
                    repl_buf.extend_from_slice(&temp[..n]);
                    offset += n as u64;
                    crate::stats::TOTAL_NET_REPL_INPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
                    last_io = Instant::now();
                    repl_state.note_master_io();
                    master_link.touch();
                    pending_input = true;
                    drained = n < temp.len();
                }
                Woke::OnDisk => {}
                Woke::Tick => {
                    drained = true;
                    let timeout = repl_state.repl_timeout();
                    if heartbeats_seen && last_io.elapsed() > timeout {
                        return Err(SessionError::Link(format!(
                            "no data from master for {}s (repl-timeout) — master is \
                             unreachable",
                            timeout.as_secs()
                        )));
                    }
                }
            }
        }

        let mut applied_commands = false;
        if pending_input {
            pending_input = false;
            // Stored as the older master did; the backlog keeps raw bytes for offsets.
            let keeps_vset_quant = repl_state.master_keeps_vset_quant.load(Ordering::Relaxed);
            let mut dropped_vset_quant = false;
            // One command, a write the master sent as it is.
            macro_rules! applied {
                ($cmd:expr) => {
                    repl_apply.apply_command(
                        if keeps_vset_quant {
                            $cmd
                        } else {
                            let (cmd, dropped) = crate::vector::quant::without_quant_options($cmd);
                            dropped_vset_quant |= dropped;
                            cmd
                        },
                        store,
                        repl_state,
                        index_store,
                        dict_store,
                        wait_table,
                        ts_index,
                        config,
                        compaction_tx,
                        &mut selected_db,
                        &crate::watch::ForStore(store),
                        addr.as_str(),
                    )
                };
            }
            // Where the dataset stands is no longer known to be a point in the stream:
            // resync in full. With no gate nor lock held.
            let not_applied = |e: Box<dyn std::error::Error>| {
                if !lose_position(repl_state, my_generation) {
                    log_info!(
                        "Replication: Command stream from {addr} superseded (epoch \
                         {my_generation}) — dropping connection"
                    );
                    return Ok(SessionEnd::Superseded);
                }
                Err(
                    match e.downcast::<crate::replication::keydb::Unfollowable>() {
                        Ok(why) => SessionError::Unfollowable(why.0),
                        Err(e) => SessionError::Link(e.to_string()),
                    },
                )
            };
            // Values may be on disk: what comes next has its own read before the gate
            // and the lock below are taken, as the disk may take its time. A turn ends
            // before a command that needs some, which then begins the next.
            let tiered = crate::store::promote::on();
            // Since when the disk has had no time for what comes next.
            let mut busy: Option<Instant> = None;
            // Commands one by one up to a `MULTI`; then the transaction it
            // opens, as one step, once its `EXEC` has arrived; and so on.
            // A transaction not yet arrived in full stays in `repl_buf`, not
            // applied and not counted: should the link drop now, it is asked
            // for again from its `MULTI` (as Redis keeps a replica's offset
            // at the `MULTI` until the `EXEC`).
            // The command at the front takes the gate alone as it is
            // applied (one that writes keys of several shards, a script):
            // the turn that stopped before it found so.
            let mut next_alone = false;
            // What the turns have applied of `repl_buf`, let go of once they
            // are done. Drained after each turn, it moved the rest of the
            // buffer every time, and a stream of such commands is a turn each.
            let mut head = 0usize;
            loop {
                let transaction = match transaction_at(&repl_buf[head..], &mut transaction_scanned)
                {
                    StreamTransaction::Whole(whole) => Some(whole),
                    StreamTransaction::Partial => break,
                    StreamTransaction::None => None,
                };
                // Held until the turn is over.
                let _read = match tiered {
                    true => {
                        let whole = transaction.as_ref().map(|whole| &whole.commands[..]);
                        match read_before_turn(store, selected_db, whole, &repl_buf[head..]).await {
                            Ok(pins) => pins,
                            Err(e) => return not_applied(e.into()),
                        }
                    }
                    false => Default::default(),
                };
                // The gate before the lock below, never after, alone or not:
                // a command can hold the gate while it waits for that lock
                // (`SAVE` does, and a promotion). A transaction, or such a
                // command, waiting for the gate alone after the lock waited
                // for ever; so did any command waiting for its slot of the
                // gate after the lock, behind a script taking the gate alone,
                // slot by slot, which was waiting for the `SAVE`'s slot. The
                // replica stopped (#373). The commands of the turn find the
                // gate held on this thread, and take nothing more of it.
                // A command that takes the gate alone is applied on a turn of
                // its own, the gate taken here.
                let alone = transaction.is_some() || std::mem::take(&mut next_alone);
                // The master's heartbeats apply nothing, and take no gate: a
                // turn of them alone, so that an idle link is acknowledged
                // however long a script, or anything else holding the gate
                // alone, takes.
                let heartbeats = !alone && heartbeat_at(&repl_buf[head..]);
                let _alone = alone.then(crate::command_gate::enter_alone);
                let _gate = (!alone && !heartbeats).then(crate::command_gate::enter);
                // The commands and the position move together: whoever holds
                // this lock sees a dataset that is exactly the stream up to the
                // resync point. A save takes it to record that point beside the
                // dataset it writes.
                let _applying = repl_state.apply_lock.lock();
                // Looked at under the lock a promotion takes to read where the
                // stream stands (`become_master`): what was read from the old
                // master after that is not this node's to apply any more, nor
                // to count in an offset that is now its own stream's.
                if repl_state.generation() != my_generation {
                    log_info!(
                        "Replication: Command stream from {addr} superseded (epoch \
                         {my_generation}) — dropping connection"
                    );
                    return Ok(SessionEnd::Superseded);
                }
                // A slot-imports marker at the front of what is left (#741).
                let mut marker: Option<usize> = None;
                // The disk had no time for the command the turn ended before.
                let mut not_yet = false;
                // Why one could not be applied.
                let mut failed: Option<Box<dyn std::error::Error>> = None;
                let parse_pos = match transaction {
                    Some(whole) => {
                        // As `EXEC` runs on the master: alone, so that no
                        // reader here sees half of it; as one write, so that
                        // no snapshot or backup is cut inside it; and to this
                        // node's AOF as one group, between its own `MULTI`
                        // and `EXEC`.
                        let _whole = crate::write_gate::enter();
                        let _propagation = repl_apply.propagation_group(repl_state);
                        heartbeats_seen |= whole.heartbeat;
                        for cmd in whole.commands {
                            // One whose value went to disk since waits for it here,
                            // for one read: what was applied before it stays.
                            if let Err(e) = applied!(cmd) {
                                failed = Some(e);
                                break;
                            }
                        }
                        whole.len
                    }
                    None => {
                        let mut parse_pos = 0usize;
                        while let Some((consumed, cmd)) =
                            parse_resp_command(&repl_buf[head + parse_pos..])
                        {
                            if is_named(&cmd, b"MULTI") {
                                // Applied whole, on the next turn.
                                break;
                            }
                            if is_named(&cmd, b"PING") {
                                // The master's heartbeat. Nothing to apply.
                                heartbeats_seen = true;
                                parse_pos += consumed;
                                continue;
                            }
                            if cmd.first().is_some_and(|name| {
                                name.eq_ignore_ascii_case(crate::replication::SLOT_IMPORTS_MARKER)
                            }) {
                                // Not part of the stream: on a turn of its
                                // own, below, at the front.
                                if parse_pos == 0 {
                                    marker = Some(consumed);
                                }
                                break;
                            }
                            if heartbeats {
                                // The rest, on a turn with the gate.
                                break;
                            }
                            // Redis 8.12's `BITROAROP` takes the gate as
                            // the `BITOP` it is applied as.
                            let cmd = crate::replication::redis_internal::translate(cmd);
                            // One that takes the gate alone: on the next
                            // turn, alone, unless this is that turn; which
                            // goes on as long as the commands want it alone,
                            // and no further.
                            let wants_alone =
                                crate::commands::handler::applied_takes_the_gate_alone(&cmd);
                            if wants_alone && !alone {
                                next_alone = true;
                                break;
                            }
                            if alone && !wants_alone && parse_pos > 0 {
                                break;
                            }
                            if tiered && parse_pos > 0 && needs_the_disk(store, selected_db, &cmd) {
                                break;
                            }
                            let cmd = cmd.iter().map(|v| v.to_vec()).collect();
                            if let Err(e) = applied!(cmd) {
                                let since = busy.get_or_insert_with(Instant::now).elapsed();
                                if e.downcast_ref::<Unread>().is_some_and(|e| e.busy)
                                    && since < AGAIN_FOR
                                {
                                    // It has changed nothing: on the next turn.
                                    not_yet = true;
                                    break;
                                }
                                failed = Some(e);
                                break;
                            }
                            busy = None;
                            parse_pos += consumed;
                            // Holding the gate shared, a turn ends when
                            // something waits to take it alone, as the gate
                            // was let go of between commands when each took
                            // it: a script or `EXEC` waits for one command, not
                            // for all the stream had buffered.
                            if !alone && crate::command_gate::taker_waiting() {
                                break;
                            }
                        }
                        parse_pos
                    }
                };
                if let Some(e) = failed {
                    // What was applied before it is in the dataset and not in the point.
                    // A save takes the lock to record the two together: the point goes
                    // before it is let go of, whosever session this is by now. At the
                    // worst the newest one asks for a full sync.
                    repl_state.set_resync_point(None);
                    drop(_applying);
                    drop(_gate);
                    drop(_alone);
                    return not_applied(e);
                }
                if let Some(consumed) = marker {
                    // Told the cluster layer here, every command before it
                    // applied and none after, under the lock a promotion
                    // takes; then taken out of the stream: no offset counts
                    // it, no backlog keeps it, nothing applies it.
                    if let Some((_, cmd)) = parse_resp_command(&repl_buf[head..head + consumed]) {
                        repl_state
                            .slot_imports_event(crate::replication::SlotImportsEvent::Marker(&cmd));
                    }
                    repl_buf.drain(head..head + consumed);
                    offset -= consumed as u64;
                    transaction_scanned = 0;
                    if std::mem::take(&mut ack_held) {
                        ack_owed = true;
                    }
                    continue;
                }
                if parse_pos == 0 {
                    if next_alone || not_yet {
                        continue;
                    }
                    break;
                }
                applied_commands = true;
                let read: Vec<u8> = repl_buf[head..head + parse_pos].to_vec();
                head += parse_pos;
                transaction_scanned = 0;
                applied = offset - (repl_buf.len() - head) as u64;
                if std::mem::take(&mut dropped_vset_quant) {
                    repl_state
                        .vset_quant_dropped_until
                        .fetch_max(applied, Ordering::Relaxed);
                }
                repl_state.repl_offset.store(applied, Ordering::Relaxed);
                if let Some(point) = repl_state.resync_point.lock().as_mut() {
                    point.offset = applied;
                    point.db = selected_db;
                }
                // Kept in this node's backlog, in the master's numbering: if it
                // is promoted, the master's other replicas carry on from it (#109).
                repl_state.record_received(read, applied);
            }
            repl_buf.drain(0..head);
            // What is left is the start of a command still arriving — or, if
            // the master sent the stream from a position that is not where
            // this replica stands, the middle of one. That never parses: the
            // replica would wait for ever, applying nothing and acknowledging
            // the same offset, and look healthy from both sides. Resync in
            // full instead.
            if !crate::resp::parse::can_start_command(&repl_buf)
                || !crate::resp::parse::can_start_command(&repl_buf[transaction_scanned..])
            {
                if !lose_position(repl_state, my_generation) {
                    return Ok(SessionEnd::Superseded);
                }
                return Err(SessionError::Link(format!(
                    "the master's stream does not read as commands from offset {applied} \
                     (it was sent from another position than this replica's) — resyncing in full"
                )));
            }
        }

        // The AOF's writer thread woken for the batch's records.
        if applied_commands {
            crate::aof::stream_applied();
        }
        // In step with the master: its data's age counts from here.
        if drained {
            repl_state.note_in_step();
        }

        // REPLCONF ACK: at once when the offset it carries moves (commands
        // applied, or, while acknowledgements wait for the AOF, their records
        // written to it), so that the master can answer a WAIT without waiting
        // for more of its stream; once a second otherwise, the same offset
        // again, as a heartbeat. A `REPLCONF GETACK` in the stream is a
        // command applied like any other, and answered so.
        let ack_at = if ack_held {
            None
        } else {
            on_disk.point(applied)
        };
        on_disk.keep(repl_state);
        if let Some(at) = ack_at
            && (last_sent != Some(at)
                || std::mem::take(&mut ack_owed)
                || last_ack.elapsed() >= ack_interval)
        {
            send_ack(&mut writer, at, repl_state.repl_timeout()).await?;
            last_sent = Some(at);
            last_ack = Instant::now();
        }
    }
}

/// `KIVIDB_TEST_STREAM_STALL`, never set otherwise: a file, relative to the
/// working directory, while which exists this master sends its replicas
/// nothing of the stream (it stays queued here), as with a replica that
/// falls behind.
pub(crate) fn test_stream_stall() -> Option<&'static std::path::Path> {
    static PATH: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("KIVIDB_TEST_STREAM_STALL").map(Into::into))
        .as_deref()
}

/// `KIVIDB_TEST_REPLICA_LINK_DOWN`, never set otherwise: a file, relative to
/// the working directory, while which exists this replica has no link to its
/// master: the session under way ends, and none begins, as when the network
/// between the two is cut. Nothing else of the node changes.
fn test_link_down() -> bool {
    static PATH: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("KIVIDB_TEST_REPLICA_LINK_DOWN").map(Into::into))
        .as_deref()
        .is_some_and(|p| p.exists())
}

/// Publish `applied` as this node's replication offset, unless the session
/// that applied it has been superseded — by a promotion, whose stream the
/// offset now counts, or by a re-point, whose session owns it. Under the lock
/// a promotion takes to read where the stream stands, so that the two cannot
/// cross. False when superseded.
fn publish_applied(repl_state: &ReplState, my_generation: u64, applied: u64) -> bool {
    let _applying = repl_state.apply_lock.lock();
    if repl_state.generation() != my_generation {
        return false;
    }
    repl_state.repl_offset.store(applied, Ordering::Relaxed);
    true
}

/// Whether the stream's next command is the master's heartbeat, `PING`.
/// A command of one word is looked at only: most are not.
fn heartbeat_at(buf: &[u8]) -> bool {
    buf.starts_with(b"*1\r\n")
        && parse_resp_command(buf).is_some_and(|(_, cmd)| is_named(&cmd, b"PING"))
}

/// Whether `cmd` is the bare command `name` — `MULTI`, `EXEC`, `PING`.
fn is_named(cmd: &[&[u8]], name: &[u8]) -> bool {
    cmd.len() == 1 && cmd[0].eq_ignore_ascii_case(name)
}

/// What the front of the stream holds.
enum StreamTransaction {
    /// Not a `MULTI`.
    None,
    /// A `MULTI` whose `EXEC` has not arrived yet.
    Partial,
    Whole(WholeTransaction),
}

/// A transaction from the master, `MULTI` to `EXEC`.
struct WholeTransaction {
    /// Bytes of the stream it takes, `MULTI` and `EXEC` included.
    len: usize,
    /// The commands between them.
    commands: Vec<Vec<Vec<u8>>>,
    /// A heartbeat came in the middle of it.
    heartbeat: bool,
}

/// The transaction at the front of `buf`, if one is.
///
/// A large one — a script that wrote a million keys — arrives over many
/// reads, and is looked at again after each. `scanned` keeps how far it has
/// been looked through already (0 for none), so that it is not parsed from
/// its start every time.
fn transaction_at(buf: &[u8], scanned: &mut usize) -> StreamTransaction {
    let multi_len = match parse_resp_command(buf) {
        Some((consumed, cmd)) if is_named(&cmd, b"MULTI") => consumed,
        _ => return StreamTransaction::None,
    };
    let mut pos = (*scanned).max(multi_len);
    let end = loop {
        match parse_resp_command(&buf[pos..]) {
            Some((consumed, cmd)) => {
                let at = pos;
                pos += consumed;
                if is_named(&cmd, b"EXEC") {
                    break at;
                }
            }
            None => {
                *scanned = pos;
                return StreamTransaction::Partial;
            }
        }
    };
    let mut whole = WholeTransaction {
        len: pos,
        commands: Vec::new(),
        heartbeat: false,
    };
    let mut at = multi_len;
    while at < end {
        let Some((consumed, cmd)) = parse_resp_command(&buf[at..]) else {
            break;
        };
        at += consumed;
        if is_named(&cmd, b"PING") {
            // The master's heartbeat, sent while the transaction was on
            // its way. Nothing to apply.
            whole.heartbeat = true;
        } else if !is_named(&cmd, b"MULTI") {
            // A `MULTI` inside one is not something a master sends; Redis
            // refuses it and carries on with the transaction, as here.
            whole
                .commands
                .push(cmd.iter().map(|v| v.to_vec()).collect());
        }
    }
    StreamTransaction::Whole(whole)
}

/// For the tests of a replica stopped in the middle of a full sync, and
/// never set otherwise: `KIVIDB_TEST_FULL_SYNC_LOAD_DELAY_MS`, how long a
/// replica waits between dropping its dataset and loading the master's.
fn test_load_delay() -> Option<Duration> {
    static DELAY: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    *DELAY.get_or_init(|| {
        let ms: u64 = std::env::var("KIVIDB_TEST_FULL_SYNC_LOAD_DELAY_MS")
            .ok()?
            .parse()
            .ok()?;
        Some(Duration::from_millis(ms))
    })
}

/// A full sync begun ([`ReplState::note_full_sync_started`]). Until it is
/// disarmed, just before the live dataset is replaced, dropping it puts back
/// what the node had before: `full_sync_unfinished` and `in_step_ms`. A sync
/// that ends before it touches the dataset (refused, superseded, its
/// payload cut short) leaves the node holding the dataset it held, as fit
/// to stand for election and to be promoted, and as old, as it was.
struct FullSyncStart<'a> {
    repl_state: &'a ReplState,
    generation: u64,
    unfinished: bool,
    in_step_ms: u64,
    armed: bool,
}

impl<'a> FullSyncStart<'a> {
    fn begin(repl_state: &'a ReplState, generation: u64) -> Self {
        let unfinished = repl_state.full_sync_unfinished.load(Ordering::SeqCst);
        let in_step_ms = repl_state.in_step_ms.load(Ordering::SeqCst);
        repl_state.note_full_sync_started();
        Self {
            repl_state,
            generation,
            unfinished,
            in_step_ms,
            armed: true,
        }
    }

    /// The live dataset is about to be replaced: what was saved no longer
    /// describes it.
    fn dataset_touched(&mut self) {
        self.armed = false;
    }
}

impl Drop for FullSyncStart<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        // Under the lock `become_master` and `promote_self` take: a node
        // promoted or re-pointed meanwhile is left as that made it.
        let _commit = self.repl_state.dataset_commit.lock();
        if self.repl_state.generation() == self.generation && self.repl_state.is_slave() {
            self.repl_state
                .in_step_ms
                .store(self.in_step_ms, Ordering::SeqCst);
            self.repl_state
                .full_sync_unfinished
                .store(self.unfinished, Ordering::SeqCst);
        }
    }
}

/// Holds `slave_sync_in_progress` for as long as it lives.
struct SyncInProgress<'a>(&'a ReplState);

impl<'a> SyncInProgress<'a> {
    fn begin(repl_state: &'a ReplState) -> Self {
        repl_state
            .slave_sync_in_progress
            .store(true, Ordering::SeqCst);
        Self(repl_state)
    }
}

impl Drop for SyncInProgress<'_> {
    fn drop(&mut self) {
        self.0.slave_sync_in_progress.store(false, Ordering::SeqCst);
    }
}

/// A full-sync payload, parsed into stores that are not yet live.
struct StagedSync {
    store: Store,
    index_schemas: Vec<crate::vector::IndexSchema>,
    /// The order of each index's documents (`LoadedSnapshot::document_orders`).
    document_orders: Vec<(String, crate::vector::postings::KeyList)>,
    dictionaries: Vec<(String, Vec<String>)>,
    /// The master's function libraries, from a KDB image or a Redis RDB file
    /// that has any.
    functions: Option<Vec<u8>>,
    keys: usize,
    keys_with_ttl: usize,
    /// Whether the image's compaction rules are kept as 1.1 kept them
    /// (`LoadedSnapshot::ts_links`).
    ts_links: crate::snapshot::TsLinks,
}

/// The refusal of a KDB full-sync payload, for `e`. One read whole and
/// refused for its databases (#482), or for keys outside database 0 of a
/// cluster node (#484), is [`SessionError::Unfollowable`]: the same master
/// sends the same again. Anything else is a broken link. `what` words it.
fn payload_refusal(
    e: std::io::Error,
    what: impl FnOnce(&std::io::Error) -> String,
) -> SessionError {
    let refused = crate::snapshot::is_past_databases(&e);
    let e = crate::snapshot::refusal_of_payload(e);
    if !refused {
        return SessionError::Link(what(&e));
    }
    if e.to_string()
        .contains(crate::snapshot::CLUSTER_KEYS_OUTSIDE_DB0)
    {
        return SessionError::Unfollowable(format!(
            "full-sync payload refused ({e}); the local dataset is untouched. {}",
            crate::snapshot::CLUSTER_KEYS_OUTSIDE_DB0_AT_SYNC
        ));
    }
    SessionError::Unfollowable(what(&e))
}

/// Parse a full-sync payload into fresh staging stores.
///
/// The master sends a native KDB image (`KIVIDB01`, or compressed to a
/// replica that takes `kdb-blocks`); a Redis master sends an RDB. Either way a payload that does not parse is an error — the caller
/// must not go on to replace the live dataset with whatever was read so far.
fn load_full_sync_payload(payload: &[u8], databases: usize) -> Result<StagedSync, SessionError> {
    let staging_store = store::new_store(databases);
    // A key past its time is loaded all the same: the master's `DEL` of it
    // is on its way, and the writes made to it before are in the stream.
    // Nothing is swept meanwhile either (a replica's sweep deletes nothing,
    // and this is a staging store; but the node's role can change under it).
    let _hold = crate::expiry::hold();
    let _loading = crate::expiry::Loading::start();

    let is_kividb = crate::snapshot::blocks::is_kdb(payload);
    // What a KDB image says of its links; a Redis RDB has no compaction rules.
    let mut ts_links = crate::snapshot::TsLinks::AsWritten;
    // The keys kept out of eviction (`BLESS`), by database.
    let blessed;
    let (dbs, expiries, index_schemas, dictionaries, functions, document_orders) = if is_kividb {
        let loaded = crate::snapshot::load_snapshot_bytes(payload).map_err(|e| {
            payload_refusal(e, |e| {
                format!("full-sync payload is not a valid KDB image: {e}")
            })
        })?;
        ts_links = loaded.ts_links;
        blessed = loaded.blessed;
        (
            loaded.dbs,
            loaded.expiries,
            loaded.index_schemas,
            loaded.dictionaries,
            loaded.functions,
            loaded.document_orders,
        )
    } else {
        let ((dbs, expiries, functions), marked) = crate::snapshot::load_redis_rdb_marked(payload)
            .map_err(|e| {
                let what = format!("full-sync payload is not a valid RDB: {e}");
                // Refused for what it holds (it would be refused again), not
                // cut short or corrupt: see `SessionError::Unfollowable`.
                // Its checksum decides where it has one: a wrong one is
                // damage on the way, whatever the reading made of it; a
                // right one is what the master holds, whatever refused it
                // (#483).
                match crate::snapshot::rdb_payload_checksum(payload) {
                    Some(false) => SessionError::Link(what),
                    Some(true) => SessionError::Unfollowable(what),
                    None if crate::snapshot::is_unrepresentable(&e) => {
                        SessionError::Unfollowable(what)
                    }
                    None => SessionError::Link(what),
                }
            })?;
        blessed = marked;
        (dbs, expiries, Vec::new(), Vec::new(), functions, Vec::new())
    };

    let keys = crate::snapshot::restore_into_store(dbs, &staging_store);
    let keys_with_ttl = crate::snapshot::restore_expiries_into_store(expiries, &staging_store);
    crate::snapshot::restore_blessed_into_store(blessed, &staging_store);
    Ok(StagedSync {
        store: staging_store,
        index_schemas,
        document_orders,
        dictionaries,
        functions,
        keys,
        keys_with_ttl,
        ts_links,
    })
}

/// Before the dataset `store` holds is replaced by `incoming` (a full sync):
/// a watch on a key that is in either is broken, as a flush or a `SWAPDB`
/// breaks it, and one on a key in neither holds (Redis touches every watched
/// key when a replica loads its master's data, `touchAllWatchedKeysInDb`).
/// The watches stayed: a client that had watched a key on the replica ran
/// its `EXEC` over a dataset that had been replaced under it (#673). Called
/// with the write gate cut, so nothing writes to either meanwhile.
fn touch_watches_of_replaced(store: &Store, incoming: &Store) {
    use crate::watch::WatchNotifier;
    let watches = crate::watch::ForStore(store);
    if !watches.has_watchers() {
        return;
    }
    watches.notify_replaced(None, &|db, key| {
        (
            crate::watch::presence(store, db, key),
            crate::watch::presence(incoming, db, key),
        )
    });
}

/// The keys of `store` that have not expired by this node's clock. A
/// replica keeps keys past their time until its master's `DEL` comes, and
/// one restarted from its AOF or snapshot loads them all; those are not
/// counted, so that a master holding the rest is compared with what this
/// replica really holds (`full_sync_refusal_with`). One pass over the keys
/// with a time to live, at a full sync only.
fn count_keys(store: &Store) -> usize {
    let now = crate::commands::helpers::now_ms();
    store
        .iter()
        .flat_map(|db| db.iter())
        .map(|shard| {
            let map = shard.read();
            let expired = if shard.holds_no_ttl() {
                0
            } else {
                map.expiring()
                    .filter(|&(_, at)| at != 0 && at < now)
                    .count()
            };
            map.len().saturating_sub(expired)
        })
        .sum()
}

/// Whether the master restarted without the stream this replica's dataset
/// is a position in (see `full_sync_refusal_with`), and the master to take
/// over from if a sync is refused for that.
struct LostHistory {
    lost: bool,
    take_over_from: Option<String>,
}

impl LostHistory {
    /// For a full sync from `master_repl_id`: `master_node`, the master
    /// the cluster has this node follow; `origin`, the node its dataset is
    /// from; `held`, the stream its dataset is a position in, if known; and
    /// whether a refusal may be followed by a takeover (`may_take_over`).
    fn of(
        master_node: Option<String>,
        origin: Option<String>,
        held: Option<&str>,
        master_repl_id: &str,
        take_over: bool,
    ) -> Self {
        let lost = master_node.is_some()
            && origin == master_node
            && held.is_none_or(|id| id != master_repl_id);
        Self {
            lost,
            take_over_from: master_node.filter(|_| lost && take_over),
        }
    }
}

/// Whether a full sync refused because the master restarted without this
/// replica's stream (`LostHistory`) may be followed by a takeover, which
/// keeps this replica's dataset and gives up whatever the master took since
/// its restart. Only when both hold:
///
/// * this replica was in step with the master's stream (`in_step_ms`, as it
///   was before this sync began) within `repl-timeout`: its dataset is what
///   the master had a moment ago. Counted from the last moment it was
///   streaming, not from when it noticed the link go down: a replica that
///   was stopped, paused or cut off notices that only once it runs again.
///   Not from the last byte received either: every refused try reads a
///   payload. 0 (not since this process started) is not recent.
/// * the master has been up (`INFO server`'s `uptime_in_seconds`) for less
///   than the shortest time a master back without its dataset serves none
///   of its slots, [`crate::cluster::LOST_DATASET_HOLD_MIN_MS`]: a master
///   that was fenced cannot have lifted its fence by time and served
///   writes yet. One up for longer may have, and a takeover would give
///   them up. Unknown uptime counts as too long. A master that was never
///   fenced (its AOF on but lost or cut short, or loaded from a preload
///   file) serves from its start: what it acknowledged in its first
///   seconds is given up by the takeover, which keeps the far larger
///   dataset this replica holds.
///
/// Otherwise the refusal stands, the dataset is kept, and an operator
/// decides (see the refusal's log line).
fn may_take_over(
    in_step_ms: u64,
    now_ms: u64,
    repl_timeout_ms: u64,
    master_uptime_s: Option<u64>,
) -> bool {
    let in_step = in_step_ms != 0 && now_ms.saturating_sub(in_step_ms) <= repl_timeout_ms;
    let just_restarted = master_uptime_s
        .is_some_and(|s| s.saturating_mul(1000) < crate::cluster::LOST_DATASET_HOLD_MIN_MS);
    in_step && just_restarted
}

/// Decide whether a full resync may replace the local dataset.
///
/// A full resync is destructive by design — the replica's dataset is replaced
/// with the master's — and that is exactly right when the master is the
/// authority. It is catastrophic when the "master" is a freshly built, empty
/// node that inherited an address this replica was still configured to follow:
/// the replica holds the only copy of the data and is about to overwrite it
/// with nothing. The engine is the one component that can see both sizes, so
/// it refuses, keeps what it has, and says so.
///
/// Returns `Err(Refused)` with the reason; `Ok` means proceed. A refusal for
/// a master that lost this replica's stream (`lost`) is followed by a
/// takeover when `lost.take_over_from` names it.
fn guard_full_sync(
    repl_state: &ReplState,
    local_keys: usize,
    incoming_keys: usize,
    lost: &LostHistory,
) -> Result<(), SessionError> {
    let ratio = repl_state.full_sync_guard_ratio.load(Ordering::Relaxed);
    match full_sync_refusal_with(
        repl_state.full_sync_guard(),
        ratio,
        local_keys,
        incoming_keys,
        lost.lost,
    ) {
        Some(reason) => match lost.take_over_from.as_deref() {
            Some(node) if repl_state.request_take_over(node, &reason) => Err(
                SessionError::TakingOver(format!("{reason}; taking over from it")),
            ),
            _ => Err(SessionError::Refused(reason)),
        },
        None => Ok(()),
    }
}

/// The guard's decision, as a pure function of its inputs.
#[cfg(test)]
pub(crate) fn full_sync_refusal(
    guard: FullSyncGuard,
    ratio_percent: u64,
    local_keys: usize,
    incoming_keys: usize,
) -> Option<String> {
    full_sync_refusal_with(guard, ratio_percent, local_keys, incoming_keys, false)
}

/// [`full_sync_refusal`], told whether the master is the node this replica's
/// dataset came from, restarted without the stream that dataset is a
/// position in (`history_lost`). Its dataset is then not one that grew out of
/// this replica's: a much smaller one — below `ratio_percent` of this one's
/// keys — is refused in `empty` mode too. That is what a master killed with
/// no persistence looks like once clients have written a few keys to it:
/// the "no keys" check alone gave way to it at the first write. A master
/// restarted from its AOF or snapshot holds about what the replica holds,
/// and is followed as before.
pub(crate) fn full_sync_refusal_with(
    guard: FullSyncGuard,
    ratio_percent: u64,
    local_keys: usize,
    incoming_keys: usize,
    history_lost: bool,
) -> Option<String> {
    if guard == FullSyncGuard::Off || local_keys == 0 {
        return None;
    }
    if incoming_keys == 0 {
        return Some(format!(
            "the master has no keys, and this replica holds {local_keys}"
        ));
    }
    if history_lost
        && (incoming_keys as u128) * 100 < (local_keys as u128) * (ratio_percent as u128)
    {
        return Some(format!(
            "the master restarted without the stream this replica's dataset is from, and holds \
             {incoming_keys} keys, fewer than {ratio_percent}% of the {local_keys} this replica \
             holds"
        ));
    }
    if guard == FullSyncGuard::Shrink
        && (incoming_keys as u128) * 100 < (local_keys as u128) * (ratio_percent as u128)
    {
        return Some(format!(
            "the master holds {incoming_keys} keys, fewer than {ratio_percent}% of the \
             {local_keys} this replica holds"
        ));
    }
    None
}

// ── Helpers ───────────────────────────────────────────────────────────────────

async fn read_line(
    reader: &mut BufReader<impl AsyncReadExt + Unpin>,
) -> Result<String, std::io::Error> {
    let mut line = String::new();
    let n = reader.read_line(&mut line).await?;
    if n == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "master closed the connection",
        ));
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

/// The next line from the master that is not empty.
///
/// While a replica waits for the reply to `PSYNC` or for the payload's
/// header, Redis sends it an empty line every second, for as long as it takes
/// to make the snapshot. Each one is a sign of life and nothing more, as for
/// Redis's own replicas: `timeout` starts again with it. A master that sends
/// nothing still runs into it.
async fn read_awaited_line(
    reader: &mut BufReader<impl AsyncReadExt + Unpin>,
    timeout: Duration,
    repl_state: &ReplState,
    my_generation: u64,
    what: &str,
) -> Result<String, SessionError> {
    loop {
        let line = guarded(read_line(reader), timeout, repl_state, my_generation, what).await?;
        if !line.is_empty() {
            return Ok(line);
        }
    }
}

async fn send_command(
    writer: &mut (impl AsyncWriteExt + Unpin),
    parts: &[&str],
) -> Result<(), std::io::Error> {
    let mut buf = format!("*{}\r\n", parts.len());
    for p in parts {
        buf.push_str(&format!("${}\r\n{}\r\n", p.len(), p));
    }
    crate::server::write_whole(writer, buf.as_bytes()).await
}

/// The most a replica may have sent that is not yet a whole `REPLCONF ACK`.
pub(crate) const ACK_PENDING_MAX: usize = 64 * 1024;

/// The offset a replica's `REPLCONF ACK <offset>` carries, or `None` if
/// `cmd` is not one. Redis 7 and later, and Valkey, send
/// `REPLCONF ACK <offset> FACK <aof offset>`: the offset is taken, and the
/// `FACK` part, which says how far that replica's AOF is synced, is not
/// read.
pub(crate) fn ack_offset(cmd: &[&[u8]]) -> Option<u64> {
    let form = cmd.len() == 3 || (cmd.len() == 5 && cmd[3].eq_ignore_ascii_case(b"FACK"));
    if !form || !cmd[0].eq_ignore_ascii_case(b"REPLCONF") || !cmd[1].eq_ignore_ascii_case(b"ACK") {
        return None;
    }
    std::str::from_utf8(cmd[2]).ok()?.parse::<u64>().ok()
}

/// What woke the stream's loop while it waited for its master.
enum Woke {
    /// Bytes of the stream, this many; none if the master closed the link.
    Read(usize),
    /// The epoch-check tick, with nothing read.
    Tick,
    /// This node's AOF holds the stream up to the offset of a barrier.
    OnDisk,
}

/// The offset a replica acknowledges to its master. With the AOF off, or
/// acknowledgements not waiting for it (`aof-ack-after-write no` with
/// `appendfsync everysec` or `no`), what it has applied. While they wait
/// ([`crate::aof::acks_wait`]: `appendfsync always`, or
/// `aof-ack-after-write yes`), what its AOF holds: an offset is
/// acknowledged once the records of the stream up to it are in the file,
/// and under `appendfsync always` synced, as a client's reply waits for its
/// write. The replica goes on applying the stream meanwhile; one barrier is
/// out at a time, behind everything applied when it was queued, and the
/// next one, once it is answered, covers all that was applied since.
///
/// While the AOF does not describe the dataset ([`crate::aof::log_epoch`]
/// odd: an enable before its checkpoint has completed, a rebase onto a
/// full sync that failed), nothing new is acknowledged: the last offset is
/// repeated, and a barrier counts only if the log described the dataset
/// from its queueing to its answer.
///
/// A session that continues the last one (a partial resync) starts from
/// what the last one proved its AOF to hold, on the same stream, if the
/// proof still holds under the settings now; with nothing proven, from 0,
/// which claims nothing (the master starts the replica's acknowledged
/// offset at the session's start, and counts it for `WAIT` only past it)
/// and keeps the link alive: the master counts a continued replica online
/// from the start, and lets go of one that acknowledges nothing for
/// `repl-timeout`. A full sync's session acknowledges nothing until it has
/// something to: its replica is not online until then.
#[derive(Default)]
struct AckPoint {
    /// The offset acknowledged; `None` while there is none to acknowledge.
    acked: Option<u64>,
    /// How far the AOF is known to hold the stream, by a barrier answered
    /// in this session or carried over from the last one ([`Self::carried`]),
    /// and whether that was proven by a sync (`appendfsync always`).
    on_disk: Option<(u64, bool)>,
    /// A barrier queued behind the records up to the offset beside it, with
    /// the [`crate::aof::log_epoch`] it was queued in and whether it was
    /// queued under `appendfsync always`.
    barrier: Option<(tokio::sync::oneshot::Receiver<()>, u64, u64, bool)>,
    /// The stream this session follows (its replication id), for the next
    /// session to carry what is proven over only on the same stream.
    stream: Option<String>,
    /// What was last left in `ReplState::aof_holds`.
    kept: Option<(u64, bool)>,
}

impl AckPoint {
    /// The start of a session on `stream` at `applied`, continuing the last
    /// one (`continues`) or not. What the last one proved its AOF to hold
    /// (`ReplState::aof_holds`) is taken, and carried over if this session
    /// continues it on the same stream, no further than `applied`, and it
    /// was proven by a sync if acknowledgements wait for one now.
    fn carried(
        repl_state: &ReplState,
        stream: Option<String>,
        continues: bool,
        applied: u64,
    ) -> Self {
        let kept = repl_state.aof_holds.lock().take();
        let on_disk = kept
            .filter(|kept| {
                continues
                    && stream.as_deref() == Some(kept.repl_id.as_str())
                    && kept.offset <= applied
                    && (kept.synced || !crate::aof::syncs_before_acks())
            })
            .map(|kept| (kept.offset, kept.synced));
        let acked = match on_disk {
            Some((at, _)) => Some(at),
            None => continues.then_some(0),
        };
        Self {
            acked,
            on_disk,
            barrier: None,
            stream,
            kept: None,
        }
    }

    /// What the AOF is proven to hold, for the next session to carry over
    /// (`ReplState::aof_holds`): only while acknowledgements wait for it.
    fn keep(&mut self, repl_state: &ReplState) {
        let kept = self.on_disk.filter(|_| crate::aof::acks_wait());
        if kept == self.kept {
            return;
        }
        self.kept = kept;
        *repl_state.aof_holds.lock() = match (kept, &self.stream) {
            (Some((offset, synced)), Some(repl_id)) => Some(crate::replication::AofHolds {
                repl_id: repl_id.clone(),
                offset,
                synced,
            }),
            _ => None,
        };
    }

    /// Whether a barrier is out.
    fn waiting(&self) -> bool {
        self.barrier.is_some()
    }

    /// Once the barrier out is answered. Never, if none is. Cancel-safe:
    /// nothing changes until it is answered.
    async fn settled(&mut self) {
        let Some((written, at, epoch, synced)) = self.barrier.as_mut() else {
            return std::future::pending().await;
        };
        let (at, epoch, synced) = (*at, *epoch, *synced);
        let answered = written.await.is_ok();
        self.barrier = None;
        if answered {
            self.answered(at, epoch, synced);
        }
    }

    /// The barrier queued for `at` in `epoch` is answered; `synced` if it
    /// was queued under `appendfsync always`.
    fn answered(&mut self, at: u64, epoch: u64, synced: bool) {
        if crate::aof::log_epoch() == epoch && self.on_disk.is_none_or(|(on_disk, _)| on_disk < at)
        {
            self.on_disk = Some((at, synced && crate::aof::syncs_before_acks()));
        }
    }

    /// The offset to acknowledge, `applied` being how far the stream has
    /// been applied; `None` while there is none. A barrier is queued
    /// behind what has been applied and is not yet known to be on disk.
    fn point(&mut self, applied: u64) -> Option<u64> {
        if !crate::aof::acks_wait() {
            self.barrier = None;
            self.on_disk = None;
            self.acked = Some(applied);
            return self.acked;
        }
        let epoch = crate::aof::log_epoch();
        if !epoch.is_multiple_of(2) {
            // The AOF does not describe the dataset: the last offset again.
            self.barrier = None;
            return self.acked;
        }
        if let Some((written, at, queued_in, synced)) = self.barrier.as_mut() {
            let (at, queued_in, synced) = (*at, *queued_in, *synced);
            match written.try_recv() {
                Ok(()) => {
                    self.barrier = None;
                    self.answered(at, queued_in, synced);
                }
                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {}
                // Not answered, and never will be: asked again below.
                Err(tokio::sync::oneshot::error::TryRecvError::Closed) => self.barrier = None,
            }
        }
        if self.barrier.is_none() && self.on_disk.is_none_or(|(on_disk, _)| on_disk < applied) {
            let synced = crate::aof::syncs_before_acks();
            match crate::aof::barrier_behind_queued() {
                Some(written) => self.barrier = Some((written, applied, epoch, synced)),
                // No writer to wait for, as a reply finds it.
                None => self.on_disk = Some((applied, false)),
            }
        }
        if let Some((at, _)) = self.on_disk {
            self.acked = self.acked.max(Some(at));
        }
        self.acked
    }
}

/// `REPLCONF ACK <offset>`, bounded: a peer that has stopped reading must not
/// be able to park this task in a write forever.
async fn send_ack(
    writer: &mut (impl AsyncWriteExt + Unpin),
    offset: u64,
    timeout: Duration,
) -> Result<(), SessionError> {
    let offset_s = offset.to_string();
    let ack = format!(
        "*3\r\n$8\r\nREPLCONF\r\n$3\r\nACK\r\n${}\r\n{}\r\n",
        offset_s.len(),
        offset_s
    );
    let write = crate::server::write_whole(writer, ack.as_bytes());
    match tokio::time::timeout(timeout, write).await {
        Ok(res) => Ok(res?),
        Err(_) => Err(SessionError::Link(format!(
            "could not write to master for {}s — master is unreachable",
            timeout.as_secs()
        ))),
    }
}

async fn expect_ok(
    reader: &mut BufReader<impl AsyncReadExt + Unpin>,
    context: &str,
    timeout: Duration,
    repl_state: &ReplState,
    my_generation: u64,
) -> Result<(), SessionError> {
    let line = guarded(
        read_line(reader),
        timeout,
        repl_state,
        my_generation,
        context,
    )
    .await?;
    if line.starts_with("+OK") || line.starts_with("+ok") {
        Ok(())
    } else {
        Err(SessionError::Link(format!(
            "{context}: expected +OK, got: {line}"
        )))
    }
}

/// A write that is applied could not have a value it needs from disk: the dataset is
/// not what it was made on, and none after it may be applied.
#[derive(Debug)]
pub(crate) struct Unread {
    why: String,
    /// The disk had no time for the read: the write has changed nothing, and may be
    /// applied again.
    busy: bool,
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a write could not be applied, as a value it needs could not be read: {}",
            self.why
        )
    }
}

impl std::error::Error for Unread {}

/// For how long the disk is asked again for a value that a write of the stream needs,
/// while it has no time for the read, and how long is waited before that, at first and
/// at most. It is the position in the stream that waits, and whoever asks for that.
const AGAIN_FOR: Duration = Duration::from_secs(30);
const AGAIN_FIRST: Duration = Duration::from_millis(5);
const AGAIN_LONGEST: Duration = Duration::from_millis(500);

/// Whether `cmd`, a write of the stream, needs a value that is on disk.
#[cold]
fn needs_the_disk(store: &Store, db: usize, cmd: &[&[u8]]) -> bool {
    let cmd = cmd.iter().map(|arg| arg.to_vec()).collect();
    let needed = crate::store::promote::needed_by_transaction(store, db, &[cmd]);
    crate::store::promote::forget_met();
    needed
}

/// Have the values read back that what a turn begins with needs: the transaction
/// `whole`, or the first command of `stream`. Nothing is held meanwhile, and readers go
/// on. What it gives is to be held until the turn is over.
#[cold]
async fn read_before_turn(
    store: &Store,
    db: usize,
    whole: Option<&[Vec<Vec<u8>>]>,
    stream: &[u8],
) -> Result<crate::store::promote::Pins, Unread> {
    use crate::store::promote;
    let first;
    let commands = match whole {
        Some(commands) => commands,
        None => {
            let Some((_, cmd)) = parse_resp_command(stream) else {
                return Ok(Default::default());
            };
            first = [crate::replication::redis_internal::translate(cmd)
                .iter()
                .map(|arg| arg.to_vec())
                .collect::<Vec<_>>()];
            &first[..]
        }
    };
    let (began, mut pause) = (Instant::now(), AGAIN_FIRST);
    loop {
        if !promote::needed_by_transaction(store, db, commands) {
            return Ok(Default::default());
        }
        let reads = commands.iter().fold(promote::begin(store), |reads, cmd| {
            let cmd: Vec<&[u8]> = cmd.iter().map(Vec::as_slice).collect();
            reads.with_the_others(store, db, &cmd)
        });
        match reads.done().await {
            Ok(pins) => return Ok(pins),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && began.elapsed() < AGAIN_FOR => {
            }
            Err(e) => {
                let busy = e.kind() == std::io::ErrorKind::WouldBlock;
                let why = e.to_string();
                return Err(Unread { why, busy });
            }
        }
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(AGAIN_LONGEST);
    }
}

/// Built once when entering the master's replication byte stream — not per APPLY.
///
/// Previously every replicated command reconstructed channels, ACL, client registry,
/// latency, etc.; at high master throughput that dominated catch‑up latency after bursts.
pub(crate) struct ReplicationApplyEnv {
    /// Where an applied write's AOF record goes.
    ///
    /// Two callers with opposite requirements share this struct:
    ///
    /// * The **replication stream** must append. A replica that applies its
    ///   master's writes without logging them keeps an empty AOF, so promoting
    ///   it produces a durable-looking node with nothing on disk.
    /// * **AOF replay** must not. It is re-executing the log; appending would
    ///   write every record straight back into the file it is reading.
    aof_tx: Box<dyn crate::commands::ctx::AofSender>,
    /// False for replay (see above). When true, each command still re-checks
    /// `AOF_ENABLED` so a runtime `CONFIG SET appendonly` takes effect without
    /// waiting for the replica to reconnect.
    aof_live: bool,
    /// Draining task consumes stray hub messages if a command mistakenly propagates locally.
    discard_hub_tx: crate::replication::HubTx,
    /// Held only by [`Self::new_inert`], which has no runtime to spawn a drainer
    /// on. Keeping the receiver alive means a stray send buffers instead of
    /// failing; nothing should ever arrive, because every command applied
    /// through this env runs with `apply_replication: true` and so never
    /// reaches the propagation path at all.
    _inert_hub_rx: Option<crate::replication::HubRx>,
    lastsave: Arc<parking_lot::RwLock<i64>>,
    started_at: std::time::Instant,
    pubsub: crate::pubsub::PubSubHub,
    acl_store: crate::acl::AclStore,
    acl_log: crate::acl::SharedAclLog,
    slowlog: crate::slowlog::SharedSlowLog,
    latency: crate::latency::SharedLatencyTracker,
    cluster: std::sync::Arc<crate::cluster::ClusterState>,
    monitor_registry: crate::monitor::SharedMonitorRegistry,
    tracking_table: crate::tracking::TrackingTable,
    client_registry: crate::client_registry::ClientRegistry,
}

impl ReplicationApplyEnv {
    /// A transaction from the master, as one group to this node's AOF (and,
    /// were anything to go to the hub, there too). See
    /// [`crate::replication::PropagationGroup`].
    fn propagation_group<'a>(
        &'a self,
        repl_state: &'a ReplState,
    ) -> crate::replication::PropagationGroup<'a> {
        crate::replication::PropagationGroup::begin(
            repl_state,
            &self.discard_hub_tx,
            self.aof_tx.as_ref(),
        )
    }

    /// For the replication stream: applied writes are appended to this node's
    /// own AOF, and their client-visible side effects go to the server's real
    /// hubs (see [`ReplicaStarter`]).
    fn new(starter: &ReplicaStarter) -> Self {
        let (discard_hub_tx, mut hub_rx) = crate::replication::HubTx::channel();
        tokio::spawn(async move { while hub_rx.recv().await.is_some() {} });
        let mut env = Self::with_hub(
            discard_hub_tx,
            None,
            Box::new(crate::commands::ctx::GlobalAofSender),
            true,
        );
        env.pubsub = starter.pubsub.clone();
        env.client_registry = Arc::clone(&starter.client_registry);
        env.tracking_table = Arc::clone(&starter.tracking_table);
        env.monitor_registry = Arc::clone(&starter.monitor_registry);
        env
    }

    /// Same environment, but usable with no tokio runtime available, and with
    /// AOF appends disabled.
    ///
    /// AOF replay runs during startup, before (and on the io_uring path,
    /// entirely outside) the runtime that `new` needs for its drain task, so it
    /// keeps the receiver instead of spawning a consumer for it.
    pub(crate) fn new_inert() -> Self {
        let (discard_hub_tx, hub_rx) = crate::replication::HubTx::channel();
        Self::with_hub(
            discard_hub_tx,
            Some(hub_rx),
            Box::new(crate::commands::ctx::NoopAofSender),
            false,
        )
    }

    fn with_hub(
        discard_hub_tx: crate::replication::HubTx,
        inert_hub_rx: Option<crate::replication::HubRx>,
        aof_tx: Box<dyn crate::commands::ctx::AofSender>,
        aof_live: bool,
    ) -> Self {
        Self {
            aof_tx,
            aof_live,
            discard_hub_tx,
            _inert_hub_rx: inert_hub_rx,
            lastsave: Arc::new(parking_lot::RwLock::new(0i64)),
            started_at: std::time::Instant::now(),
            pubsub: crate::pubsub::PubSubHub::new(),
            acl_store: crate::acl::new_acl_store(""),
            acl_log: crate::acl::new_acl_log(),
            slowlog: crate::slowlog::new_slowlog(u64::MAX, 0),
            latency: crate::latency::new_latency_tracker(),
            cluster: std::sync::Arc::new(crate::cluster::ClusterState::new_disabled()),
            monitor_registry: crate::monitor::new_monitor_registry(),
            tracking_table: crate::tracking::new_tracking_table(),
            client_registry: crate::client_registry::new_client_registry(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_command(
        &self,
        cmd: Vec<Vec<u8>>,
        store: &Store,
        repl_state: &Arc<ReplState>,
        index_store: &IndexStore,
        dict_store: &DictStore,
        wait_table: &Arc<WaitTable>,
        ts_index: &SharedTsIndex,
        config: &Arc<Config>,
        compaction_tx: &CompactionTx,
        selected_db: &mut usize,
        watch_registry: &dyn crate::watch::WatchNotifier,
        peer_addr: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::replication::keydb::{self, Translated};
        // Redis 8.12's bitmap commands no client sends: as string ones.
        let cmd = crate::replication::redis_internal::translate_owned(cmd);
        // What KeyDB sends that Redis does not: member TTLs (`EXPIREMEMBER`),
        // applied as hash-field TTLs, or set-member TTLs on a set, and
        // `RREPLAY`, refused. Any other command is applied as it is, with
        // nothing done first.
        let (cmd, member_ttl) = if keydb::is_keydb_command(&cmd) {
            match keydb::translate(cmd)? {
                Translated::AsIs(cmd) => (cmd, None),
                Translated::MemberTtl {
                    command,
                    set_command,
                    what,
                } => (command, Some((set_command, what))),
            }
        } else {
            (cmd, None)
        };
        let mut out = self.execute_applied(
            cmd,
            store,
            repl_state,
            index_store,
            dict_store,
            wait_table,
            ts_index,
            config,
            compaction_tx,
            selected_db,
            watch_registry,
            peer_addr,
        )?;
        if let Some((set_command, what)) = member_ttl
            && out.starts_with(b"-WRONGTYPE")
        {
            out = self.execute_applied(
                set_command,
                store,
                repl_state,
                index_store,
                dict_store,
                wait_table,
                ts_index,
                config,
                compaction_tx,
                selected_db,
                watch_registry,
                peer_addr,
            )?;
            if out.starts_with(b"-WRONGTYPE") {
                return Err(Box::new(keydb::Unfollowable(what)));
            }
        }
        if !out.is_empty() && out[0] == b'-' {
            let tail = out.len().min(512);
            log_warn!(
                "Replication: Replicated command error (non-fatal): {}",
                String::from_utf8_lossy(&out[..tail])
            );
        }
        Ok(())
    }

    /// One write from the master, applied; its reply. An error if the disk kept it
    /// from being applied.
    #[allow(clippy::too_many_arguments)]
    fn execute_applied(
        &self,
        cmd: Vec<Vec<u8>>,
        store: &Store,
        repl_state: &Arc<ReplState>,
        index_store: &IndexStore,
        dict_store: &DictStore,
        wait_table: &Arc<WaitTable>,
        ts_index: &SharedTsIndex,
        config: &Arc<Config>,
        compaction_tx: &CompactionTx,
        selected_db: &mut usize,
        watch_registry: &dyn crate::watch::WatchNotifier,
        peer_addr: &str,
    ) -> Result<Vec<u8>, Unread> {
        use crate::commands::ctx::Ctx;
        use crate::commands::execute_command;
        use crate::commands::handler;

        // A write the master made, or one the AOF holds, is applied to the
        // keys as they were when it was made: none of them has expired here
        // that the master has not said so of, by a `DEL` further on. A
        // master that sends no such `DEL`s (before 1.1.3) expired keys by
        // its clock alone, and its writes are applied as replicas applied
        // them then: to a key past its time here, as to no key.
        // So with hash fields, each held or not as the master sends its
        // deletions or not.
        let _hold = crate::expiry::hold_of(
            repl_state.master_propagates_expiry.load(Ordering::Relaxed),
            repl_state
                .master_propagates_field_expiry
                .load(Ordering::Relaxed),
        );
        let _ = handler::take_unread();
        let reply = execute_command(Ctx {
            cmd: cmd.iter().map(Vec::as_slice).collect(),
            store,
            lastsave: &self.lastsave,
            selected_db,
            aof_tx: self.aof_tx.as_ref(),
            // Re-read per command so `CONFIG SET appendonly yes` on a running
            // replica starts logging immediately.
            aof_enabled: self.aof_live
                && crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed),
            config,
            started_at: &self.started_at,
            index_store,
            dict_store,
            wait_table,
            ts_index,
            pubsub: &self.pubsub,
            hub_tx: &self.discard_hub_tx,
            repl_state,
            watch_registry,
            client_id: 0,
            client_registry: &self.client_registry,
            // Applying a replicated write locally, not replying to a real client.
            resp: 2,
            acl_store: &self.acl_store,
            acl_log: &self.acl_log,
            slowlog: &self.slowlog,
            latency: &self.latency,
            compaction_tx,
            cluster: &self.cluster,
            bypass_cluster_check: true,
            apply_replication: true,
            skip_write_side_effects: false,
            peer_addr,
            // Not read here: this context bypasses the cluster check.
            peer_ipv6: false,
            monitor_registry: &self.monitor_registry,
            authenticated_user: "default",
            tracking_table: &self.tracking_table,
            blocking: None,
        });
        match handler::take_unread() {
            None => Ok(reply),
            Some(unread) => {
                let why = reply.strip_prefix(b"-").unwrap_or(&reply);
                Err(Unread {
                    why: String::from_utf8_lossy(why).trim_end().to_string(),
                    busy: unread == handler::Unread::Busy,
                })
            }
        }
    }
}

/// For a test: `cmd` run as a client of a master runs it, its writes queued
/// on `hub_tx` (which `repl_state` must feed for them to be). Returns the
/// reply.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_as_client(
    env: &ReplicationApplyEnv,
    cmd: &[&[u8]],
    store: &Store,
    repl_state: &Arc<ReplState>,
    index_store: &IndexStore,
    hub_tx: &crate::replication::HubTx,
    watch_registry: &dyn crate::watch::WatchNotifier,
) -> Vec<u8> {
    use crate::commands::ctx::Ctx;
    let config = Arc::new(crate::config::Config::default());
    let dict_store = crate::vector::new_dict_store();
    let wait_table = Arc::new(crate::wait_table::WaitTable::new());
    let ts_index = crate::store::new_ts_index();
    let (compaction_tx, _compaction_rx) = crate::vector::new_compaction_channel();
    let mut selected_db = 0usize;
    crate::commands::execute_command(Ctx {
        cmd: cmd.to_vec(),
        store,
        lastsave: &env.lastsave,
        selected_db: &mut selected_db,
        aof_tx: env.aof_tx.as_ref(),
        aof_enabled: false,
        config: &config,
        started_at: &env.started_at,
        index_store,
        dict_store: &dict_store,
        wait_table: &wait_table,
        ts_index: &ts_index,
        pubsub: &env.pubsub,
        hub_tx,
        repl_state,
        watch_registry,
        client_id: 1,
        client_registry: &env.client_registry,
        resp: 2,
        acl_store: &env.acl_store,
        acl_log: &env.acl_log,
        slowlog: &env.slowlog,
        latency: &env.latency,
        compaction_tx: &compaction_tx,
        cluster: &env.cluster,
        bypass_cluster_check: true,
        apply_replication: false,
        skip_write_side_effects: false,
        peer_addr: "client:test",
        peer_ipv6: false,
        monitor_registry: &env.monitor_registry,
        authenticated_user: "default",
        tracking_table: &env.tracking_table,
        blocking: None,
    })
}

/// The address to list a replica under: the IP it announced via `REPLCONF
/// ip-address`, else its connection's IP, with the port it announced via
/// `REPLCONF listening-port` when it announced one. Falling back to the
/// connection's source port (as this always used to) reports an ephemeral
/// port nobody can connect to.
pub(crate) fn replica_endpoint(
    peer_addr: &str,
    ip_address: Option<String>,
    listening_port: Option<u16>,
) -> (String, u16) {
    let (peer_ip, source_port) = peer_ip_port(peer_addr);
    let ip = ip_address.unwrap_or(peer_ip);
    match listening_port {
        Some(p) if p != 0 => (ip, p),
        _ => (ip, source_port),
    }
}

/// Split `peer_addr` from the accepted TCP connection into INFO `slaveN:ip` / `port` fields.
pub(crate) fn peer_ip_port(peer_addr: &str) -> (String, u16) {
    use std::net::SocketAddr;
    if let Ok(sa) = peer_addr.parse::<SocketAddr>() {
        return match sa {
            SocketAddr::V4(v4) => (v4.ip().to_string(), v4.port()),
            SocketAddr::V6(v6) => (v6.ip().to_string(), v6.port()),
        };
    }
    if let Some((host, port_s)) = peer_addr.rsplit_once(':')
        && let Ok(p) = port_s.parse::<u16>()
    {
        return (host.to_string(), p);
    }
    (peer_addr.to_string(), 0)
}

/// Called when a client sends PSYNC — this connection is now a replica.
/// We send the full RDB dump then register with the hub to receive
/// ongoing write command propagation.
#[allow(clippy::too_many_arguments)]
pub async fn handle_replica_connection<R, W>(
    reader: R,
    // The socket's writing half, which the writer task behind `resp_tx`
    // writes to: the payload of a full sync is written to it directly.
    writer: Arc<tokio::sync::Mutex<W>>,
    resp_tx: mpsc::Sender<Vec<u8>>,
    write_task: tokio::task::JoinHandle<()>,
    store: store::Store,
    _lastsave: Arc<parking_lot::RwLock<i64>>,
    _aof_tx: crate::aof::AofTx,
    _aof_enabled: bool,
    _config: Arc<crate::config::Config>,
    _started_at: Arc<std::time::Instant>,
    index_store: crate::vector::IndexStore,
    _dict_store: crate::vector::DictStore,
    _wait_table: Arc<crate::wait_table::WaitTable>,
    _ts_index: store::SharedTsIndex,
    _pubsub: crate::pubsub::PubSubHub,
    hub_tx: crate::replication::HubTx,
    repl_state: Arc<crate::replication::ReplState>,
    peer_addr: String,
    // Legacy `SYNC` omits `+FULLRESYNC`; first payload is `$len\r\n` + RDB (Redis test helper attach_to_replication_stream).
    legacy_sync: bool,
    _leftover: Vec<u8>,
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
    // The connection's `CLIENT KILL` signal: it ends the link (#595).
    mut kill_rx: crate::client_registry::KillRx,
) -> Result<(), Box<dyn std::error::Error>>
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
    W: tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let rollback_hub = |hub: &crate::replication::HubTx, id: u64| {
        let _ = hub.send(crate::replication::HubMsg::Deregister(id));
    };

    let replica_id = crate::replication::next_replica_id();
    repl_state.note_replica_node_id(replica_id, node_id);
    repl_state.note_replica_run_id(replica_id, run_id, listening_port);

    // ── 1. The stream queue. The hub starts filling it at the cut below.
    // Must be **unbounded**: the forwarding task doesn't drain until the payload is sent; a bounded
    // queue hits capacity during long dumps and evicts the replica (connected_slaves goes to 0).
    let (replica_tx, replica_rx) = mpsc::unbounded_channel::<crate::replication::ReplPayload>();
    let (rdb_enqueued_tx, rdb_enqueued_rx) = tokio::sync::oneshot::channel();
    // Shared with the hub: it increments this on enqueue, we decrement it after each
    // batch is written. Lets the hub evict us if we fall far enough behind instead of
    // queueing an unbounded backlog — see `replication::mod::start_hub`.
    let pending_bytes = Arc::new(crate::replication::ReplicaQueue::default());
    // Frees what is queued however the forwarder ends, and says so.
    let mut replica_rx = crate::replication::QueueRx::new(replica_rx, Arc::clone(&pending_bytes))
        .publishing_to(&repl_state);

    // The forwarder writes to the socket itself, one batch at a time, as the
    // io_uring loop's does. Handed to the writer task, the replica's queue
    // was emptied into the writer's at memory speed, however slowly the
    // replica read: memory counted against `maxmemory`, where the replica's
    // own queue is not (#284).
    let writer_fwd = Arc::clone(&writer);
    let write_batch = move |batch: Vec<u8>| {
        let writer = Arc::clone(&writer_fwd);
        async move {
            crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(batch.len() as u64, Ordering::Relaxed);
            crate::stats::TOTAL_NET_REPL_OUTPUT_BYTES
                .fetch_add(batch.len() as u64, Ordering::Relaxed);
            crate::stats::record_write();
            crate::server::write_whole(&mut *writer.lock().await, &batch)
                .await
                .is_ok()
        }
    };
    let pending_bytes_fwd = Arc::clone(&pending_bytes);
    let forward_task = tokio::spawn(async move {
        if rdb_enqueued_rx.await.is_err() {
            return;
        }
        // Fewer replica-socket packets / writer wakeups than one Vec per propagated write.
        const BATCH_MAX_BYTES: usize = 4 * 1024 * 1024;

        loop {
            let first = match replica_rx.recv().await {
                Some(p) => p,
                None => break,
            };
            // Tests: held here while the file `KIVIDB_TEST_STREAM_STALL`
            // names exists.
            if let Some(path) = test_stream_stall() {
                while path.exists() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            if pending_bytes_fwd.abandoned() {
                // Let go of for falling too far behind: what is queued is
                // freed now, as `replica_rx` is dropped, not sent (see
                // `ReplicaQueue::abandon`).
                return;
            }

            // What is queued now, in one buffer of its size. Part of the
            // replica's queue until it is written, as Redis's output buffer
            // is until it reaches the socket: left out of what `maxmemory`
            // is measured against, and held to the replica's limits (a
            // replica that stops reading is let go of at its limit, and this
            // write with it). See `QueueRx::batch`.
            let crate::replication::StreamBatch {
                buf: batch,
                held,
                closed,
            } = replica_rx.batch(first, BATCH_MAX_BYTES);
            let len = batch.len();
            if closed {
                if pending_bytes_fwd.abandoned() {
                    drop(batch);
                } else {
                    write_batch(batch).await;
                }
                replica_rx.written(len, held);
                return;
            }
            let written = write_batch(batch).await;
            replica_rx.written(len, held);
            if !written {
                break;
            }
        }
    });

    // ── 2. The ACK reader, started before a full sync is made, so that a
    // replica that closes its side meanwhile is let go of at once.
    // The replica sends REPLCONF ACK <offset> every second once it streams.
    // We must drain the socket or the kernel buffer fills and TCP stalls.
    let hub_tx_ack = hub_tx.clone();
    let mut ack_reader_task = EndsWithUs(tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut reader = reader;
        let mut buf = Vec::with_capacity(128);
        let mut tmp = [0u8; 128];
        loop {
            match reader.read(&mut tmp).await {
                Ok(0) | Err(_) => break, // replica disconnected
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    // Parse all complete RESP commands in buf
                    let mut pos = 0;
                    while let Some((consumed, cmd)) =
                        crate::resp::parse::parse_resp_command(&buf[pos..])
                    {
                        if let Some(offset) = ack_offset(&cmd) {
                            // Out of the writes' order: see `HubTx::send_ack`.
                            let _ = hub_tx_ack.send_ack(replica_id, offset);
                        }
                        pos += consumed;
                    }
                    if pos > 0 {
                        buf.drain(0..pos);
                    }
                    // An ACK is a few dozen bytes: a replica that sends this
                    // much that is not one is not a replica.
                    if buf.len() > ACK_PENDING_MAX {
                        log_warn!(
                            "Replication: replica {replica_id} sent what is not REPLCONF ACK; disconnecting it"
                        );
                        break;
                    }
                }
            }
        }
    }));

    // ── 3. A replica that only lost its connection is sent what it missed.
    // Failing that, take the cut: register with the hub and serialise the
    // dataset at one instant, so every write is in exactly one of {payload,
    // stream}.
    let (peer_ip, peer_port) = replica_endpoint(&peer_addr, ip_address, listening_port);
    let endpoint = format!("{peer_ip}:{peer_port}");
    let queue = Arc::clone(&pending_bytes);
    let registration = crate::replication::ReplicaRegistration {
        replica_id,
        addr: peer_addr.clone(),
        peer_ip,
        peer_port,
        tx: replica_tx,
        pending_bytes,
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
                let index_store = Arc::clone(&index_store);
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
                    _ = &mut ack_reader_task.0 => {
                        // Let go of once it has ended: it may be yet to register
                        // the replica.
                        queue.note_replica_left();
                        let _ = making.await;
                        rollback_hub(&hub_tx, replica_id);
                        return Ok(());
                    }
                    // One that cannot be sent is the reader's to notice.
                    _ = alive.tick(), if empty_lines_announced && !legacy_sync => {
                        let _ = crate::server::write_whole(&mut *writer.lock().await, b"\n").await;
                    }
                }
            };
            match made {
                Ok(Ok(v)) => Some(v),
                Ok(Err(e)) => {
                    rollback_hub(&hub_tx, replica_id);
                    return Err(e.into());
                }
                Err(e) => {
                    rollback_hub(&hub_tx, replica_id);
                    return Err(e.into());
                }
            }
        }
    };

    // ── 4. `+CONTINUE`; or `+FULLRESYNC` (omitted for legacy pre-PSYNC
    // `SYNC\r\n`) and then the payload.
    let mut frames: Vec<Vec<u8>> = Vec::with_capacity(3);
    // The payload is not counted against `maxmemory` until it is written
    // (#284).
    let mut payload_not_counted = None;
    // Outside the stream: offsets do not count it.
    let word = repl_state.psync_words(vset_quant_announced, slot_imports_announced);
    match full_sync {
        None => frames.push(format!("+CONTINUE {}{word}\r\n", repl_state.repl_id()).into_bytes()),
        Some(sync) => {
            if !legacy_sync {
                frames.push(sync.announcement(&repl_state.repl_id(), &word).into_bytes());
            }
            frames.push(format!("${}\r\n", sync.payload.len()).into_bytes());
            frames.push(sync.payload);
            payload_not_counted = Some(sync.not_counted);
            if let Some(replica) = repl_state.replica(replica_id) {
                replica.set_state(crate::replication::ReplicaState::SendBulk);
            }
        }
    }
    let full = frames.len() > 1;
    // A full sync's payload is ready: from here the replica is timed out on
    // its taking it (`ReplState::replica_timed_out`).
    let sync_progress = if full {
        repl_state.replica(replica_id)
    } else {
        None
    };
    if let Some(progress) = &sync_progress {
        progress.note_sync_progress();
    }

    // Written here, as the io_uring loop writes them, not queued for the
    // writer task: the forwarder starts once the payload is written, so the
    // writes made meanwhile wait in the replica's own queue, which is not
    // counted against `maxmemory`, rather than in the writer's behind the
    // payload, which was; and the payload is let go of once it is written.
    // Nothing is queued for the writer task before these.
    //
    // Raced against the replica going silent, being let go of, or closing its
    // side. One that takes no part of the payload for `repl-timeout`, or
    // that stops reading and whose queue passes its limit (#542), is let go
    // of then, and the payload and its queue with it: the payload is written
    // in parts of at most `SYNC_WRITE_MAX` bytes, each part the replica takes
    // noted (`ReplicaProgress::note_sync_progress`).
    let sent = {
        use tokio::io::AsyncWriteExt;
        let mut out = writer.lock().await;
        let progress = sync_progress.as_deref();
        let write_frames = async {
            for frame in frames {
                let mut at = 0;
                while at < frame.len() {
                    let end = frame.len().min(at + crate::replication::SYNC_WRITE_MAX);
                    let n = match out.write(&frame[at..end]).await {
                        Ok(0) | Err(_) => return false,
                        Ok(n) => n,
                    };
                    at += n;
                    crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
                    crate::stats::TOTAL_NET_REPL_OUTPUT_BYTES
                        .fetch_add(n as u64, Ordering::Relaxed);
                    if let Some(progress) = progress {
                        progress.note_sync_progress();
                    }
                }
            }
            true
        };
        tokio::select! {
            sent = write_frames => sent,
            silent = repl_state.replica_timed_out(replica_id) => {
                if silent {
                    log_warn!(
                        "Replication: disconnecting replica {endpoint}: it took no part of its full sync for {} s (repl-timeout)",
                        repl_state.repl_timeout().as_secs()
                    );
                } else {
                    log_warn!("Replication: replica {endpoint} let go of during its full sync");
                }
                false
            }
            _ = &mut ack_reader_task.0 => {
                log_warn!("Replication: replica {endpoint} closed its connection before its sync was sent");
                false
            }
        }
    };
    if let Some(progress) = &sync_progress {
        progress.note_sync_written();
    }
    if !sent {
        rollback_hub(&hub_tx, replica_id);
        drop(rdb_enqueued_tx);
        forward_task.abort();
        ack_reader_task.0.abort();
        return Ok(());
    }
    drop(payload_not_counted);

    let _ = rdb_enqueued_tx.send(());
    if full {
        log_info!("Replication: Sent full RDB to replica; streaming queued writes from hub");
    }

    // ── 5. Wait for write_task (replica disconnect closes resp_tx), or for
    // `forward_task` to end on its own — which also happens when the hub evicts us
    // for exceeding the backlog byte limit (it drops our `tx`, closing the channel
    // `forward_task` reads from). Either way, force the socket writer closed so the
    // whole connection tears down instead of the reader lingering on a live replica
    // the hub has already forgotten about.
    let mut write_task = write_task;
    let mut forward_task = forward_task;
    tokio::select! {
        _ = &mut write_task => {}
        _ = &mut forward_task => {
            drop(resp_tx);
        }
        // `CLIENT KILL`: the link ends here, as on the io_uring loop, where
        // the kill shuts the socket. The replica connects again and is
        // continued from the backlog.
        Ok(()) = &mut kill_rx => {
            log_info!("Replication: Link to replica {endpoint} killed by CLIENT KILL");
            forward_task.abort();
            write_task.abort();
        }
        // The replica closed its side, or sent what is not an ACK: the
        // link ends now, as on the io_uring loop, not at the next write
        // that fails or at `repl-timeout`.
        _ = &mut ack_reader_task.0 => {
            forward_task.abort();
            write_task.abort();
        }
        // A replica that has gone silent, or that the hub has let go of:
        // see `ReplState::replica_timed_out`.
        silent = repl_state.replica_timed_out(replica_id) => {
            if silent {
                log_warn!(
                    "Replication: disconnecting timedout replica {endpoint}: no REPLCONF ACK for {} s (repl-timeout)",
                    repl_state.repl_timeout().as_secs()
                );
            }
            forward_task.abort();
            write_task.abort();
        }
    }
    // However the connection ended, its forwarder ends with it: left
    // running, it held the replica's queue after the hub had forgotten it.
    forward_task.abort();
    ack_reader_task.0.abort();

    // Hub drops channel list + ACK + connected_slaves (paired with hub RegisterChannel fetch_add).
    let _ = hub_tx.send(crate::replication::HubMsg::Deregister(replica_id));
    log_info!("Replication: Replica disconnected");
    Ok(())
}

/// A task that is ended when this is dropped.
struct EndsWithUs(tokio::task::JoinHandle<()>);

impl Drop for EndsWithUs {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod repl_apply_env_tests {
    use super::ReplicationApplyEnv;
    use crate::replication::ReplState;

    #[tokio::test]
    async fn replication_apply_env_reuses_scaffold_for_many_writes() {
        let cfg = std::sync::Arc::new(crate::config::Config::default_replica());
        let store = crate::store::new_store(cfg.databases);
        let repl_state = std::sync::Arc::new(ReplState::new_master());
        let index = crate::vector::new_index_store();
        let dict = crate::vector::new_dict_store();
        let wait = std::sync::Arc::new(crate::wait_table::WaitTable::new());
        let ts = crate::store::new_ts_index();
        let (compaction_tx, compaction_rx) = crate::vector::new_compaction_channel();
        drop(compaction_rx);
        let (hub_tx, _hub_rx) = crate::replication::HubTx::channel();
        let starter = super::ReplicaStarter {
            store: std::sync::Arc::clone(&store),
            index_store: std::sync::Arc::clone(&index),
            dict_store: std::sync::Arc::clone(&dict),
            wait_table: std::sync::Arc::clone(&wait),
            ts_index: std::sync::Arc::clone(&ts),
            config: std::sync::Arc::clone(&cfg),
            compaction_tx: compaction_tx.clone(),
            repl_state: std::sync::Arc::clone(&repl_state),
            hub_tx,
            pubsub: crate::pubsub::PubSubHub::new(),
            client_registry: crate::client_registry::new_client_registry(),
            tracking_table: crate::tracking::new_tracking_table(),
            monitor_registry: crate::monitor::new_monitor_registry(),
        };
        let env = ReplicationApplyEnv::new(&starter);

        let mut db = 0usize;
        let peer = "replica:test".to_string();

        const N: u32 = 1024;
        for i in 0..N {
            let ks = format!("rk{i}");
            env.apply_command(
                vec![b"SET".to_vec(), ks.as_bytes().to_vec(), b"v".to_vec()],
                &store,
                &repl_state,
                &index,
                &dict,
                &wait,
                &ts,
                &cfg,
                &compaction_tx,
                &mut db,
                &crate::watch::NoopWatchRegistry,
                peer.as_str(),
            )
            .expect("apply SET");
        }

        env.apply_command(
            vec![b"GET".to_vec(), br"rk0".to_vec()],
            &store,
            &repl_state,
            &index,
            &dict,
            &wait,
            &ts,
            &cfg,
            &compaction_tx,
            &mut db,
            &crate::watch::NoopWatchRegistry,
            peer.as_str(),
        )
        .unwrap();

        let shard = crate::store::get_shard(&store[0], "rk0");
        let map = shard.read();
        match map.get("rk0") {
            Some(crate::store::ValueRef::String(b)) => assert_eq!(&b[..], b"v"),
            _ => panic!("unexpected value variant for rk0"),
        }
    }
}

/// Regression coverage for a live bug found via `smoke/replication_blackbox.sh`
/// against a real 3-container re-point: a replica moved from master-a to
/// master-b reported `master_link_status:down` in `INFO replication`
/// indefinitely, even though both the connection log and every other
/// replication-state field showed the re-point had fully succeeded.
///
/// Root cause: link state is shared, but a re-point briefly runs two
/// replication sessions concurrently — the new task connects and starts
/// streaming before the superseded task notices its epoch is stale and
/// returns. The superseded task's `SlaveUpstreamGuard` then drops and (pre-fix)
/// unconditionally cleared the flag, clobbering the new task's state. These
/// tests exercise the guard's generation bookkeeping directly — no networking
/// involved, so they catch the exact race the container-level test found, at
/// unit-test speed.
#[cfg(test)]
mod slave_upstream_guard_tests {
    use super::{SlaveUpstreamGuard, lose_position};
    use crate::replication::{LinkState, ReplState};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    fn up(rs: &ReplState) -> bool {
        rs.slave_link_up.load(Ordering::Acquire)
    }

    /// An open socket is not a
    /// healthy link. The link is only up once the dataset is synced.
    #[test]
    fn connecting_and_syncing_are_not_up() {
        let rs = Arc::new(ReplState::new_master());
        let epoch = rs.begin_replication_epoch();
        let guard = SlaveUpstreamGuard::connect(&rs, epoch);
        assert!(!up(&rs), "a link that is still connecting must report down");
        assert_eq!(rs.link_state(), LinkState::Connecting);

        guard.mark_syncing();
        assert!(!up(&rs), "a link that is still syncing must report down");
        assert_eq!(rs.link_state(), LinkState::Sync);

        guard.mark_synced();
        assert!(up(&rs));
        assert_eq!(rs.link_state(), LinkState::Connected);
    }

    /// The position is the newest session's, whatever one before it finds out late.
    #[test]
    fn a_superseded_session_leaves_the_position_alone() {
        let state = ReplState::new_master();
        let point = |offset| {
            Some(crate::replication::ResyncPoint {
                repl_id: "a".repeat(40),
                offset,
                db: 0,
            })
        };
        let first = state.begin_replication_epoch();
        state.set_resync_point(point(1));
        let second = state.begin_replication_epoch();
        state.set_resync_point(point(2));
        assert!(!lose_position(&state, first));
        let kept = state.resync_point.lock().as_ref().map(|point| point.offset);
        assert_eq!(kept, Some(2));
        assert!(lose_position(&state, second));
        assert!(state.resync_point.lock().is_none());
    }

    #[test]
    fn a_superseded_task_cannot_claim_the_link() {
        let rs = Arc::new(ReplState::new_master());
        let stale_gen = rs.begin_replication_epoch();
        rs.begin_replication_epoch(); // supersede before connect() even runs
        let guard = SlaveUpstreamGuard::connect(&rs, stale_gen);
        guard.mark_synced();
        assert!(
            !up(&rs),
            "a task that was already superseded must not mark the link up"
        );
    }

    #[test]
    fn drop_marks_the_link_down_when_still_the_current_generation() {
        let rs = Arc::new(ReplState::new_master());
        let epoch = rs.begin_replication_epoch();
        {
            let guard = SlaveUpstreamGuard::connect(&rs, epoch);
            guard.mark_synced();
            assert!(up(&rs));
        }
        assert!(
            !up(&rs),
            "an ordinary disconnect, with no re-point since, must clear the flag"
        );
        assert_eq!(rs.link_state(), LinkState::Connect);
        assert!(rs.master_link_down_since_seconds().is_some());
    }

    /// The actual bug: a re-point's new task connects and marks the link up,
    /// *then* the superseded old task's guard finally drops. The drop must be
    /// a no-op — it must not clobber the newer generation's state.
    #[test]
    fn stale_guard_drop_does_not_clobber_a_newer_generations_link_state() {
        let rs = Arc::new(ReplState::new_master());
        let old_gen = rs.begin_replication_epoch();
        let old_guard = SlaveUpstreamGuard::connect(&rs, old_gen);
        old_guard.mark_synced();
        assert!(up(&rs));

        // Re-point: a new task claims a newer generation and syncs — exactly
        // what REPLICAOF does while already a slave.
        let new_gen = rs.begin_replication_epoch();
        let new_guard = SlaveUpstreamGuard::connect(&rs, new_gen);
        new_guard.mark_synced();
        assert!(up(&rs));

        // The superseded old task's guard finally drops (its loop noticed the
        // epoch mismatch and returned). Before the fix, this unconditionally
        // marked the link down despite the new generation's connection being
        // fully live and streaming.
        drop(old_guard);
        assert!(
            up(&rs),
            "a superseded task's cleanup must not clear a newer generation's live link"
        );
    }
}

/// A full resync from an empty
/// master silently discarded a larger local dataset.
#[cfg(test)]
mod full_sync_guard_tests {
    use super::{LostHistory, full_sync_refusal, full_sync_refusal_with, load_full_sync_payload};
    use crate::replication::FullSyncGuard;

    #[test]
    fn an_empty_master_is_refused_when_the_replica_holds_data() {
        let reason = full_sync_refusal(FullSyncGuard::Empty, 50, 502, 0).expect("must refuse");
        assert!(reason.contains("502"), "{reason}");
    }

    /// The first sync of a fresh replica, and any sync where there is nothing
    /// local to lose, must go through untouched.
    #[test]
    fn nothing_local_means_nothing_to_protect() {
        for guard in [
            FullSyncGuard::Off,
            FullSyncGuard::Empty,
            FullSyncGuard::Shrink,
        ] {
            assert!(full_sync_refusal(guard, 50, 0, 0).is_none());
            assert!(full_sync_refusal(guard, 50, 0, 1_000).is_none());
        }
    }

    #[test]
    fn off_accepts_everything() {
        assert!(full_sync_refusal(FullSyncGuard::Off, 50, 1_000_000, 0).is_none());
        assert!(full_sync_refusal_with(FullSyncGuard::Off, 50, 1_000_000, 1, true).is_none());
    }

    /// Whether a full sync's master lost the stream this replica's dataset
    /// is from: its own cluster master, under another replication id (or
    /// none known), however long ago the link went down; then a takeover
    /// only when `may_take_over` allows it. Not the same id (a master
    /// flushed on purpose keeps its id), nor a master its dataset is not
    /// from.
    #[test]
    fn a_master_lost_its_stream_whenever_its_id_changed() {
        let m = || Some("m".repeat(40));
        let lost = LostHistory::of(m(), m(), Some("old"), "new", false);
        assert!(lost.lost, "cut off long ago: still held to the ratio");
        assert_eq!(lost.take_over_from, None, "but not taken over from");
        let lost = LostHistory::of(m(), m(), Some("old"), "new", true);
        assert!(lost.lost);
        assert_eq!(lost.take_over_from, m());
        assert!(LostHistory::of(m(), m(), None, "new", false).lost);
        assert!(!LostHistory::of(m(), m(), Some("same"), "same", true).lost);
        let other = Some("o".repeat(40));
        assert!(!LostHistory::of(m(), other, Some("old"), "new", true).lost);
        assert!(!LostHistory::of(m(), None, Some("old"), "new", true).lost);
        assert!(!LostHistory::of(None, None, Some("old"), "new", true).lost);
    }

    /// A refused sync is followed by a takeover only from a master this
    /// replica was streaming from within `repl-timeout`, and that has been
    /// up for less than the shortest lost-dataset hold (30 s): one up for
    /// longer may have served writes of its own. A replica that was stopped
    /// for long counts from when it last streamed, not from when it noticed
    /// the link go down; one that has not streamed since it started, and a
    /// master whose uptime is not known, do not qualify.
    #[test]
    fn a_takeover_follows_a_refusal_only_from_a_master_just_restarted() {
        use super::may_take_over;
        let timeout = 60_000;
        let now = 10_000_000;
        assert!(may_take_over(now - 2_000, now, timeout, Some(3)));
        assert!(may_take_over(now - timeout, now, timeout, Some(29)));
        assert!(
            !may_take_over(now - timeout - 1, now, timeout, Some(3)),
            "stopped too long"
        );
        assert!(
            !may_take_over(0, now, timeout, Some(3)),
            "not in step since it started"
        );
        assert!(
            !may_take_over(now - 2_000, now, timeout, Some(30)),
            "may have served"
        );
        assert!(!may_take_over(now - 2_000, now, timeout, Some(3_600)));
        assert!(
            !may_take_over(now - 2_000, now, timeout, None),
            "uptime not known"
        );
    }

    /// The keys a replica counts against the master's are those that have
    /// not expired by its clock: keys past their time, kept until the
    /// master's `DEL` comes or loaded from an AOF, are not.
    #[test]
    fn keys_past_their_time_are_not_counted_against_the_master() {
        use super::count_keys;
        use crate::shared_bytes::SharedBytes;
        use crate::types::KiviDBValue;
        let store = crate::store::new_store(1);
        let now = crate::commands::helpers::now_ms();
        let put = |key: String, at: Option<u64>| {
            drop(
                crate::store::get_shard(&store[0], &key)
                    .write()
                    .insert_expiring(
                        key.as_bytes(),
                        KiviDBValue::String(SharedBytes::from(&b"v"[..])),
                        at,
                    ),
            );
        };
        for i in 0..10 {
            put(format!("live{i}"), None);
        }
        for i in 0..30 {
            put(format!("gone{i}"), Some(now - 1_000));
        }
        for i in 0..5 {
            put(format!("later{i}"), Some(now + 60_000));
        }
        assert_eq!(count_keys(&store), 15);
    }

    /// A full sync that ends before it touches the dataset (refused, cut
    /// short) puts back what the node was: as fit to be promoted, and as
    /// old, as before it began. One that has begun to replace the dataset
    /// leaves it unfinished; a node promoted meanwhile keeps what the
    /// promotion made it.
    #[test]
    fn a_full_sync_that_never_touched_the_dataset_leaves_the_node_as_it_was() {
        use super::FullSyncStart;
        use crate::replication::ReplState;
        use std::sync::atomic::Ordering;
        let rs = ReplState::new_master();
        rs.become_slave();
        let generation = rs.begin_replication_epoch();
        rs.note_in_step();
        let in_step = rs.in_step_ms.load(Ordering::SeqCst);
        let unfinished = |rs: &ReplState| rs.full_sync_unfinished.load(Ordering::SeqCst);
        {
            let _started = FullSyncStart::begin(&rs, generation);
            assert!(unfinished(&rs));
            assert_eq!(rs.in_step_ms.load(Ordering::SeqCst), 0);
        }
        assert!(!unfinished(&rs), "refused: as it was");
        assert_eq!(rs.in_step_ms.load(Ordering::SeqCst), in_step);

        {
            let mut started = FullSyncStart::begin(&rs, generation);
            started.dataset_touched();
        }
        assert!(unfinished(&rs), "its dataset is being replaced");
        {
            let _started = FullSyncStart::begin(&rs, generation);
        }
        assert!(
            unfinished(&rs),
            "a refused sync does not finish an earlier one"
        );

        rs.note_in_step();
        let started = FullSyncStart::begin(&rs, generation);
        rs.become_master();
        drop(started);
        assert!(!unfinished(&rs));
        assert_eq!(
            rs.in_step_ms.load(Ordering::SeqCst),
            0,
            "a master is in step with no master"
        );
    }

    /// The master restarted without the stream this replica's dataset is
    /// from: in `empty` mode too, a dataset below the ratio is refused (the
    /// AKS run's master had 987 keys to the replica's 25939), and one about
    /// the replica's size — a master back from its AOF — is followed.
    #[test]
    fn a_master_that_lost_its_stream_is_held_to_the_ratio() {
        let r = full_sync_refusal_with(FullSyncGuard::Empty, 50, 25_939, 987, true);
        assert!(r.is_some_and(|r| r.contains("restarted without")));
        assert!(full_sync_refusal_with(FullSyncGuard::Empty, 50, 25_939, 25_900, true).is_none());
        // Not the same history: as before.
        assert!(full_sync_refusal_with(FullSyncGuard::Empty, 50, 25_939, 987, false).is_none());
    }

    /// `empty` is the narrow default: a master with *some* data is the
    /// authority, however much smaller it is.
    #[test]
    fn empty_mode_only_refuses_a_keyless_master() {
        assert!(full_sync_refusal(FullSyncGuard::Empty, 50, 1_000, 1).is_none());
        assert!(full_sync_refusal(FullSyncGuard::Empty, 50, 1_000, 0).is_some());
    }

    #[test]
    fn shrink_mode_refuses_below_the_ratio() {
        // 50%: 499 of 1000 is refused, 500 of 1000 is accepted.
        assert!(full_sync_refusal(FullSyncGuard::Shrink, 50, 1_000, 499).is_some());
        assert!(full_sync_refusal(FullSyncGuard::Shrink, 50, 1_000, 500).is_none());
        // A master that is larger is never a problem.
        assert!(full_sync_refusal(FullSyncGuard::Shrink, 50, 1_000, 5_000).is_none());
        // Ratio 0 degenerates to `empty`.
        assert!(full_sync_refusal(FullSyncGuard::Shrink, 0, 1_000, 1).is_none());
        assert!(full_sync_refusal(FullSyncGuard::Shrink, 0, 1_000, 0).is_some());
    }

    /// A payload that does not parse must be an error. It used to be logged
    /// and then treated as an empty dataset — which was swapped in over the
    /// live one.
    #[test]
    fn a_corrupt_payload_is_an_error_not_an_empty_dataset() {
        // Valid magic, then garbage.
        let mut payload = crate::snapshot::KDB_MAGIC.to_vec();
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&3u32.to_le_bytes());
        payload.extend_from_slice(b"key");
        payload.push(250); // no such type tag
        assert!(load_full_sync_payload(&payload, 16).is_err());

        // Not a KDB image and not an RDB either.
        assert!(load_full_sync_payload(b"definitely not a dataset", 16).is_err());
    }

    /// A Redis payload refused for what it holds is unfollowable: tried
    /// again later and later, its reason shown, as KeyDB's and Dragonfly's
    /// are, not retried every second, each a full sync on the master
    /// (#483): module values and data, opcodes 0xF3/0xF6, a type no Redis
    /// writes, Redis 8.12's types and opcodes in data of an RDB version
    /// before them, and a dataset whose 8.12 bitmaps and template hashes
    /// take more room here than the load is allowed. A wrong checksum says
    /// the payload was damaged on the way: a link error, whatever the
    /// reading made of it.
    #[test]
    fn a_redis_payload_refused_for_what_it_holds_is_unfollowable() {
        let with_checksum = |body: &[u8], sum: Option<u64>| {
            let mut payload = body.to_vec();
            let sum = sum.unwrap_or_else(|| crate::snapshot::redis_crc64(body));
            payload.extend_from_slice(&sum.to_le_bytes());
            payload
        };
        let unfollowable = |payload: &[u8]| {
            matches!(
                load_full_sync_payload(payload, 16),
                Err(super::SessionError::Unfollowable(_))
            )
        };
        let link = |payload: &[u8]| {
            matches!(
                load_full_sync_payload(payload, 16),
                Err(super::SessionError::Link(_))
            )
        };
        // A key of RDB type 37, which no Redis writes.
        let mut unknown_type = b"REDIS0017\xfe\x00".to_vec();
        unknown_type.extend_from_slice(&[37, 1, b'k', 0, 0xff]);
        // Redis 8.12's types and opcodes in data of RDB 12, before them: a
        // bitmap (type 33) and a hash template (opcode 0xF2).
        let mut old_bitmap = b"REDIS0012\xfe\x00".to_vec();
        old_bitmap.extend_from_slice(&[33, 1, b'k', 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff]);
        let old_template = b"REDIS0012\xfe\x00\xf2\x00\xff".to_vec();
        // Redis 8.12: a template with a 100-byte name, named by three
        // hashes, under a bound of 250 bytes.
        let mut expands = b"REDIS0017\xfe\x00\xf2\x01\x01\x40\x64".to_vec();
        expands.extend_from_slice(&[b'n'; 100]);
        for key in *b"abc" {
            expands.extend_from_slice(&[32, 1, key, 1, 1, b'v']);
        }
        expands.push(0xff);
        let bodies = [&unknown_type, &old_bitmap, &old_template, &expands];
        crate::snapshot::with_expansion_limit(250, || {
            for body in bodies {
                assert!(unfollowable(&with_checksum(body, None)), "{body:?}");
                // No checksum (`rdbchecksum no`): refused by what it is.
                assert!(unfollowable(&with_checksum(body, Some(0))), "{body:?}");
                // A wrong one: damaged on the way.
                assert!(link(&with_checksum(body, Some(12345))), "{body:?}");
            }
        });
        // The same three hashes with room for them load.
        crate::snapshot::with_expansion_limit(300, || {
            assert!(load_full_sync_payload(&with_checksum(&expands, None), 16).is_ok());
        });
        // A payload cut short: no checksum to vouch for it, and nothing
        // refused for what it is.
        assert!(link(b"REDIS0012\xfe\x00\x00\x01k"));
    }

    /// A 1.2.0 master's payload that reads more than one way (#441) is an
    /// error, with no staged dataset, and says what to do about the master.
    #[test]
    fn a_payload_that_reads_more_than_one_way_is_an_error() {
        let payload = crate::snapshot::readings_tests::two_ways();
        match load_full_sync_payload(&payload, 16) {
            Err(super::SessionError::Link(why)) => {
                assert!(why.contains("can be read more than one way"), "{why}");
                assert!(why.contains("upgrade the master"), "{why}");
            }
            Err(_) => panic!("refused for something else"),
            Ok(_) => panic!("a dataset was staged"),
        }
    }

    /// Values, expiries and the key count all survive the payload round trip.
    #[test]
    fn payload_round_trip_keeps_keys_and_ttls() {
        let store = crate::store::new_store(2);
        for (db, key) in [(0usize, "a"), (0, "b"), (1, "c")] {
            crate::store::get_shard(&store[db], key)
                .write()
                .insert_str(key, &b"v"[..]);
        }
        let in_an_hour = crate::commands::helpers::now_ms() + 3_600_000;
        crate::store::get_shard(&store[0], "a")
            .write()
            .set_expires("a", in_an_hour);
        // A time to live for a key that does not exist is none.
        assert!(
            !crate::store::get_shard(&store[0], "ghost")
                .write()
                .set_expires("ghost", in_an_hour)
        );

        let payload = crate::snapshot::full_sync_payload(&store, None).unwrap();
        let staged = load_full_sync_payload(&payload, 2).expect("payload loads");
        assert_eq!(staged.keys, 3);
        assert_eq!(staged.keys_with_ttl, 1);
        assert_eq!(
            crate::store::get_shard(&staged.store[0], "a")
                .read()
                .expires("a"),
            Some(in_an_hour)
        );
        assert_eq!(
            crate::store::get_shard(&staged.store[0], "b")
                .read()
                .expires("b"),
            None
        );
        assert!(
            crate::store::get_shard(&staged.store[1], "c")
                .read()
                .contains_key("c")
        );
    }

    /// A key whose TTL ran out while the payload was in transit is loaded
    /// with its time, past as it is: not resurrected without a TTL, and not
    /// deleted by the replica either. Its clients do not see it, and the
    /// master's `DEL` of it is on its way (see `expiry`).
    #[test]
    fn keys_already_expired_are_kept_for_the_masters_del() {
        let store = crate::store::new_store(1);
        for key in ["live", "dead"] {
            crate::store::get_shard(&store[0], key)
                .write()
                .insert_str(key, &b"v"[..]);
        }
        let past = crate::commands::helpers::now_ms() - 5_000;
        crate::store::get_shard(&store[0], "dead")
            .write()
            .set_expires("dead", past);

        let payload = crate::snapshot::full_sync_payload(&store, None).unwrap();
        let staged = load_full_sync_payload(&payload, 1).expect("payload loads");
        assert_eq!(staged.keys, 2);
        let shard = crate::store::get_shard(&staged.store[0], "dead").read();
        assert_eq!(shard.expires("dead"), Some(past));
        assert!(!shard.contains_key("dead"), "past its time to a reader");
    }
}

#[cfg(test)]
mod stream_transaction_tests {
    use super::*;

    fn enc(parts: &[&str]) -> Vec<u8> {
        let parts: Vec<Vec<u8>> = parts.iter().map(|p| p.as_bytes().to_vec()).collect();
        crate::resp::write::encode_resp_command(&parts)
    }

    fn whole(t: StreamTransaction) -> WholeTransaction {
        match t {
            StreamTransaction::Whole(whole) => whole,
            StreamTransaction::Partial => panic!("partial"),
            StreamTransaction::None => panic!("none"),
        }
    }

    #[test]
    fn a_command_that_is_not_multi_is_not_a_transaction() {
        let mut scanned = 0;
        let buf = enc(&["SET", "a", "1"]);
        assert!(matches!(
            transaction_at(&buf, &mut scanned),
            StreamTransaction::None
        ));
        assert!(matches!(
            transaction_at(b"", &mut scanned),
            StreamTransaction::None
        ));
    }

    #[test]
    fn a_transaction_is_whole_only_once_its_exec_is_there() {
        let mut stream = enc(&["MULTI"]);
        stream.extend_from_slice(&enc(&["SET", "a", "1"]));
        stream.extend_from_slice(&enc(&["PING"]));
        stream.extend_from_slice(&enc(&["SET", "b", "2"]));
        let exec_at = stream.len();
        stream.extend_from_slice(&enc(&["EXEC"]));
        let len = stream.len();
        stream.extend_from_slice(&enc(&["SET", "after", "3"]));

        // Arriving a few bytes at a time: partial until the `EXEC` is
        // whole, and what was looked through is not looked through again.
        let mut scanned = 0;
        for cut in 1..len {
            assert!(
                matches!(
                    transaction_at(&stream[..cut], &mut scanned),
                    StreamTransaction::Partial | StreamTransaction::None
                ),
                "at {cut}"
            );
            assert!(scanned <= exec_at);
        }
        assert_eq!(scanned, exec_at);
        let t = whole(transaction_at(&stream, &mut scanned));
        assert_eq!(t.len, len, "MULTI to EXEC, and nothing after");
        assert!(t.heartbeat);
        assert_eq!(
            t.commands,
            vec![
                vec![b"SET".to_vec(), b"a".to_vec(), b"1".to_vec()],
                vec![b"SET".to_vec(), b"b".to_vec(), b"2".to_vec()],
            ]
        );
    }

    #[test]
    fn an_empty_transaction_is_whole_and_applies_nothing() {
        let mut stream = enc(&["multi"]);
        stream.extend_from_slice(&enc(&["exec"]));
        let t = whole(transaction_at(&stream, &mut 0));
        assert_eq!(t.len, stream.len());
        assert!(t.commands.is_empty());
    }
}

#[cfg(test)]
mod announced_length_tests {
    use super::{READY_AT_ONCE, more_room};

    #[test]
    fn a_reply_is_asked_for_once_and_readied_a_part_at_a_time() {
        let len = 5 * READY_AT_ONCE / 2;
        let mut buf = Vec::new();
        let mut steps = Vec::new();
        let mut at = None;
        while buf.len() < len {
            more_room(&mut buf, len).unwrap();
            assert_eq!(*at.get_or_insert(buf.as_ptr()), buf.as_ptr(), "moved");
            assert_eq!(buf.capacity(), len);
            steps.push(buf.len());
        }
        assert_eq!(
            steps,
            [READY_AT_ONCE, 2 * READY_AT_ONCE, len],
            "it stops at the length"
        );
        // A short one is ready at once.
        let mut buf = Vec::new();
        more_room(&mut buf, 3000).unwrap();
        assert_eq!((buf.len(), buf.capacity()), (3000, 3000));
    }

    #[test]
    fn a_length_there_is_no_memory_for_is_an_error() {
        // More than an address space holds.
        for len in [1 << 60, usize::MAX] {
            let mut buf = Vec::new();
            assert!(more_room(&mut buf, len).is_err());
            assert!(buf.is_empty());
        }
    }
}
