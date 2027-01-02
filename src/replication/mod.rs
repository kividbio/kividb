// src/replication/mod.rs
//
// Replication subsystem.
//
// The ReplicationHub receives each propagated command on an **unbounded** inbox
// (propagate is sync from execute_command — must not drop commits). Each channel-backed
// replica uses an **unbounded** hub→replica queue so backlog can accumulate while FULLRESYNC
// runs (bounded queues filled before the forwarding task drained them, falsely showing
// connected_slaves:0 via eviction). Disconnect only when `send` fails (receiver gone).

use parking_lot::RwLock;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::mpsc;

pub mod digest;
pub(crate) mod keydb;
pub(crate) mod redis_internal;
pub mod replica_client; // Step 4 lives here
pub mod script_feed;
pub mod stale;

// ── Types ──────────────────────────────────────────────────────────────────

/// One command propagated to replicas: raw RESP wire bytes.
pub type ReplPayload = Arc<[u8]>;

/// The sender half — cloned once into the command context.
pub type ReplTx = mpsc::UnboundedSender<ReplPayload>;

/// Replication metadata shared between the hub and the INFO command.
#[derive(Debug)]
pub struct ReplState {
    /// "master" or "slave"
    pub role: RwLock<String>,
    /// Lock-free mirror of whether [`Self::role`] is `"slave"` — updated only via
    /// [`Self::become_master`] / [`Self::become_slave`] alongside the string.
    slave_mode: AtomicBool,
    /// Monotonically increasing byte offset of the replication stream.
    pub repl_offset: AtomicU64,
    /// Number of currently connected replicas.
    pub connected_replicas: AtomicI64,
    /// How many times this node has become a replica: see
    /// `commands::blocking::role_changes`.
    pub role_changes: AtomicU64,
    /// Woken when a replica acknowledges, connects or goes: what a `WAIT`
    /// sleeps on between looks at its replicas.
    pub replicas_changed: tokio::sync::Notify,
    /// The dataset's fingerprint when this node started as a master, at
    /// offset 0 of its stream: see [`Self::fingerprint_at_start`].
    pub startup_digest: parking_lot::Mutex<Option<u64>>,
    /// Master replication ID (40 hex chars). Generated at startup (a
    /// master resuming the stream a clean restart left keeps the old id as
    /// its second: see [`Self::resume_saved_stream`]); a new one whenever
    /// this node becomes a replica. Read with [`Self::repl_id`].
    repl_id: RwLock<String>,
    pub replica_acks: parking_lot::Mutex<std::collections::HashMap<u64, u64>>, // NEW
    /// `(replica_id, ip, port)` in registration order — for INFO `slaveN:` lines.
    pub replica_peers: parking_lot::Mutex<Vec<(u64, String, u16)>>,
    /// True while this replica has an active TCP replication session to its master (PSYNC/stream).
    /// Used only when `role` is `"slave"`; INFO reports `master_link_status` from this.
    pub slave_link_up: AtomicBool,
    /// Replica-only: KV / aux structures are swapped in from staging during bulk full-sync (RDB).
    /// Mirrors Redis-style `LOADING`; INFO sets `master_sync_in_progress`.
    pub slave_sync_in_progress: AtomicBool,
    /// The database the emitted write stream is in (`u64::MAX` before the
    /// first). Whether the next write needs a `SELECT` in front of it is
    /// read from here (`encode_for_stream`), and it moves only with a write
    /// (`advance_stream_db`): a client's own `SELECT` no longer enters the
    /// stream.
    pub repl_stream_last_db: AtomicU64,
    /// Set, and never cleared, once a client has selected a database other
    /// than 0. From then on every write travels with its own `SELECT`; see
    /// [`ReplState::note_database_selected`].
    pub several_databases: AtomicBool,
    /// Whether a `FT.DROPINDEX … DD` this replica's master sends deleted the
    /// documents on the master. Set at each connection to a master, from the
    /// release it says it is (`INFO server`); see [`dd_deleted_by`].
    pub master_dd_deletes: AtomicBool,
    /// Whether the current master stores `VADD` quantization; false until its `PSYNC` reply.
    pub master_keeps_vset_quant: AtomicBool,
    /// Whether this node, as a master, tells the replicas that ask for it
    /// (`REPLCONF capa slot-imports`) which atomic slot imports it has
    /// under way (#741). Set by the cluster layer at startup, in cluster
    /// mode only. See [`SLOT_IMPORTS_MARKER`].
    pub sends_slot_imports: AtomicBool,
    /// Master offset after the last stripped `VADD`; earlier continuations
    /// would re-apply its options. Also set to [`Self::full_sync_base`] at
    /// each full sync: nothing before it is in this node's numbering.
    pub vset_quant_dropped_until: AtomicU64,
    /// The master offset this node's last full sync loaded the dataset at:
    /// its backlog holds nothing of the stream before it. Only says which
    /// reason a refused continuation is logged with.
    pub full_sync_base: AtomicU64,
    /// Whether this replica's master sends a `DEL` (or `UNLINK`) for every
    /// key it expires, as KiviDB does since 1.1.3 and Redis always has. Then
    /// the replica deletes no expired key itself and waits for that `DEL`
    /// (see `expiry`). A master that does not (KiviDB 1.1.2 and before, and
    /// 1.2.0-rc1 and -rc2) leaves its replica to expire keys by its own clock,
    /// as replicas did before 1.1.3. Set at each connection to a master, from
    /// its `INFO server` ([`expiry_propagated_by`]).
    pub master_propagates_expiry: AtomicBool,
    /// Whether this node's dataset may hold keys past their time that no
    /// master will send a `DEL` of: it was loaded at startup (it may have
    /// been written while following a master that sent none), or it has
    /// followed such a master since. Cleared once a master that sends them
    /// has either replaced the dataset (a full sync) or swept it
    /// (`commands::helpers::expire_keys_due_before`, at a partial resync).
    pub expiry_sweep_owed: AtomicBool,
    /// [`master_propagates_expiry`](Self::master_propagates_expiry) for hash
    /// fields: whether the master sends an `HDEL` (or a `DEL` for a hash it
    /// emptied) for every field it expires. Then the replica removes no
    /// expired field itself and hides one from reads until that arrives.
    /// Set at each connection to a master ([`field_expiry_propagated_by`]).
    pub master_propagates_field_expiry: AtomicBool,
    /// [`expiry_sweep_owed`](Self::expiry_sweep_owed) for hash fields:
    /// fields past their deadline that no master will send an `HDEL` of may
    /// be here (`field_expiry::expire_fields_due_before`).
    pub field_expiry_sweep_owed: AtomicBool,
    /// How many taps are attached (see `taps`). Read on every write, so that
    /// the common case — none — costs one relaxed load.
    pub stream_taps: std::sync::atomic::AtomicUsize,
    /// Consumers of the write stream that are not replicas — a backup
    /// collecting its incremental file. Each receives every propagated write
    /// from the moment it is attached, in order. They are fed directly by the
    /// writer, not through the hub: a tap has to be attachable and detachable
    /// at an exact point in the stream by a thread that cannot wait for the
    /// hub task to be scheduled.
    pub taps: RwLock<Vec<(u64, std::sync::mpsc::Sender<ReplPayload>)>>,
    /// What this node's hub last reported as held for its replicas and not
    /// counted against `maxmemory` (`memory_use::set_replica_queued`).
    pub replica_queued_memory: AtomicU64,
    /// The queues of the replicas the hub has, and of those it has let go
    /// of while they still hold anything: what
    /// [`ReplState::publish_replica_queued`] reads. Kept by the hub.
    replica_queues: parking_lot::Mutex<Vec<Arc<ReplicaQueue>>>,
    /// Monotonic replication epoch. Bumped every time this node's replication
    /// *intent* changes — a new `REPLICAOF <host> <port>` (via
    /// [`Self::begin_replication_epoch`], called by `start_replica` itself) or a
    /// promotion to master (via [`Self::become_master`]).
    ///
    /// Each spawned `start_replica` task remembers the epoch it claimed and exits
    /// as soon as it observes a different one. Without this, re-pointing a replica
    /// at a *different* master while it stays `"slave"` throughout — the common
    /// case during failover — left the previous task running forever: its only exit
    /// condition was the role changing *away from* `"slave"`, which never happens.
    /// The stale task kept applying its old master's writes and the new one never
    /// took effect, so a replica whose master died could never be re-pointed.
    repl_generation: AtomicU64,
    /// Held by a replication session from its last look at the epoch until
    /// the master's dataset is in place, and by every epoch change. A
    /// promotion that arrives while a full sync is replacing the dataset
    /// waits for it to finish, rather than racing it; and a session that was
    /// superseded before it got here leaves the dataset alone. Without it a
    /// node promoted while a payload was still arriving threw its own data
    /// away and loaded the old master's. One epoch change is made without
    /// it: a promotion inside a write that finds it held
    /// (`ReplState::defer_promotion`) stops the session at its next look,
    /// and its thread changes the epoch again with it held.
    pub dataset_commit: parking_lot::Mutex<()>,
    /// Live replication target — `Some((host, port))` while this node is following
    /// a master, `None` once promoted. Authoritative for `INFO replication`'s
    /// `master_host`/`master_port` and `ROLE`.
    ///
    /// Before this existed both read `config.replicaof_addr()`, i.e. the
    /// *startup* `--replicaof` value, which `REPLICAOF` never updates. A replica
    /// re-pointed at a new master therefore kept reporting the old host forever,
    /// independently of whether the re-point itself worked — the control plane
    /// read that as "still attached to the dead master" and re-issued REPLICAOF
    /// on a loop.
    master_addr: RwLock<Option<(String, u16)>>,
    /// Master side: exact per-replica stream accounting, keyed by replica id.
    /// See [`ReplicaProgress`] for why the global `repl_offset` is not enough.
    pub replica_progress: parking_lot::Mutex<std::collections::HashMap<u64, Arc<ReplicaProgress>>>,
    /// Replica side: where the link to the master is in its lifecycle
    /// ([`LinkState`] as a `u8`). `ROLE` reports this; `slave_link_up` is the
    /// "is it `Connected`" projection the hot paths read.
    slave_link_state: AtomicU8,
    /// Replica side: Unix ms of the last byte received from the master, 0 if
    /// none yet in this process. `INFO`'s `master_last_io_seconds_ago` derives
    /// from this, so it measures real I/O instead of always reading 0.
    pub master_last_io_ms: AtomicU64,
    /// Replica side: Unix ms at which the link last went down, 0 while it is up.
    pub master_link_down_since_ms: AtomicU64,
    /// Replica side: Unix ms of the last moment this replica was streaming
    /// from its master with everything it had been sent applied; 0 if it has
    /// not been since it started or since its last full sync began. Its
    /// data's age, for the cluster's election, counts from here, not from
    /// the last time the link came up: a replica whose full sync starts over
    /// and over has its link come up after every load, and was never caught
    /// up (see `cluster::bus::heartbeat::stand_refusal`).
    pub in_step_ms: AtomicU64,
    /// Replica side: a full sync has begun to replace this node's dataset,
    /// and the replica has not streamed since it loaded it. Until then it
    /// may hold part of the master's dataset, or none of it.
    pub full_sync_unfinished: AtomicBool,
    /// Replica side: full syncs loaded and streamed from since this process
    /// started (`note_in_step` after `note_full_sync_started`): its
    /// dataset is then a master's copy, not what it loaded at startup.
    pub full_syncs_completed: AtomicU64,
    /// Replica side: how many rebuilds of the search indexes of a full sync
    /// just loaded are running (the indexes answer `LOADING` meanwhile). No
    /// promotion while any is.
    pub rebuilding_indexes: AtomicU32,
    /// Replica side: full resyncs refused by the dataset guard, and why the
    /// most recent one was refused. See `replica_client::guard_full_sync`.
    pub full_syncs_refused: AtomicU64,
    pub last_sync_refusal: RwLock<Option<String>>,
    /// Runtime-settable replication knobs (`CONFIG SET`), seeded from `Config`.
    /// Kept here rather than in process-wide statics because the test harness
    /// runs several servers in one process and they need independent values.
    pub repl_timeout_secs: AtomicU64,
    pub repl_ping_period_secs: AtomicU64,
    /// `shutdown-timeout`: how long a master that is shutting down waits for
    /// its replicas to acknowledge the end of its stream.
    pub shutdown_timeout_secs: AtomicU64,
    /// `replica-priority` and `replica-announced`: what `INFO replication`
    /// tells Sentinel of this replica (`slave_priority`, where 0 is never
    /// promoted, and `replica_announced`).
    pub replica_priority: AtomicU32,
    pub replica_announced: AtomicBool,
    /// `replica-announce-ip`, sent to the master with `REPLCONF ip-address`.
    replica_announce_ip: RwLock<String>,
    /// Set by a shutdown once no command runs: nothing more goes into the
    /// write stream, not even the replica `PING` or a key that expires. See
    /// [`end_stream_for_shutdown`].
    pub stream_closed: AtomicBool,
    /// `hll-write-format` and `hll-sparse-max-bytes`: what new HyperLogLog
    /// values are written as, and the size past which a sparse one turns
    /// dense. Per server rather than process-wide: the test harness runs
    /// several servers in one process, and an AOF-replaying server must have
    /// them before replay starts.
    hll_write_format: AtomicU8,
    hll_sparse_max_bytes: AtomicU64,
    /// Redis `min-replicas-to-write`: a master refuses writes while fewer
    /// replicas than this are good (see `min_replicas_max_lag`). 0 is off.
    pub min_replicas_to_write: AtomicU32,
    /// Redis `min-replicas-max-lag`: a replica is good while it is online
    /// and its last acknowledgement is at most this many seconds old. 0
    /// turns `min_replicas_to_write` off, as in Redis.
    pub min_replicas_max_lag: AtomicU64,
    full_sync_guard: AtomicU8,
    pub full_sync_guard_ratio: AtomicU64,
    /// `(masteruser, masterauth)` — what this node authenticates with when it
    /// connects to a master as a replica.
    master_credentials: RwLock<(String, String)>,
    /// The current `requirepass`: the configuration's, then the last
    /// `CONFIG SET requirepass`. A password is checked against the default
    /// user in the ACL store, which keeps only its hash; this is the text
    /// `CONFIG REWRITE` writes, as Redis writes `requirepass`.
    requirepass: RwLock<String>,
    /// Master side: the hub is keeping a backlog of the write stream, so every
    /// write has to reach it — replicas connected or not. Set at the cut of
    /// the first full sync; cleared by the hub once no replica has been
    /// attached for `repl-backlog-ttl`. See [`Backlog`].
    pub backlog_active: AtomicBool,
    /// How many times the hub has waited to be woken by the next message,
    /// its inbox empty. With no replica attached it sleeps a moment instead
    /// while writes keep coming (#894): each such wait is a wake-up some
    /// write has to pay for. Tests only: the release layout of this struct,
    /// which every write reads, stays as it was.
    #[cfg(test)]
    pub hub_parks: AtomicU64,
    /// How many times the hub has slept `BACKLOG_PACE` instead of waiting to
    /// be woken: only ever with no replica attached (#894). Tests only.
    #[cfg(test)]
    pub hub_sleeps: AtomicU64,
    /// `repl-backlog-size`, in bytes; and `repl-backlog-ttl`, in seconds
    /// (0 = keep the backlog for ever).
    pub backlog_size: AtomicU64,
    pub backlog_ttl_secs: AtomicU64,
    /// `repl-replica-max-backlog-bytes`: the most the master queues for a
    /// replica that is streaming before it drops it; and
    /// `repl-replica-sync-max-backlog-bytes`, the most it queues for one
    /// during its full sync (#305). See [`start_hub`].
    pub replica_max_backlog_bytes: AtomicU64,
    pub replica_sync_max_backlog_bytes: AtomicU64,
    /// `client-output-buffer-limit replica`'s soft limit and its seconds: a
    /// streaming replica with this much queued for longer than that is
    /// dropped, as in Redis (#774), once its queue has been under it since
    /// its full sync or partial resync. 0, the default, for none. Its hard
    /// limit is `replica_max_backlog_bytes`, 0 for none.
    pub replica_soft_limit_bytes: AtomicU64,
    pub replica_soft_limit_secs: AtomicU64,
    /// Master side: what `INFO` reports about the backlog. Written by the hub.
    pub backlog_first_offset: AtomicU64,
    pub backlog_histlen: AtomicU64,
    /// Master side: `sync_full`, `sync_partial_ok`, `sync_partial_err`.
    pub sync_full: AtomicU64,
    pub sync_partial_ok: AtomicU64,
    pub sync_partial_err: AtomicU64,
    /// Replica side: where in whose stream this node's dataset stands — what
    /// it asks its master to continue from. See [`ResyncPoint`].
    pub resync_point: parking_lot::Mutex<Option<ResyncPoint>>,
    /// Mirror of `resync_point.is_some()`, for the write path: a write made
    /// here by a client takes the dataset off the stream it was following.
    pub has_resync_point: AtomicBool,
    /// Replica side: how far this node's AOF is known to hold the stream it
    /// follows, while its acknowledgements wait for the AOF; `None` when not
    /// known. Kept by a session for the next, which carries it over if it
    /// continues this one on the same stream (a partial resync), and taken
    /// away by any session. In memory only: a process starts without it.
    pub aof_holds: parking_lot::Mutex<Option<AofHolds>>,
    /// Replica side: held while a batch of the master's commands is applied
    /// and the resync point moved past them, and by a save that records the
    /// point beside the dataset, while it captures both and not while it
    /// writes them. Holding it means: the dataset is exactly the
    /// stream up to `resync_point`, no more and no less.
    pub apply_lock: parking_lot::Mutex<()>,
    /// Replica side: drop the local dataset before loading a full sync,
    /// instead of holding both until the new one is in (`repl-diskless-load`).
    pub flush_before_load: AtomicBool,
    /// Master side: the stream this node followed as a replica until it was
    /// promoted, and the first offset past what it had read of it (Redis's
    /// `master_replid2` and `second_repl_offset`). The new master's stream
    /// carries on from there, so a replica that followed the old one is
    /// continued instead of resynced in full (#109).
    pub repl_id2: RwLock<Option<(String, u64)>>,
    /// The hub, for what is not a client's write: a replica's record of the
    /// stream it reads, and a promotion's restart of the backlog. Weak, so
    /// that the hub still ends when every real sender is gone.
    hub: std::sync::OnceLock<WeakHubTx>,
    /// Replica side, in a cluster: the node whose stream `resync_point` is
    /// a position in — the master this node followed when its dataset last
    /// became a copy of a master's. `None` when not known.
    stream_origin: RwLock<Option<String>>,
    /// Replica side, in cluster mode: this node's id, given to its master
    /// with `REPLCONF node-id`.
    my_node_id: RwLock<Option<String>>,
    /// Master side: by replica link, the node id it gave with
    /// `REPLCONF node-id` (cluster replicas of this release and later).
    replica_node_ids: parking_lot::Mutex<std::collections::HashMap<u64, String>>,
    /// Master side: by replica link, the run id of the replica it came from
    /// (`REPLCONF run-id`, replicas of this release and later) and the port
    /// it announced. Two links with the same are the same replica: the one
    /// that started later takes the other's place (`supersede_links`).
    replica_run_ids: parking_lot::Mutex<std::collections::HashMap<u64, String>>,
    /// What the replication client needs to ask of the cluster layer; see
    /// [`ClusterLink`]. Not set outside cluster mode.
    cluster_link: std::sync::OnceLock<ClusterLink>,
    /// Links the compactions the dataset holds as 1.1 kept them, if it holds
    /// any, as the node becomes a master; see [`CompactionLinker`].
    compaction_linker: std::sync::OnceLock<CompactionLinker>,
    /// A promotion made inside a write of the promoting thread (a `MULTI`
    /// with `REPLICAOF NO ONE` in it) whose compaction links are still to
    /// be made: until they are, the node keeps refusing writes as a replica,
    /// and a thread of its own makes them with writes held
    /// ([`ReplState::link_on_own_thread`]). Changed under `promotion`.
    promotion_pending: AtomicBool,
    /// Counts the promotions: which one `promotion_pending` is for, so that
    /// the thread of one ends that promotion and no later one. Changed under
    /// `promotion`.
    promotion_seq: AtomicU64,
    /// While a promotion waits for its thread (`promotion_deferred`): the
    /// master this node followed and the role it had before it. `CONFIG
    /// REWRITE` names that master in `replicaof` meanwhile, and a promotion
    /// that is not completed puts them back. Changed under `promotion`.
    deferred_from: parking_lot::Mutex<(Option<(String, u16)>, String)>,
    /// A `CONFIG REWRITE` made while a promotion waits for its thread, as it
    /// is to be made once the promotion completes: without `replicaof`
    /// ([`ReplState::rewrite_once_promoted`]).
    rewrite_once_promoted: parking_lot::Mutex<Option<RewriteOnce>>,
    /// The live dataset was dropped for a full sync and the master's is not
    /// in its place yet (`repl-diskless-load` dropping first): set as it is
    /// dropped, cleared once the master's is loaded. A promotion left to its
    /// thread is not completed on such a dataset.
    pub dataset_replacing: AtomicBool,
    /// Linking threads ([`ReplState::link_on_own_thread`]) that stopped
    /// before they were done, in a row: while not 0, the hub's clock starts
    /// another now and then ([`ReplState::retry_compaction_links`]). Back to
    /// 0 there once the links are made.
    links_stops: AtomicU32,
    /// Linking threads ([`ReplState::link_on_own_thread`]) started and not
    /// ended: the hub's clock starts none while one runs. A count, as a
    /// promotion's thread and a first write's can run at once.
    linkers_running: AtomicU32,
    /// Taken to change `promotion_pending`, and by that thread while it
    /// looks at it and ends the promotion. After the write gate, if both.
    promotion: parking_lot::Mutex<()>,
    /// The number (`promotion_seq`) of a promotion asked for inside a write
    /// of the promoting thread while `dataset_commit` or the applier's lock
    /// was held, which a thread of its own completes once they are let go
    /// of ([`ReplState::defer_promotion`]); 0 for none. Changed under
    /// `promotion`.
    promotion_deferred: AtomicU64,
    /// This state, for the thread that completes a deferred promotion. Set
    /// by the hub as it starts ([`start_hub`]).
    this: std::sync::OnceLock<std::sync::Weak<ReplState>>,
}

/// How long a role change made inside a write of its own thread (`EXEC`)
/// waits for `dataset_commit` or the applier's lock. Their holders may be
/// waiting for that write to end: a full sync putting a dataset in place,
/// and a save, cut through the write gate with them held.
const LOCK_WAIT_IN_WRITE: std::time::Duration = std::time::Duration::from_millis(20);

/// The locks a promotion takes, held: `dataset_commit`, and on a replica
/// the applier's lock (see [`ReplState::promotion_locks_in_write`]).
pub struct PromotionLocks<'a> {
    commit: parking_lot::MutexGuard<'a, ()>,
    applying: Option<parking_lot::MutexGuard<'a, ()>>,
}

impl<'a> PromotionLocks<'a> {
    /// `dataset_commit`, held.
    pub fn commit(&self) -> &parking_lot::MutexGuard<'a, ()> {
        &self.commit
    }
}

/// The refusal of `CLUSTER FAILOVER TAKEOVER` inside a write while a full
/// sync or a save holds the locks a promotion takes.
pub const SYNC_OR_SAVE_IN_PROGRESS: &str =
    "a full sync or a save is in progress; send the command again outside MULTI or later";

/// The refusal of a role change inside a write while a full sync is putting
/// a dataset in place (see [`ReplState::dataset_commit_for_command`]).
pub const FULL_SYNC_IN_PLACE: &str =
    "a full sync is putting a dataset in place; send the command again outside MULTI or later";

/// What links the time series compactions the node holds as 1.1 kept them
/// (`snapshot::link_compactions`): the store and stream the node writes to,
/// and the node's own state, for a thread that links. Installed at startup.
pub struct CompactionLinker {
    store: crate::store::Store,
    hub_tx: HubTx,
    state: std::sync::Weak<ReplState>,
}

impl CompactionLinker {
    pub fn new(store: crate::store::Store, hub_tx: HubTx, state: &Arc<ReplState>) -> Self {
        CompactionLinker {
            store,
            hub_tx,
            state: Arc::downgrade(state),
        }
    }

    /// Link, with writes held by the caller, `candidates` read before
    /// (`snapshot::compaction_candidates`).
    fn link(&self, state: &ReplState, candidates: Vec<(usize, String, String)>) -> usize {
        crate::snapshot::link_compactions(&self.store, state, &self.hub_tx, candidates)
    }

    /// The compaction rules to link, read without holding writes.
    fn candidates(&self) -> Vec<(usize, String, String)> {
        crate::snapshot::compaction_candidates(&self.store)
    }
}

impl std::fmt::Debug for CompactionLinker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CompactionLinker")
    }
}

/// The replication client's view of the cluster, installed by
/// `ClusterState::start`. The client runs on a thread of its own and knows
/// its master only by address; these answer by node id.
pub struct ClusterLink {
    /// The node id of the master this node follows, in the cluster's view.
    pub master_node: MasterNodeFn,
    /// Have this replica take over from master `node` (a node id), because
    /// `why`: an election that does not wait for the master to be failed.
    /// False when it cannot (it is not that master's replica).
    pub take_over: TakeOverFn,
    /// Whether this node stands in an election to replace its master.
    pub standing: StandingFn,
    /// What the replication client learns of its master's atomic slot
    /// imports, and a promotion: see [`SlotImportsEvent`] (#741).
    pub slot_imports: SlotImportsFn,
}

/// See [`ClusterLink::master_node`].
pub type MasterNodeFn = Box<dyn Fn() -> Option<String> + Send + Sync>;
/// See [`ClusterLink::take_over`].
pub type TakeOverFn = Box<dyn Fn(&str, &str) -> bool + Send + Sync>;
/// See [`ClusterLink::standing`].
pub type StandingFn = Box<dyn Fn() -> bool + Send + Sync>;
/// See [`ClusterLink::slot_imports`].
pub type SlotImportsFn = Box<dyn Fn(SlotImportsEvent<'_>) + Send + Sync>;

/// What the cluster layer is told of the imports of the master this node
/// follows (#741).
pub enum SlotImportsEvent<'a> {
    /// A session with a master has begun: whether the master said it sends
    /// [`SLOT_IMPORTS_MARKER`]s (the `slot-imports` word of its `PSYNC`
    /// reply), and whether it sends the dataset in full (what this node
    /// knew of the imports was of the dataset it replaces).
    Session { marked: bool, full: bool },
    /// A marker, as read from the stream, in its place there: every command
    /// before it has been applied, none after it.
    Marker(&'a [&'a [u8]]),
    /// This node has become a master, and applies nothing more of the old
    /// master's stream.
    Promoted,
}

impl std::fmt::Debug for ClusterLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClusterLink")
    }
}

/// A position in a master's write stream, and the dataset that corresponds to
/// it: "this node holds exactly what `repl_id`'s stream produced up to byte
/// `offset`, and the stream's next command is for database `db`".
///
/// It is what makes a partial resync possible. A replica that loses its
/// connection — or is restarted cleanly — asks the master for the stream
/// from `offset` on, and if the master still has that in its backlog, only
/// the missing part is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResyncPoint {
    pub repl_id: String,
    pub offset: u64,
    pub db: usize,
}

/// `PSYNC <replid> <offset>` as a replica sent it. `offset` is the first byte
/// it wants, one past the last it has.
#[derive(Debug, Clone)]
pub struct PsyncRequest {
    pub repl_id: String,
    pub offset: u64,
}

impl PsyncRequest {
    /// From the arguments of a `PSYNC` command. `None` for `PSYNC ? -1`, or
    /// anything else that cannot be continued from.
    pub fn parse(cmd: &[&[u8]]) -> Option<Self> {
        let repl_id = std::str::from_utf8(cmd.get(1)?).ok()?;
        let offset: u64 = std::str::from_utf8(cmd.get(2)?).ok()?.parse().ok()?;
        (repl_id.len() == 40 && offset > 0).then(|| Self {
            repl_id: repl_id.to_string(),
            offset,
        })
    }
}

/// The state of a replica as its master sees it — `state=` in the master's
/// `INFO replication`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ReplicaState {
    /// Registered; the master is preparing the dataset for it.
    WaitBgsave = 0,
    /// The dataset is being sent.
    SendBulk = 1,
    /// It has the dataset loaded and is following the stream. Reached when it
    /// first acknowledges — which a replica does only once it has loaded.
    Online = 2,
}

impl ReplicaState {
    pub fn as_str(self) -> &'static str {
        match self {
            ReplicaState::WaitBgsave => "wait_bgsave",
            ReplicaState::SendBulk => "send_bulk",
            ReplicaState::Online => "online",
        }
    }
}

/// Where a replica's link to its master stands. The names are the ones Redis
/// uses for the fourth element of the replica's `ROLE` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LinkState {
    /// Not connected; a connection attempt is due.
    Connect = 0,
    /// TCP connect or handshake in progress.
    Connecting = 1,
    /// Receiving / loading the full-sync payload.
    Sync = 2,
    /// Synced and streaming.
    Connected = 3,
}

impl LinkState {
    pub fn as_str(self) -> &'static str {
        match self {
            LinkState::Connect => "connect",
            LinkState::Connecting => "connecting",
            LinkState::Sync => "sync",
            LinkState::Connected => "connected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum HllWriteFormat {
    Legacy = 0,
    Redis = 1,
    RedisSparse = 2,
}

impl HllWriteFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "legacy" => Some(Self::Legacy),
            "redis" => Some(Self::Redis),
            "redis-sparse" => Some(Self::RedisSparse),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::Redis => "redis",
            Self::RedisSparse => "redis-sparse",
        }
    }
}

/// What a replica does when a full resync would shrink its dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FullSyncGuard {
    Off = 0,
    Empty = 1,
    Shrink = 2,
}

impl FullSyncGuard {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "off" | "no" => Some(Self::Off),
            "empty" => Some(Self::Empty),
            "shrink" => Some(Self::Shrink),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Empty => "empty",
            Self::Shrink => "shrink",
        }
    }
}

/// One connected replica's position in the replication stream, as the master
/// sees it.
///
/// The global `repl_offset` cannot answer "has this replica received
/// everything?". A replica's ACKs count from the offset its `+FULLRESYNC`
/// announced, but that offset is read before the replica is registered with
/// the hub, so any write landing in between advances `repl_offset` without
/// ever being sent to that replica. Its ACK then trails the global offset by
/// that amount forever: `WAIT` never counted it and its lag never reached
/// zero, however caught up it actually was.
///
/// The hub is the only place that knows exactly which bytes each replica was
/// handed, so it keeps the count here and every "is it caught up" question is
/// asked per replica: bytes delivered (`acked - base`) against bytes `sent`.
#[derive(Debug)]
pub struct ReplicaProgress {
    /// The offset announced in this replica's `+FULLRESYNC`.
    pub base: u64,
    /// Stream bytes queued for this replica since it registered.
    pub sent: AtomicU64,
    /// Its latest `REPLCONF ACK` value (absolute: `base` + bytes it received);
    /// 0 until the replica's first. Not `base`: a replica whose
    /// acknowledgements wait for its AOF may not hold `base` there yet, and
    /// only its own acknowledgement says so (see [`Self::reached`]).
    pub acked: AtomicU64,
    /// Unix ms of the latest ACK; registration time until the first arrives.
    pub last_ack_ms: AtomicU64,
    /// Where the replica is between asking for a sync and following the
    /// stream ([`ReplicaState`] as a `u8`).
    state: AtomicU8,
    /// What is queued for it and not yet taken by its forwarder, shared
    /// with the hub (`HubMsg::RegisterChannel::pending_bytes`). Set once the
    /// hub feeds it.
    queue: std::sync::OnceLock<Arc<ReplicaQueue>>,
    /// While its full-sync payload is ready and not yet all written: when
    /// the replica last took part of it ([`mono_ms`]); 0 otherwise. See
    /// [`ReplState::replica_timed_out`].
    sync_progress_ms: AtomicU64,
}

impl ReplicaProgress {
    pub fn new(base: u64) -> Self {
        Self {
            base,
            sent: AtomicU64::new(0),
            acked: AtomicU64::new(0),
            last_ack_ms: AtomicU64::new(unix_ms()),
            state: AtomicU8::new(ReplicaState::WaitBgsave as u8),
            queue: std::sync::OnceLock::new(),
            sync_progress_ms: AtomicU64::new(0),
        }
    }

    /// Its full-sync payload is ready to be written, or the replica has
    /// just taken part of it: `repl-timeout` counts from now.
    pub fn note_sync_progress(&self) {
        self.sync_progress_ms.store(mono_ms(), Ordering::Relaxed);
    }

    /// Its full-sync payload is all written (or given up): `repl-timeout`
    /// applies again only once it is online.
    pub fn note_sync_written(&self) {
        self.sync_progress_ms.store(0, Ordering::Relaxed);
    }

    /// Whether its full-sync payload is being written and the replica has
    /// taken none of it for longer than `timeout_ms`.
    fn sync_stalled(&self, timeout_ms: u64) -> bool {
        match self.sync_progress_ms.load(Ordering::Relaxed) {
            0 => false,
            at => mono_ms().saturating_sub(at) > timeout_ms,
        }
    }

    /// Bytes queued for this replica that its connection has not taken yet:
    /// `queued` in `INFO replication`.
    pub fn queued(&self) -> u64 {
        self.queue.get().map_or(0, |queue| queue.bytes())
    }

    pub fn state(&self) -> ReplicaState {
        match self.state.load(Ordering::Relaxed) {
            0 => ReplicaState::WaitBgsave,
            1 => ReplicaState::SendBulk,
            _ => ReplicaState::Online,
        }
    }

    pub fn set_state(&self, state: ReplicaState) {
        self.state.store(state as u8, Ordering::Relaxed);
    }

    /// Stream bytes this replica has acknowledged receiving.
    pub fn delivered(&self) -> u64 {
        self.acked.load(Ordering::Relaxed).saturating_sub(self.base)
    }

    /// Whether the replica has itself acknowledged the stream up to the end
    /// of the first `sent` bytes queued for it: offset `base + sent`, in the
    /// offsets its acknowledgements carry. A partial resync registers it at
    /// the offset it continues from, a full sync at the offset the sync
    /// announced; either way it counts only from an acknowledgement of its
    /// own at or past that offset. A replica that acknowledges what it has
    /// applied does so at once; one whose acknowledgements wait for its AOF
    /// does so once its AOF holds it.
    pub fn reached(&self, sent: u64) -> bool {
        self.acked.load(Ordering::Relaxed) >= self.base.saturating_add(sent)
    }

    /// Bytes sent but not yet acknowledged.
    pub fn behind_bytes(&self) -> u64 {
        self.sent
            .load(Ordering::Relaxed)
            .saturating_sub(self.delivered())
    }

    /// Whole seconds since the last ACK — Redis's `lag` in `INFO replication`.
    pub fn lag_secs(&self) -> u64 {
        unix_ms().saturating_sub(self.last_ack_ms.load(Ordering::Relaxed)) / 1000
    }
}

/// Wall-clock milliseconds since the Unix epoch.
pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The most of a full sync's payload one write offers a replica's socket:
/// the replica is timed out on its taking part of the payload, not all of it
/// (`ReplState::replica_timed_out`).
pub const SYNC_WRITE_MAX: usize = 4 * 1024 * 1024;

/// Milliseconds on a clock that does not go backwards, from 1 at the first
/// call: never 0, which [`ReplicaProgress::sync_progress_ms`] keeps for "no
/// payload being written".
fn mono_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
        + 1
}

/// A config file rewrite left for a promotion's thread
/// (`ReplState::rewrite_once_promoted`).
pub struct RewriteOnce(Box<dyn FnOnce() + Send>);

impl std::fmt::Debug for RewriteOnce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RewriteOnce")
    }
}

impl ReplState {
    /// Say what is queued for the replicas and not yet written to their
    /// sockets, which is not counted against `maxmemory`
    /// (`memory_use::set_replica_queued`): the longest of their queues
    /// ([`ReplicaQueue::memory`]), each replica being queued the same
    /// payloads. Said by whatever changes a queue, as soon as it has: the
    /// hub once it has queued a payload, a forwarder once it has written a
    /// batch ([`QueueRx::written`]).
    pub fn publish_replica_queued(&self) {
        let queues = self.replica_queues.lock();
        self.publish_queued(&queues);
    }

    /// [`Self::publish_replica_queued`], the hub's queues being `queues`:
    /// kept as the list the forwarders read.
    fn publish_hub_queues<'a>(&self, queues: impl Iterator<Item = &'a Arc<ReplicaQueue>> + Clone) {
        let mut listed = self.replica_queues.lock();
        let same = listed.len() == queues.clone().count()
            && listed
                .iter()
                .zip(queues.clone())
                .all(|(listed, queue)| Arc::ptr_eq(listed, queue));
        if !same {
            listed.clear();
            listed.extend(queues.cloned());
        }
        self.publish_queued(&listed);
    }

    /// Under the lock of the list, so that the last figure said is the
    /// last read.
    fn publish_queued(&self, queues: &[Arc<ReplicaQueue>]) {
        let queued = queues.iter().map(|queue| queue.memory()).max().unwrap_or(0);
        crate::memory_use::set_replica_queued(queued as usize);
        if self.replica_queued_memory.load(Ordering::Relaxed) != queued {
            self.replica_queued_memory.store(queued, Ordering::Relaxed);
        }
    }

    pub fn new_master() -> Self {
        Self {
            role: RwLock::new("master".into()),
            slave_mode: AtomicBool::new(false),
            repl_offset: AtomicU64::new(0),
            connected_replicas: AtomicI64::new(0),
            role_changes: AtomicU64::new(0),
            replicas_changed: tokio::sync::Notify::new(),
            repl_id: RwLock::new(generate_repl_id()),
            startup_digest: parking_lot::Mutex::new(None),
            replica_acks: parking_lot::Mutex::new(std::collections::HashMap::new()), // NEW
            replica_peers: parking_lot::Mutex::new(Vec::new()),
            slave_link_up: AtomicBool::new(false),
            slave_sync_in_progress: AtomicBool::new(false),
            repl_stream_last_db: AtomicU64::new(u64::MAX),
            several_databases: AtomicBool::new(false),
            master_dd_deletes: AtomicBool::new(false),
            master_keeps_vset_quant: AtomicBool::new(false),
            sends_slot_imports: AtomicBool::new(false),
            vset_quant_dropped_until: AtomicU64::new(0),
            full_sync_base: AtomicU64::new(0),
            master_propagates_expiry: AtomicBool::new(true),
            expiry_sweep_owed: AtomicBool::new(true),
            master_propagates_field_expiry: AtomicBool::new(true),
            field_expiry_sweep_owed: AtomicBool::new(true),
            stream_taps: std::sync::atomic::AtomicUsize::new(0),
            taps: RwLock::new(Vec::new()),
            replica_queued_memory: AtomicU64::new(0),
            replica_queues: parking_lot::Mutex::new(Vec::new()),
            repl_generation: AtomicU64::new(0),
            dataset_commit: parking_lot::Mutex::new(()),
            master_addr: RwLock::new(None),
            replica_progress: parking_lot::Mutex::new(std::collections::HashMap::new()),
            slave_link_state: AtomicU8::new(LinkState::Connect as u8),
            master_last_io_ms: AtomicU64::new(0),
            master_link_down_since_ms: AtomicU64::new(0),
            in_step_ms: AtomicU64::new(0),
            full_sync_unfinished: AtomicBool::new(false),
            full_syncs_completed: AtomicU64::new(0),
            rebuilding_indexes: AtomicU32::new(0),
            full_syncs_refused: AtomicU64::new(0),
            last_sync_refusal: RwLock::new(None),
            repl_timeout_secs: AtomicU64::new(60),
            repl_ping_period_secs: AtomicU64::new(10),
            shutdown_timeout_secs: AtomicU64::new(10),
            replica_priority: AtomicU32::new(100),
            replica_announced: AtomicBool::new(true),
            replica_announce_ip: RwLock::new(String::new()),
            stream_closed: AtomicBool::new(false),
            hll_write_format: AtomicU8::new(HllWriteFormat::Legacy as u8),
            hll_sparse_max_bytes: AtomicU64::new(3000),
            min_replicas_to_write: AtomicU32::new(0),
            min_replicas_max_lag: AtomicU64::new(10),
            full_sync_guard: AtomicU8::new(FullSyncGuard::Empty as u8),
            full_sync_guard_ratio: AtomicU64::new(50),
            master_credentials: RwLock::new((String::new(), String::new())),
            requirepass: RwLock::new(String::new()),
            backlog_active: AtomicBool::new(false),
            #[cfg(test)]
            hub_parks: AtomicU64::new(0),
            #[cfg(test)]
            hub_sleeps: AtomicU64::new(0),
            backlog_size: AtomicU64::new(64 * 1024 * 1024),
            backlog_ttl_secs: AtomicU64::new(3600),
            replica_max_backlog_bytes: AtomicU64::new(256 * 1024 * 1024),
            replica_sync_max_backlog_bytes: AtomicU64::new(1024 * 1024 * 1024),
            // Off by default, unlike Redis: see `output_limits`.
            replica_soft_limit_bytes: AtomicU64::new(0),
            replica_soft_limit_secs: AtomicU64::new(0),
            backlog_first_offset: AtomicU64::new(0),
            backlog_histlen: AtomicU64::new(0),
            sync_full: AtomicU64::new(0),
            sync_partial_ok: AtomicU64::new(0),
            sync_partial_err: AtomicU64::new(0),
            resync_point: parking_lot::Mutex::new(None),
            has_resync_point: AtomicBool::new(false),
            aof_holds: parking_lot::Mutex::new(None),
            apply_lock: parking_lot::Mutex::new(()),
            flush_before_load: AtomicBool::new(true),
            repl_id2: RwLock::new(None),
            hub: std::sync::OnceLock::new(),
            stream_origin: RwLock::new(None),
            my_node_id: RwLock::new(None),
            replica_node_ids: parking_lot::Mutex::new(std::collections::HashMap::new()),
            replica_run_ids: parking_lot::Mutex::new(std::collections::HashMap::new()),
            cluster_link: std::sync::OnceLock::new(),
            compaction_linker: std::sync::OnceLock::new(),
            promotion_pending: AtomicBool::new(false),
            promotion_seq: AtomicU64::new(0),
            deferred_from: parking_lot::Mutex::new((None, String::new())),
            rewrite_once_promoted: parking_lot::Mutex::new(None),
            dataset_replacing: AtomicBool::new(false),
            links_stops: AtomicU32::new(0),
            linkers_running: AtomicU32::new(0),
            promotion: parking_lot::Mutex::new(()),
            promotion_deferred: AtomicU64::new(0),
            this: std::sync::OnceLock::new(),
        }
    }

    /// Give the node what links its compactions as it is promoted (once).
    pub fn install_compaction_linker(&self, linker: CompactionLinker) {
        let _ = self.compaction_linker.set(linker);
    }

    /// Link the compactions the node holds as 1.1 kept them, if it holds
    /// any, with writes held: the rules read first, then writes held, then
    /// each linked. For a master at startup, before it serves a client.
    pub fn link_compactions_now(&self) {
        if !crate::snapshot::links_undecided() {
            return;
        }
        let Some(linker) = self.compaction_linker.get() else {
            return;
        };
        let candidates = linker.candidates();
        let _cut = crate::write_gate::cut();
        linker.link(self, candidates);
    }

    /// Link the compactions the node holds as 1.1 kept them on a thread of
    /// its own, which can hold writes: the caller is inside a write, where
    /// they cannot be held. `promotion`: to end promotion `seq` left pending
    /// (`promotion_pending`), first, which it does only if nothing has
    /// changed the node's role since; otherwise for a master, which the
    /// node still is then.
    ///
    /// However the thread ends, promotion `seq` is ended with it, if still
    /// pending: when the thread stops before it links (a panic), the node
    /// takes writes as a master all the same, its links left undecided, and
    /// says so in the log. The hub's clock then starts another thread to
    /// make them ([`ReplState::retry_compaction_links`]); a later promotion
    /// or start as a master makes them too.
    fn link_on_own_thread(&self, promotion: Option<u64>) {
        let Some(linker) = self.compaction_linker.get() else {
            return;
        };
        let state = linker.state.clone();
        /// Counts a linking thread out of `linkers_running` however it
        /// ends, a panic included.
        struct Running<'a>(&'a AtomicU32);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        self.linkers_running.fetch_add(1, Ordering::SeqCst);
        use crate::cpus::BuilderExt as _;
        let spawned = std::thread::Builder::new()
            .name("ts-links".into())
            .spawn_released(move || {
                let Some(state) = state.upgrade() else {
                    return;
                };
                let _running = Running(&state.linkers_running);
                let linked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    state.link_with_writes_held(promotion)
                }));
                // Said once for the stops in a row: the hub's clock tries
                // again, less often after each (`retry_compaction_links`).
                let first_stop =
                    linked.is_err() && state.links_stops.fetch_add(1, Ordering::SeqCst) == 0;
                let ended_here = promotion.is_some_and(|seq| state.end_pending_promotion(seq));
                if ended_here {
                    log_warn!(
                        "Replication: Promotion ended without the compaction links, which the \
                         thread making them did not reach; they are made later, with writes held"
                    );
                } else if first_stop {
                    log_warn!(
                        "Time series: The thread making the compaction links stopped before it \
                         was done; they are made later, with writes held"
                    );
                }
                crate::aof::failpoint("ts-links-ended");
            });
        if let Err(e) = spawned {
            log_warn!("Time series: the compaction links could not be made: {e}");
            self.linkers_running.fetch_sub(1, Ordering::SeqCst);
            self.links_stops.fetch_add(1, Ordering::SeqCst);
            if let Some(seq) = promotion {
                self.end_pending_promotion(seq);
            }
        }
    }

    /// The hub's clock, once a second. A linking thread
    /// ([`ReplState::link_on_own_thread`]) that stopped before it was done
    /// (`links_stops`) left the links undecided: on a master, another thread
    /// makes them, started here: at the first tick after the first stop,
    /// then, while each stops again, 2, 4 and up to 64 ticks after the one
    /// before (`wait`: the ticks left). Not while a linking thread runs (a
    /// slow one is waited for, not joined by another), and not on a
    /// replica, which links them as it is promoted. Nothing to do once they
    /// are made.
    fn retry_compaction_links(&self, wait: &mut u32) {
        let stops = self.links_stops.load(Ordering::SeqCst);
        if stops == 0 {
            return;
        }
        if !crate::snapshot::links_undecided() {
            // A stop counted since the load is left for the next tick.
            let _ = self
                .links_stops
                .compare_exchange(stops, 0, Ordering::SeqCst, Ordering::SeqCst);
            *wait = 0;
            return;
        }
        if *wait > 0 {
            *wait -= 1;
            if *wait > 0 {
                return;
            }
        }
        if self.is_slave() || self.linkers_running.load(Ordering::SeqCst) > 0 {
            return;
        }
        *wait = 1 << stops.min(6);
        if stops == 1 {
            log_info!("Time series: The compaction links are made again, with writes held");
        }
        self.link_on_own_thread(None);
    }

    /// The work of [`ReplState::link_on_own_thread`]'s thread: the rules
    /// read, writes held, promotion `promotion` ended if it is still
    /// pending, and the rules linked.
    fn link_with_writes_held(&self, promotion: Option<u64>) {
        let Some(linker) = self.compaction_linker.get() else {
            return;
        };
        // Read while writes go on: as a replica still, if it is promoted,
        // none of a client's. With the number of the dataset they are of.
        let dataset = crate::snapshot::dataset_number();
        let mut candidates = linker.candidates();
        crate::aof::failpoint("ts-links-gate");
        let _cut = crate::write_gate::cut();
        if crate::aof::injected("ts-links-panic")
            || crate::aof::injected_failure_for_now("ts-links-panic-for-now")
        {
            panic!("test fault ts-links-panic");
        }
        match promotion {
            // The dataset changes only on a replica (a full sync), and a
            // replica promoted again has a later promotion: this one is not
            // pending then, and the rules read are not linked.
            Some(seq) => {
                if !self.end_pending_promotion(seq) {
                    return;
                }
                log_info!("Replication: Promotion ended, compaction links made");
            }
            None if self.is_slave() => return,
            // Another dataset took the place of the one the rules were read
            // from (the node made a replica, sent a dataset, and promoted
            // meanwhile): its own rules are read, with writes held.
            None if crate::snapshot::dataset_number() != dataset => {
                candidates = linker.candidates();
            }
            None => {}
        }
        linker.link(self, candidates);
    }

    /// End promotion `seq`, left pending: from here the node takes writes as
    /// a master. Whether it did: not once the node was made a replica again
    /// (`become_slave`), or promoted again since, which its own thread ends.
    fn end_pending_promotion(&self, seq: u64) -> bool {
        let _promotion = self.promotion.lock();
        if self.promotion_seq.load(Ordering::SeqCst) != seq
            || !self.promotion_pending.swap(false, Ordering::SeqCst)
        {
            return false;
        }
        self.slave_mode.store(false, Ordering::Release);
        stale::note_role(false);
        true
    }

    /// The node gave up its saved resync point with a write of its own, as a
    /// master: compaction links it held back for that point are made now,
    /// after this write, with writes held.
    #[cold]
    fn link_after_giving_up_point(&self) {
        if !self.is_slave() && crate::snapshot::links_undecided() {
            self.link_on_own_thread(None);
        }
    }

    /// Give the replication client its view of the cluster (once).
    pub fn install_cluster_link(&self, link: ClusterLink) {
        let _ = self.cluster_link.set(link);
    }

    /// Whether this node runs in cluster mode (its replication client has a
    /// view of the cluster).
    pub fn in_cluster(&self) -> bool {
        self.cluster_link.get().is_some()
    }

    /// The node id of the master this node follows, if this is a cluster
    /// replica.
    pub fn cluster_master_node(&self) -> Option<String> {
        self.cluster_link.get().and_then(|l| (l.master_node)())
    }

    /// Why this cluster replica takes no full sync now, if it does not: it
    /// stands in an election to replace its master, or the cluster view no
    /// longer has it follow any master (it has won one, or been made a
    /// master otherwise, and is saving that; the replication layer is still
    /// to hear of it). Its dataset is the one to keep; the master's stream,
    /// continued, is applied as before.
    pub fn cluster_promoting(&self) -> Option<&'static str> {
        let link = self.cluster_link.get()?;
        if (link.master_node)().is_none() {
            return Some("this node is taking over from the master: the cluster has it a master");
        }
        if (link.standing)() {
            return Some("this node stands in an election to take over from the master");
        }
        None
    }

    /// Ask the cluster layer to have this replica take over from `node`.
    pub fn request_take_over(&self, node: &str, why: &str) -> bool {
        self.cluster_link
            .get()
            .is_some_and(|l| (l.take_over)(node, why))
    }

    /// Tell the cluster layer `event` (#741); nothing outside cluster mode.
    pub fn slot_imports_event(&self, event: SlotImportsEvent<'_>) {
        if let Some(link) = self.cluster_link.get() {
            (link.slot_imports)(event);
        }
    }

    /// Master side: the imports this node has under way, as a
    /// [`SLOT_IMPORTS_MARKER`] in its two forms, for the replicas that take
    /// them (#741): `live` at once, to those attached, in its place among
    /// the writes; `sync` to each that attaches from now on.
    pub fn send_slot_imports(&self, live: Vec<u8>, sync: Vec<u8>) {
        if !self.sends_slot_imports.load(Ordering::Relaxed) {
            return;
        }
        if let Some(hub) = self.hub.get().and_then(|w| w.upgrade()) {
            let _ = hub.send(HubMsg::SlotImports {
                live: Arc::from(live),
                sync: Arc::from(sync),
            });
        }
    }

    /// Master side: this node's claim of its slots, as a
    /// [`SLOT_IMPORTS_MARKER`] (`TAKEN`), for the replicas that take the
    /// markers: at once, to those attached, in its place among the writes,
    /// and to each that attaches from now on, ahead of what it is sent. Sent
    /// as this node takes slots over, before any write to them is served
    /// here: a replica that has applied a write to them has the claim too.
    pub fn send_slot_claims(&self, marker: Vec<u8>) {
        if !self.sends_slot_imports.load(Ordering::Relaxed) {
            return;
        }
        if let Some(hub) = self.hub.get().and_then(|w| w.upgrade()) {
            let _ = hub.send(HubMsg::SlotClaims {
                marker: Arc::from(marker),
            });
        }
    }

    /// Master side: `marker`, a [`SLOT_IMPORTS_MARKER`], to the replicas
    /// attached that take the markers, at once, in its place among the
    /// writes. Not kept: a replica that attaches later is not sent it. Not in
    /// the backlog, nor counted in any offset.
    pub fn send_slot_marker(&self, marker: Vec<u8>) {
        if !self.sends_slot_imports.load(Ordering::Relaxed) {
            return;
        }
        if let Some(hub) = self.hub.get().and_then(|w| w.upgrade()) {
            let _ = hub.send(HubMsg::SlotMarker {
                marker: Arc::from(marker),
            });
        }
    }

    /// Replica side: the cluster node id this node gives its master
    /// (`REPLCONF node-id`), in cluster mode; `None` otherwise.
    pub fn set_my_node_id(&self, id: Option<String>) {
        *self.my_node_id.write() = id;
    }

    pub fn my_node_id(&self) -> Option<String> {
        self.my_node_id.read().clone()
    }

    /// Master side: the node id replica link `replica_id` gave
    /// (`REPLCONF node-id`). Forgotten with the link (`forget_replica`); an
    /// id noted for a link that never registered is let go of once there
    /// are many more than links.
    pub fn note_replica_node_id(&self, replica_id: u64, node_id: Option<String>) {
        let Some(node_id) = node_id else {
            return;
        };
        let mut ids = self.replica_node_ids.lock();
        if ids.len() >= 1024 {
            let live = self.replica_progress.lock();
            ids.retain(|id, _| live.contains_key(id));
        }
        ids.insert(replica_id, node_id);
    }

    /// Master side: the run id replica link `replica_id` gave
    /// (`REPLCONF run-id`), with the port it announced: the replica is the
    /// server of that run id that serves that port (one process can hold
    /// several servers, in tests). Kept and let go of as the node ids are.
    pub fn note_replica_run_id(
        &self,
        replica_id: u64,
        run_id: Option<String>,
        listening_port: Option<u16>,
    ) {
        let Some(run_id) = run_id else {
            return;
        };
        let run_id = format!("{run_id}:{}", listening_port.unwrap_or(0));
        let mut ids = self.replica_run_ids.lock();
        if ids.len() >= 1024 {
            let live = self.replica_progress.lock();
            ids.retain(|id, _| live.contains_key(id));
        }
        ids.insert(replica_id, run_id);
    }

    /// The other links registered from the replica link `replica_id` came
    /// from (the same run id and port): none for a replica that gave no run
    /// id.
    fn other_links_of(&self, replica_id: u64) -> Vec<u64> {
        let ids = self.replica_run_ids.lock();
        let Some(run_id) = ids.get(&replica_id) else {
            return Vec::new();
        };
        let live = self.replica_progress.lock();
        ids.iter()
            .filter(|(id, other)| **id != replica_id && *other == run_id && live.contains_key(id))
            .map(|(id, _)| *id)
            .collect()
    }

    /// The replica links attached now, for [`links_of_replicas`].
    pub fn replica_links(&self) -> Vec<LinkSeen> {
        let ids = self.replica_node_ids.lock();
        self.replica_peers
            .lock()
            .iter()
            .map(|(id, ip, port)| LinkSeen {
                id: *id,
                ip: ip.clone(),
                port: *port,
                node_id: ids.get(id).cloned(),
            })
            .collect()
    }

    /// On a thread that may block (off the runtime, holding no gate or
    /// lock): wait until each replica in `required` has a link to this
    /// master, online, that has acknowledged everything written before now,
    /// and each one in `if_attached` that has a link has; or until
    /// `deadline`. Which links are a replica's: [`links_of_replicas`]. If one
    /// has not: which (its index in `required`, then in `if_attached`),
    /// whether a link was found for it, and where links are attached from.
    /// Links of other replicas neither count nor hold the wait up.
    ///
    /// A hub barrier first, as `WAIT` takes one: every write handed to the
    /// hub before now has been fanned out, and each link's target is what it
    /// has been sent. A link that attaches meanwhile counts once it has
    /// acknowledged what it had been sent when first seen (its full sync or
    /// its backlog covers the rest).
    pub fn replicas_have_all_blocking(
        &self,
        required: &[ReplicaWanted],
        if_attached: &[ReplicaWanted],
        deadline: std::time::Instant,
    ) -> Result<(), ReplicaBehind> {
        let pause = || std::thread::sleep(std::time::Duration::from_millis(1));
        let attached_from = |links: &[LinkSeen]| {
            links
                .iter()
                .map(|l| match &l.node_id {
                    Some(n) => format!("{}:{} (node {n})", l.ip, l.port),
                    None => format!("{}:{}", l.ip, l.port),
                })
                .collect::<Vec<String>>()
        };
        if required.is_empty() && if_attached.is_empty() {
            return Ok(());
        }
        if !self.replica_progress.lock().is_empty()
            && let Some(hub) = self.hub.get().and_then(|w| w.upgrade())
        {
            let (barrier_tx, mut barrier_rx) = tokio::sync::oneshot::channel();
            if hub.send(HubMsg::Barrier(barrier_tx)).is_ok() {
                while let Err(tokio::sync::oneshot::error::TryRecvError::Empty) =
                    barrier_rx.try_recv()
                {
                    if std::time::Instant::now() >= deadline {
                        return Err(ReplicaBehind {
                            index: 0,
                            linked: None,
                            attached_from: attached_from(&self.replica_links()),
                        });
                    }
                    pause();
                }
            }
        }
        let wanted: Vec<ReplicaWanted> = required.iter().chain(if_attached).cloned().collect();
        let mut targets: std::collections::HashMap<u64, (Arc<ReplicaProgress>, u64)> =
            std::collections::HashMap::new();
        loop {
            let mut links = self.replica_links();
            {
                let live = self.replica_progress.lock();
                targets.retain(|id, _| live.contains_key(id));
                for (id, p) in live.iter() {
                    targets
                        .entry(*id)
                        .or_insert_with(|| (Arc::clone(p), p.sent.load(Ordering::Relaxed)));
                }
            }
            links.retain(|l| targets.contains_key(&l.id));
            let caught_up = |id: u64| {
                targets.get(&id).is_some_and(|(p, target)| {
                    p.state() == ReplicaState::Online && p.reached(*target)
                })
            };
            let of = links_of_replicas(&wanted, &links);
            let behind = (0..required.len())
                .find(|&i| !of[i].caught_up(caught_up))
                .or_else(|| {
                    (required.len()..wanted.len())
                        .find(|&i| !of[i].ids.is_empty() && !of[i].caught_up(caught_up))
                });
            let Some(index) = behind else {
                return Ok(());
            };
            if self.is_slave() || std::time::Instant::now() >= deadline {
                return Err(ReplicaBehind {
                    index,
                    linked: Some(!of[index].ids.is_empty()),
                    attached_from: attached_from(&self.replica_links()),
                });
            }
            pause();
        }
    }

    /// The node whose stream this replica's dataset is from, if known.
    pub fn stream_origin(&self) -> Option<String> {
        self.stream_origin.read().clone()
    }

    /// Whether this replica's dataset is a copy of what `node` had at some
    /// moment: a full sync from it has been loaded, or its stream continued.
    pub fn holds_dataset_of(&self, node: &str) -> bool {
        self.resync_point.lock().is_some() && self.stream_origin.read().as_deref() == Some(node)
    }

    pub fn set_stream_origin(&self, node: Option<String>) {
        *self.stream_origin.write() = node;
    }

    /// A replica that started on a saved resync point: that point is a
    /// position in the stream of the master its cluster config names. So is
    /// a dataset it loaded at startup without one (`holds_keys`: from its
    /// AOF, which gives no position): it is what that master sent it. Known,
    /// a sync from that master, back without its dataset after serving
    /// again, is held to the guard's ratio.
    pub fn note_stream_origin_if_unknown(&self, node: Option<String>, holds_keys: bool) {
        if self.resync_point.lock().is_none() && !holds_keys {
            return;
        }
        let mut origin = self.stream_origin.write();
        if origin.is_none() {
            *origin = node;
        }
    }

    /// Whether a write on this master has to be sent to the hub: a replica is
    /// attached, or the backlog is being kept for one that may come back.
    #[inline]
    pub fn feeds_hub(&self) -> bool {
        self.connected_replicas.load(Ordering::Relaxed) > 0
            || self.backlog_active.load(Ordering::Relaxed)
    }

    /// Record where this node's dataset stands in its master's stream.
    pub fn set_resync_point(&self, point: Option<ResyncPoint>) {
        let mut slot = self.resync_point.lock();
        self.has_resync_point
            .store(point.is_some(), Ordering::Relaxed);
        *slot = point;
    }

    /// A client wrote to this node directly. Whatever stream its dataset was
    /// a position in, it is not one any more.
    #[inline]
    pub fn note_local_write(&self) {
        if self.has_resync_point.load(Ordering::Relaxed) {
            self.set_resync_point(None);
            self.link_after_giving_up_point();
        }
    }

    /// [`note_local_write`](Self::note_local_write) for the command `name`
    /// a client sent: not for a `SELECT` or a `SCRIPT`, which change no data
    /// (`writes_the_dataset`). Looked at only when there is a point to lose.
    #[inline]
    pub fn note_local_write_of(&self, name: &str) {
        if self.has_resync_point.load(Ordering::Relaxed) && !matches!(name, "SELECT" | "SCRIPT") {
            self.set_resync_point(None);
            self.link_after_giving_up_point();
        }
    }

    /// The replica's row for `replica_id`, if it is registered.
    pub fn replica(&self, replica_id: u64) -> Option<Arc<ReplicaProgress>> {
        self.replica_progress.lock().get(&replica_id).cloned()
    }

    /// Attach a tap to the write stream. Call with the write gate closed
    /// (`write_gate::cut`), so that it starts between two whole writes.
    pub fn attach_tap(&self, id: u64, tx: std::sync::mpsc::Sender<ReplPayload>) {
        let mut taps = self.taps.write();
        taps.push((id, tx));
        self.stream_taps.store(taps.len(), Ordering::Relaxed);
        // The first write a new consumer sees must say which database it is
        // for.
        self.repl_stream_last_db.store(u64::MAX, Ordering::Relaxed);
    }

    /// Detach a tap; its receiver then sees the end of the stream. Call with
    /// the write gate closed, so that it ends between two whole writes.
    pub fn detach_tap(&self, id: u64) {
        let mut taps = self.taps.write();
        taps.retain(|(tap, _)| *tap != id);
        self.stream_taps.store(taps.len(), Ordering::Relaxed);
    }

    /// A client is switching to database `db`.
    ///
    /// The write stream says which database a write belongs to with a
    /// `SELECT` in front of it, sent only when the database changes. That is
    /// exact while one client at a time writes. With two — one in db 0, one in
    /// db 3 — the check "has the database changed?" and the two sends are not
    /// one step: the db-0 client's write can be queued behind the other's
    /// `SELECT 3`, and a replica (or an AOF replay, or a restore) then applies
    /// it to db 3. Keys end up in the wrong database on the other side.
    ///
    /// So from the first time any client leaves db 0, every write carries its
    /// own `SELECT` in the same buffer, and nothing can come between them. A
    /// server that only ever uses db 0 — most of them, and every cluster node
    /// — pays nothing: no `SELECT`s, and one atomic load to know it.
    ///
    /// The switch happens with the write gate closed, so that no write is
    /// already on its way without a `SELECT` when the first one with a
    /// different database is sent. A client's `SELECT` is a write, and in
    /// the gate when it runs, where a cut is none: it makes the switch
    /// before it enters the gate (`handler::first_select_of_another_database`,
    /// #423), and this, when it runs, finds it made.
    pub fn note_database_selected(&self, db: usize) {
        if db == 0 || self.several_databases.load(Ordering::Relaxed) {
            return;
        }
        // `None` inside a transaction or a script that holds the command
        // gate alone, so that no other command's write is in flight; the
        // flag is set all the same. A script beside others may not make the
        // switch (`handler::run_from_script`).
        let _cut = crate::write_gate::cut();
        self.several_databases.store(true, Ordering::Relaxed);
    }

    /// `parts` encoded for the write stream, in database `db`: with the
    /// `SELECT` the stream needs before it, if it needs one.
    ///
    /// Usually one buffer. Two — a `SELECT`, then the command — only while
    /// the server has never used a database other than 0, where the one
    /// `SELECT 0` that opens the stream cannot be mistaken for another's.
    fn encode_for_stream(&self, db: usize, parts: &[Vec<u8>]) -> Vec<Vec<u8>> {
        let select = || {
            crate::resp::write::encode_resp_command(&[
                b"SELECT".to_vec(),
                db.to_string().into_bytes(),
            ])
        };
        let command = crate::resp::write::encode_resp_command(parts);
        if self.several_databases.load(Ordering::Relaxed) {
            let mut both = select();
            both.extend_from_slice(&command);
            vec![both]
        } else if self.repl_stream_last_db.load(Ordering::Relaxed) != db as u64 {
            vec![select(), command]
        } else {
            test_delay_of_a_bare_write(parts);
            vec![command]
        }
    }

    /// Hand one encoded write to every tap.
    fn feed_taps(&self, payload: &[u8]) {
        let taps = self.taps.read();
        if taps.is_empty() {
            return;
        }
        let payload: ReplPayload = Arc::from(payload);
        for (_, tx) in taps.iter() {
            // A tap whose receiver has gone is detached by its owner.
            let _ = tx.send(Arc::clone(&payload));
        }
    }

    /// `(masteruser, masterauth)`. An empty password means "do not AUTH".
    pub fn master_credentials(&self) -> (String, String) {
        self.master_credentials.read().clone()
    }

    pub fn set_master_user(&self, user: &str) {
        self.master_credentials.write().0 = user.to_string();
    }

    pub fn set_master_auth(&self, password: &str) {
        self.master_credentials.write().1 = password.to_string();
    }

    /// The current `requirepass` (empty: none).
    pub fn requirepass(&self) -> String {
        self.requirepass.read().clone()
    }

    pub fn set_requirepass(&self, password: &str) {
        *self.requirepass.write() = password.to_string();
    }

    /// The current `replica-announce-ip` (empty: none).
    pub fn replica_announce_ip(&self) -> String {
        self.replica_announce_ip.read().clone()
    }

    pub fn set_replica_announce_ip(&self, ip: &str) {
        *self.replica_announce_ip.write() = ip.to_string();
    }

    /// A master-role state carrying the replication settings from `config`.
    pub fn from_config(config: &crate::config::Config) -> Self {
        let state = Self::new_master();
        state
            .repl_timeout_secs
            .store(config.repl_timeout.max(1), Ordering::Relaxed);
        state
            .repl_ping_period_secs
            .store(config.repl_ping_replica_period, Ordering::Relaxed);
        state
            .shutdown_timeout_secs
            .store(config.shutdown_timeout, Ordering::Relaxed);
        state
            .replica_priority
            .store(config.replica_priority, Ordering::Relaxed);
        state
            .replica_announced
            .store(config.replica_announced, Ordering::Relaxed);
        state
            .min_replicas_to_write
            .store(config.min_replicas_to_write, Ordering::Relaxed);
        state
            .min_replicas_max_lag
            .store(config.min_replicas_max_lag, Ordering::Relaxed);
        state.set_full_sync_guard(
            FullSyncGuard::parse(&config.replica_full_sync_guard).unwrap_or(FullSyncGuard::Empty),
        );
        state.full_sync_guard_ratio.store(
            config.replica_full_sync_guard_ratio.min(100),
            Ordering::Relaxed,
        );
        state.set_master_user(&config.masteruser);
        state.set_master_auth(&config.masterauth);
        state.set_requirepass(&config.requirepass);
        state.set_replica_announce_ip(&config.replica_announce_ip);
        state
            .backlog_size
            .store(config.repl_backlog_size, Ordering::Relaxed);
        state
            .backlog_ttl_secs
            .store(config.repl_backlog_ttl, Ordering::Relaxed);
        state
            .replica_max_backlog_bytes
            .store(config.repl_replica_max_backlog_bytes, Ordering::Relaxed);
        state.replica_sync_max_backlog_bytes.store(
            config.repl_replica_sync_max_backlog_bytes,
            Ordering::Relaxed,
        );
        let replica = config
            .client_output_buffer_limit
            .get(crate::output_limits::Class::Replica);
        state
            .replica_soft_limit_bytes
            .store(replica.soft, Ordering::Relaxed);
        state
            .replica_soft_limit_secs
            .store(replica.soft_seconds, Ordering::Relaxed);
        state.set_hll_write_format(
            HllWriteFormat::parse(&config.hll_write_format).unwrap_or(HllWriteFormat::Legacy),
        );
        state.set_hll_sparse_max_bytes(config.hll_sparse_max_bytes);
        state.flush_before_load.store(
            flush_before_load(&config.repl_diskless_load).unwrap_or(true),
            Ordering::Relaxed,
        );
        state
    }

    pub fn hll_write_format(&self) -> HllWriteFormat {
        match self.hll_write_format.load(Ordering::Relaxed) {
            1 => HllWriteFormat::Redis,
            2 => HllWriteFormat::RedisSparse,
            _ => HllWriteFormat::Legacy,
        }
    }

    pub fn set_hll_write_format(&self, format: HllWriteFormat) {
        self.hll_write_format.store(format as u8, Ordering::Relaxed);
    }

    pub fn hll_sparse_max_bytes(&self) -> u64 {
        self.hll_sparse_max_bytes.load(Ordering::Relaxed)
    }

    pub fn set_hll_sparse_max_bytes(&self, bytes: u64) {
        self.hll_sparse_max_bytes.store(bytes, Ordering::Relaxed);
    }

    pub fn full_sync_guard(&self) -> FullSyncGuard {
        match self.full_sync_guard.load(Ordering::Relaxed) {
            0 => FullSyncGuard::Off,
            2 => FullSyncGuard::Shrink,
            _ => FullSyncGuard::Empty,
        }
    }

    pub fn set_full_sync_guard(&self, guard: FullSyncGuard) {
        self.full_sync_guard.store(guard as u8, Ordering::Relaxed);
    }

    /// How long a replica waits on a silent master before giving up on it,
    /// and a master on a silent replica.
    pub fn repl_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.repl_timeout_secs.load(Ordering::Relaxed).max(1))
    }

    /// Whether replica `replica_id`'s connection is to be closed: it is
    /// online and has sent no `REPLCONF ACK` for longer than `repl-timeout`,
    /// or its full-sync payload is being written and it has taken none of it
    /// for that long (`Some(true)`); or the hub has let go of it
    /// (`Some(false)`).
    fn replica_is_done(&self, replica_id: u64) -> Option<bool> {
        let timeout_ms = self.repl_timeout().as_millis() as u64;
        match self.replica_progress.lock().get(&replica_id) {
            None => Some(false),
            Some(p)
                if (p.state() == ReplicaState::Online
                    && unix_ms().saturating_sub(p.last_ack_ms.load(Ordering::Relaxed))
                        > timeout_ms)
                    || p.sync_stalled(timeout_ms) =>
            {
                Some(true)
            }
            Some(_) => None,
        }
    }

    /// Resolves once replica `replica_id` has gone silent (`true`), or once
    /// the hub has let go of it (`false`): its connection is then to be
    /// closed.
    ///
    /// Let go of, for its queue limit, a replica that reads nothing (a
    /// stopped process, whose kernel still answers) kept its connection, and
    /// its queue, for good: its forwarder waited on a write that never
    /// finished, and the hub, having forgotten it, no longer timed it out
    /// (#542).
    ///
    /// A replica sends an ACK every second. One whose host is gone without
    /// closing the connection (a terminated VM, a lost network path, a paused
    /// container) sends none, and nothing else ended its connection: the
    /// socket stays open while the peer's kernel answers, and when it does
    /// not, for the kernel's retransmission limit, a quarter of an hour. It
    /// was listed `online` with its lag growing, and counted in
    /// `connected_slaves`, until the master restarted. Redis drops it after
    /// `repl-timeout`, as this does. Only once online: a replica sends no ACK
    /// while it loads the dataset.
    ///
    /// While its full-sync payload is written, the replica is timed out on
    /// the payload instead: one that takes no part of it for `repl-timeout`
    /// is let go of, and the payload and its queue with it. One that takes
    /// it slowly, a little at a time, is not ([`ReplicaProgress::note_sync_progress`]).
    pub async fn replica_timed_out(&self, replica_id: u64) -> bool {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            if let Some(silent) = self.replica_is_done(replica_id) {
                return silent;
            }
        }
    }

    pub fn link_state(&self) -> LinkState {
        match self.slave_link_state.load(Ordering::Acquire) {
            1 => LinkState::Connecting,
            2 => LinkState::Sync,
            3 => LinkState::Connected,
            _ => LinkState::Connect,
        }
    }

    /// Move the replica link to `state`, keeping `slave_link_up` and the
    /// down-since timestamp consistent with it.
    ///
    /// "Up" means synced and streaming, as it does in Redis — not "a TCP
    /// connection exists". A link that is still handshaking or loading the
    /// full-sync payload reports down, with `master_sync_in_progress` saying
    /// why.
    pub fn set_link_state(&self, state: LinkState) {
        let was_up = self.slave_link_up.load(Ordering::Acquire);
        let now_up = state == LinkState::Connected;
        self.slave_link_state.store(state as u8, Ordering::Release);
        self.slave_link_up.store(now_up, Ordering::Release);
        if now_up {
            self.master_link_down_since_ms.store(0, Ordering::Relaxed);
        } else if was_up || self.master_link_down_since_ms.load(Ordering::Relaxed) == 0 {
            self.master_link_down_since_ms
                .store(unix_ms(), Ordering::Relaxed);
        }
    }

    /// Replica side: a full sync from the master has begun. Until the
    /// replica has loaded it and streamed since, it does not stand for
    /// election ([`Self::full_sync_unfinished`]).
    pub fn note_full_sync_started(&self) {
        self.full_sync_unfinished.store(true, Ordering::SeqCst);
        self.in_step_ms.store(0, Ordering::SeqCst);
    }

    /// Replica side: streaming, with everything the master has sent so far
    /// applied ([`Self::in_step_ms`]).
    #[inline]
    pub fn note_in_step(&self) {
        self.in_step_ms.store(unix_ms(), Ordering::Relaxed);
        if self.full_sync_unfinished.load(Ordering::Relaxed)
            && self.full_sync_unfinished.swap(false, Ordering::SeqCst)
        {
            self.full_syncs_completed.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Record that bytes just arrived from the master.
    #[inline]
    pub fn note_master_io(&self) {
        self.master_last_io_ms.store(unix_ms(), Ordering::Relaxed);
    }

    /// Seconds since the last byte from the master, or `-1` while the link is
    /// down (Redis reports `-1` there too: a stale timestamp says nothing
    /// useful about a link that no longer exists).
    pub fn master_last_io_seconds_ago(&self) -> i64 {
        if !self.slave_link_up.load(Ordering::Acquire) {
            return -1;
        }
        match self.master_last_io_ms.load(Ordering::Relaxed) {
            0 => -1,
            at => (unix_ms().saturating_sub(at) / 1000) as i64,
        }
    }

    /// Seconds the link has been down, or `None` while it is up.
    pub fn master_link_down_since_seconds(&self) -> Option<u64> {
        if self.slave_link_up.load(Ordering::Acquire) {
            return None;
        }
        match self.master_link_down_since_ms.load(Ordering::Relaxed) {
            0 => Some(0),
            at => Some(unix_ms().saturating_sub(at) / 1000),
        }
    }

    /// Record a replica in the shared state. Synchronous and idempotent.
    ///
    /// Everything a *writer* consults to decide what to emit has to change at
    /// the instant of the full-sync cut, not whenever the hub task gets round
    /// to the registration message:
    ///
    /// * `connected_replicas` — a write only propagates if it reads this as
    ///   non-zero. Left to the hub, the first replica's registration raced the
    ///   first writes after the cut; those were applied on the master, missing
    ///   from the payload, and never sent.
    /// * `repl_stream_last_db` — reset so the first write the new replica is
    ///   sent carries a `SELECT`. Left to the hub, a write could slip out
    ///   without one and be applied to db 0 on the replica.
    ///
    /// The hub calls this too when it processes the registration; the second
    /// call finds the row and changes nothing.
    pub fn register_replica(
        &self,
        replica_id: u64,
        peer_ip: String,
        peer_port: u16,
        base: u64,
    ) -> Arc<ReplicaProgress> {
        self.register_replica_at(
            replica_id,
            peer_ip,
            peer_port,
            base,
            0,
            ReplicaState::WaitBgsave,
        )
    }

    /// [`Self::register_replica`], for a replica that has already been sent
    /// `sent` bytes and is in `replica_state`: a partial resync, sent its
    /// backlog and online at once. Both are set before anything can see the
    /// replica, so that a `WAIT` never takes it for one that has been sent
    /// nothing. It has acknowledged nothing until it says so, not even
    /// `base` ([`ReplicaProgress::acked`]).
    pub fn register_replica_at(
        &self,
        replica_id: u64,
        peer_ip: String,
        peer_port: u16,
        base: u64,
        sent: u64,
        replica_state: ReplicaState,
    ) -> Arc<ReplicaProgress> {
        let mut acks = self.replica_acks.lock();
        if acks.contains_key(&replica_id)
            && let Some(existing) = self.replica_progress.lock().get(&replica_id)
        {
            // Only the registrations that send nothing first (a full sync's)
            // are ever repeated: one that comes with a backlog (a partial
            // resync's) is a new connection, with an id of its own. Its
            // `sent` would be lost here.
            debug_assert_eq!(
                sent, 0,
                "replica {replica_id} registered again with a backlog"
            );
            return Arc::clone(existing);
        }
        self.repl_stream_last_db.store(u64::MAX, Ordering::Relaxed);
        acks.insert(replica_id, base);
        let progress = ReplicaProgress::new(base);
        progress.sent.store(sent, Ordering::Relaxed);
        progress.set_state(replica_state);
        let progress = Arc::new(progress);
        self.replica_progress
            .lock()
            .insert(replica_id, Arc::clone(&progress));
        self.replica_peers
            .lock()
            .push((replica_id, peer_ip, peer_port));
        self.connected_replicas.fetch_add(1, Ordering::Relaxed);
        self.replicas_changed.notify_waiters();
        progress
    }

    /// Snapshot, per connected replica, how many stream bytes it has been sent
    /// so far. `WAIT` takes this after a hub barrier and then waits for each
    /// replica to acknowledge its own target — see [`ReplicaProgress`].
    pub fn wait_targets(&self) -> Vec<(Arc<ReplicaProgress>, u64)> {
        self.replica_progress
            .lock()
            .values()
            .map(|p| (Arc::clone(p), p.sent.load(Ordering::Relaxed)))
            .collect()
    }

    /// How many of `targets` are online and have acknowledged everything they
    /// had been sent when the snapshot was taken. As in Redis, a replica that
    /// is not online yet is not counted.
    pub fn count_reached(targets: &[(Arc<ReplicaProgress>, u64)]) -> i64 {
        targets
            .iter()
            .filter(|(p, target)| p.state() == ReplicaState::Online && p.reached(*target))
            .count() as i64
    }

    /// Whether this server, a master, is to refuse writes for want of good
    /// replicas (`min-replicas-to-write`, `min-replicas-max-lag`): Redis's
    /// rule, for a master cut off from its replicas. Without it a master on
    /// the wrong side of a partition goes on acknowledging writes until it
    /// learns it has been replaced, and those writes are lost when the
    /// partition heals. One relaxed load when the setting is off.
    pub fn lacks_good_replicas(&self) -> bool {
        let wanted = self.min_replicas_to_write.load(Ordering::Relaxed);
        if wanted == 0 {
            return false;
        }
        let max_lag = self.min_replicas_max_lag.load(Ordering::Relaxed);
        if max_lag == 0 || self.is_slave() {
            return false;
        }
        self.good_replica_count(max_lag) < wanted as i64
    }

    /// Replicas that are online and acknowledged within the last
    /// `max_lag_secs` — Redis's definition of a "good" replica for
    /// `min-replicas-to-write`. One still receiving its dataset is not one.
    pub fn good_replica_count(&self, max_lag_secs: u64) -> i64 {
        self.replica_progress
            .lock()
            .values()
            .filter(|p| p.state() == ReplicaState::Online && p.lag_secs() <= max_lag_secs)
            .count() as i64
    }

    /// The master this node is currently following, if any.
    pub fn master_addr(&self) -> Option<(String, u16)> {
        self.master_addr.read().clone()
    }

    /// Record a new replication target. Called by `REPLICAOF <host> <port>` (and
    /// the cluster/startup equivalents) so `INFO`/`ROLE` reflect where this node
    /// is actually pointed rather than where it was pointed at boot.
    pub fn set_master_addr(&self, host: &str, port: u16) {
        *self.master_addr.write() = Some((host.to_string(), port));
    }

    /// True when this node is already following exactly `host:port`. `REPLICAOF`
    /// uses this to no-op instead of tearing down a healthy link — operators
    /// re-issue `REPLICAOF` on every reconcile pass, and restarting replication
    /// each time would mean a full resync per pass.
    pub fn is_already_following(&self, host: &str, port: u16) -> bool {
        self.is_slave()
            && matches!(
                &*self.master_addr.read(),
                Some((h, p)) if *p == port && h.eq_ignore_ascii_case(host)
            )
    }

    pub fn role(&self) -> String {
        self.role.read().clone()
    }

    /// The role as `HELLO` names it: Redis says `replica` there, where `ROLE`
    /// and `INFO` still say `slave`.
    pub fn hello_role(&self) -> String {
        match self.role().as_str() {
            "slave" => "replica".to_string(),
            other => other.to_string(),
        }
    }

    /// The current replication epoch. A `start_replica` task whose claimed epoch
    /// no longer equals this has been superseded and must stop.
    #[inline]
    pub fn generation(&self) -> u64 {
        self.repl_generation.load(Ordering::Acquire)
    }

    /// Claim a fresh replication epoch, superseding every task holding an older
    /// one. Called by `start_replica` at task entry, so *every* spawn path
    /// (`REPLICAOF`, cluster reattach, `--replicaof` at startup) supersedes the
    /// previous task without each call site having to remember to do it.
    #[inline]
    pub fn begin_replication_epoch(&self) -> u64 {
        let commit = self.dataset_commit.lock();
        self.claim_replication_epoch(&commit)
    }

    /// [`Self::begin_replication_epoch`] with `dataset_commit` held by the
    /// caller (`commit`, from [`Self::dataset_commit_for_command`]), who
    /// lets go of it.
    pub fn begin_replication_epoch_holding(&self, commit: &parking_lot::MutexGuard<'_, ()>) -> u64 {
        self.claim_replication_epoch(commit)
    }

    /// The epoch change itself, `dataset_commit` held. A promotion left to
    /// a thread of its own (`promotion_deferred`) is superseded by it.
    fn claim_replication_epoch(&self, _commit: &parking_lot::MutexGuard<'_, ()>) -> u64 {
        {
            let _promotion = self.promotion.lock();
            self.promotion_deferred.store(0, Ordering::SeqCst);
            self.rewrite_once_promoted.lock().take();
        }
        self.repl_generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// `dataset_commit`, for a role change made by a command: waited for
    /// outside a write; inside one (`EXEC`), only for
    /// [`LOCK_WAIT_IN_WRITE`], and `Err` says why not then. Its holder, a
    /// full sync putting a dataset in place, cuts through the write gate
    /// before it lets go of it, and that cut waits for this thread's write
    /// to end.
    pub fn dataset_commit_for_command(&self) -> Result<parking_lot::MutexGuard<'_, ()>, String> {
        if !crate::write_gate::held_by_this_thread() {
            return Ok(self.dataset_commit.lock());
        }
        self.dataset_commit
            .try_lock_for(LOCK_WAIT_IN_WRITE)
            .ok_or_else(|| FULL_SYNC_IN_PLACE.to_string())
    }

    #[inline]
    pub fn become_master(&self) {
        // An error is logged where it is made.
        let _ = self.try_become_master();
    }

    /// [`Self::become_master`] for a command (`REPLICAOF NO ONE`, `CLUSTER
    /// RESET`): `Err` says why the node is not promoted, with nothing
    /// changed.
    pub fn try_become_master(&self) -> Result<(), String> {
        // Inside a write of this thread (`EXEC`), `dataset_commit` and the
        // applier's lock are taken only if they are free within a moment:
        // a full sync putting a dataset in place and a save hold them while
        // they cut through the write gate, and that cut waits for this
        // thread's write to end. Otherwise a thread of its own completes
        // the promotion once they are let go of (`defer_promotion`).
        if crate::write_gate::held_by_this_thread() {
            return match self.promotion_locks_in_write() {
                Some(locks) => {
                    self.become_master_holding(locks);
                    Ok(())
                }
                None => self.defer_promotion(),
            };
        }
        // Promotion supersedes any in-flight replication task, including one
        // blocked mid-stream on a master that no longer exists. Not while a
        // full sync is putting the master's dataset in place: see
        // `dataset_commit`.
        let commit = self.dataset_commit.lock();
        self.repl_generation.fetch_add(1, Ordering::AcqRel);
        // Where this replica stands in the stream it followed, read between
        // two of its applier's batches: that stream goes on as this master's
        // own (#109).
        let followed = self.slave_mode.load(Ordering::Acquire).then(|| {
            let _applying = self.apply_lock.lock();
            self.resync_point.lock().clone()
        });
        self.promote(commit, followed);
        Ok(())
    }

    /// `dataset_commit`, and on a replica the applier's lock, for a
    /// promotion inside a write of this thread: each if free within
    /// [`LOCK_WAIT_IN_WRITE`], or `None`, neither held. The applier is not
    /// between them meanwhile: it takes its lock only once it is through
    /// the command gate, which `EXEC` holds alone.
    pub fn promotion_locks_in_write(&self) -> Option<PromotionLocks<'_>> {
        let commit = self.dataset_commit.try_lock_for(LOCK_WAIT_IN_WRITE)?;
        if !self.slave_mode.load(Ordering::Acquire) {
            return Some(PromotionLocks {
                commit,
                applying: None,
            });
        }
        let applying = self.apply_lock.try_lock_for(LOCK_WAIT_IN_WRITE)?;
        Some(PromotionLocks {
            commit,
            applying: Some(applying),
        })
    }

    /// [`Self::become_master`] with its locks already held (`locks`, from
    /// [`Self::promotion_locks_in_write`]): the promotion is made now.
    pub fn become_master_holding(&self, locks: PromotionLocks<'_>) {
        let PromotionLocks { commit, applying } = locks;
        self.repl_generation.fetch_add(1, Ordering::AcqRel);
        let followed = applying.map(|_applying| self.resync_point.lock().clone());
        self.promote(commit, followed);
    }

    /// Whether a promotion asked for inside a write is waiting for its
    /// thread ([`Self::defer_promotion`]): the node answers as a master and
    /// refuses writes until that thread completes it.
    pub fn promotion_deferred(&self) -> bool {
        self.promotion_deferred.load(Ordering::SeqCst) != 0
    }

    /// A promotion asked for inside a write of this thread while a full
    /// sync or a save holds `dataset_commit` or the applier's lock. The
    /// node answers as a master from here (`ROLE`, `INFO`, `CONFIG
    /// REWRITE`), and keeps refusing writes as a replica until a thread of
    /// its own, which waits for those locks, completes the promotion
    /// ([`Self::complete_deferred_promotion`]). A later epoch change
    /// (`REPLICAOF host port`) or `become_slave` supersedes it. `Err` if
    /// that thread cannot be started, the node left as it was.
    fn defer_promotion(&self) -> Result<(), String> {
        let Some(me) = self.this.get().and_then(std::sync::Weak::upgrade) else {
            // Without a hub (unit tests) there is no thread to hand it to,
            // nor any full sync or save to wait for.
            let commit = self.dataset_commit.lock();
            self.repl_generation.fetch_add(1, Ordering::AcqRel);
            let followed = self.slave_mode.load(Ordering::Acquire).then(|| {
                let _applying = self.apply_lock.lock();
                self.resync_point.lock().clone()
            });
            self.promote(commit, followed);
            return Ok(());
        };
        // The role and the number change together, under `promotion`: an
        // epoch change or `become_slave` from another thread meanwhile
        // comes wholly before this or wholly after. A promotion already
        // waiting keeps what the node was before it.
        let (seq, was, generation) = {
            let _promotion = self.promotion.lock();
            let was = if self.promotion_deferred.load(Ordering::SeqCst) != 0 {
                self.deferred_from.lock().clone()
            } else {
                (self.master_addr.read().clone(), self.role.read().clone())
            };
            *self.deferred_from.lock() = was.clone();
            let seq = self.promotion_seq.fetch_add(1, Ordering::SeqCst) + 1;
            self.promotion_deferred.store(seq, Ordering::SeqCst);
            *self.master_addr.write() = None;
            *self.role.write() = "master".into();
            (seq, was, self.repl_generation.load(Ordering::Acquire))
        };
        log_info!(
            "Replication: Promotion waits for a full sync or a save in progress; a thread of its \
             own completes it, and writes are refused until then"
        );
        use crate::cpus::BuilderExt as _;
        let spawned = std::thread::Builder::new()
            .name("kividb-promote".into())
            .spawn_released(move || me.complete_deferred_promotion(seq));
        if let Err(e) = spawned {
            log_error!("Replication: the promotion could not be completed: {e}");
            let _promotion = self.promotion.lock();
            if self
                .promotion_deferred
                .compare_exchange(seq, 0, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                *self.master_addr.write() = was.0;
                *self.role.write() = was.1;
                self.rewrite_once_promoted.lock().take();
            }
            return Err(format!(
                "the promotion waits for a full sync or a save, and the thread that completes \
                 it could not be started: {e}"
            ));
        }
        // The replication session stops at its next look at the epoch: the
        // node reports itself a master, and applies nothing more of the old
        // master's stream, nor a full sync that has not reached
        // `dataset_commit` yet. One that holds it finishes, and the thread
        // completes the promotion after it. Moved here without
        // `dataset_commit`, which its holder keeps until that cut is done;
        // the thread moves it again with it held. Only from where it stood
        // above: if the thread, or an epoch change of another thread, has
        // moved it since, that already stopped the session.
        let _ = self.repl_generation.compare_exchange(
            generation,
            generation + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        Ok(())
    }

    /// The thread of [`Self::defer_promotion`]: once `dataset_commit` and
    /// the applier's lock are let go of, the promotion `seq`, unless an
    /// epoch change or `become_slave` has superseded it meanwhile.
    fn complete_deferred_promotion(&self, seq: u64) {
        let commit = self.dataset_commit.lock();
        {
            let _promotion = self.promotion.lock();
            if self.promotion_deferred.load(Ordering::SeqCst) != seq {
                return;
            }
            // The full sync it waited for dropped the dataset and did not
            // load the master's in its place: the node holds part of the
            // master's data, or none. Not made a master on it, whose
            // replicas would take that dataset: it reports itself what it
            // is, a replica refusing writes, and a failover picks another.
            if self.dataset_replacing.load(Ordering::SeqCst) {
                self.promotion_deferred.store(0, Ordering::SeqCst);
                self.rewrite_once_promoted.lock().take();
                let (master, role) = self.deferred_from.lock().clone();
                log_error!(
                    "Replication: The promotion asked for in a transaction is not completed: \
                     the full sync it waited for dropped this node's dataset and did not load \
                     the master's, so the node holds part of the master's data or none of it. \
                     It stays a replica{} and refuses writes; point it at a master (REPLICAOF \
                     host port) to load a whole dataset",
                    master
                        .as_ref()
                        .map(|(host, port)| format!(" of {host}:{port}"))
                        .unwrap_or_default()
                );
                *self.master_addr.write() = master;
                *self.role.write() = role;
                return;
            }
        }
        self.repl_generation.fetch_add(1, Ordering::AcqRel);
        let followed = self.slave_mode.load(Ordering::Acquire).then(|| {
            let _applying = self.apply_lock.lock();
            self.resync_point.lock().clone()
        });
        self.promote(commit, followed);
        log_info!("Replication: Promotion completed");
        // A `CONFIG REWRITE` made meanwhile kept `replicaof`: made again
        // now, without it.
        let rewrite = self.rewrite_once_promoted.lock().take();
        if let Some(RewriteOnce(rewrite)) = rewrite {
            rewrite();
        }
    }

    /// The master `CONFIG REWRITE` names in `replicaof`: the one this node
    /// follows, or while a promotion waits for its thread, the one it
    /// followed before it, so that a node restarted before the promotion
    /// completes starts as the replica it still is.
    pub fn master_for_config(&self) -> Option<(String, u16)> {
        let _promotion = self.promotion.lock();
        if self.promotion_deferred.load(Ordering::SeqCst) != 0 {
            return self.deferred_from.lock().0.clone();
        }
        self.master_addr().filter(|_| self.is_slave())
    }

    /// `rewrite`, the config file as it is to be once the promotion that
    /// waits for its thread completes: made by that thread then, or now if
    /// it has completed already. Dropped if it is superseded or not
    /// completed.
    pub fn rewrite_once_promoted(&self, rewrite: Box<dyn FnOnce() + Send>) {
        {
            let _promotion = self.promotion.lock();
            if self.promotion_deferred.load(Ordering::SeqCst) != 0 {
                *self.rewrite_once_promoted.lock() = Some(RewriteOnce(rewrite));
                return;
            }
        }
        if !self.is_slave() {
            rewrite();
        }
    }

    /// The promotion, `dataset_commit` held (`_commit`, until it is done)
    /// and the epoch already moved on: `followed` is where this node stood
    /// in the stream it followed, if it was a replica.
    fn promote(
        &self,
        _commit: parking_lot::MutexGuard<'_, ()>,
        followed: Option<Option<ResyncPoint>>,
    ) {
        // The old master's imports this node knew of are this one's to
        // settle now (#741); and its replicas, the moment one can attach,
        // are to be told of them. At every promotion, with a resync point
        // or not: the markers its hub has kept must be this node's own.
        self.slot_imports_event(SlotImportsEvent::Promoted);
        // With compaction rules kept as 1.1 kept them in its dataset
        // (`snapshot::links_undecided`), no write of a client comes before
        // the links. The rules are read first, while it is a replica still
        // and refuses them; then writes are held from here until it has
        // linked them, below. Taken with the applier's lock let go: the
        // applier enters the gate with that lock held.
        let linker = crate::snapshot::links_undecided()
            .then(|| self.compaction_linker.get())
            .flatten();
        // Inside a write of its own (`EXEC`), writes cannot be held here:
        // the node stays a replica to writes, and a thread of its own ends
        // the promotion with writes held, once this write is over.
        let pending = linker.is_some() && crate::write_gate::held_by_this_thread();
        let candidates = linker
            .filter(|_| !pending)
            .map(CompactionLinker::candidates);
        let _cut = if candidates.is_some() {
            crate::write_gate::cut()
        } else {
            None
        };
        // Its new stream starts where it had read the old one to, and keeps
        // the old one's id as its second: the old master's other replicas
        // ask to be continued under that id, from where each of them is,
        // and get what they missed from the backlog this node kept as a
        // replica. As Redis's `shiftReplicationId`.
        //
        // Set up while the node still refuses writes, before `slave_mode`
        // changes below: the first write a client makes finds the offset,
        // the backlog and the hub ready for it. One accepted before them
        // is in this node's dataset and not in its stream, and a replica
        // continued later is not sent it, and counts itself in step.
        if let Some(Some(point)) = &followed {
            self.repl_offset.store(point.offset, Ordering::Relaxed);
            *self.repl_id2.write() = Some((point.repl_id.clone(), point.offset + 1));
            self.backlog_active.store(true, Ordering::Relaxed);
            // A test lets the hub's timer run here.
            crate::aof::failpoint("promotion-stream");
            if let Some(hub) = self.hub.get().and_then(|w| w.upgrade()) {
                let _ = hub.send(HubMsg::Resume {
                    offset: point.offset,
                });
            }
        }
        let seq = {
            let _promotion = self.promotion.lock();
            self.promotion_pending.store(pending, Ordering::SeqCst);
            self.promotion_deferred.store(0, Ordering::SeqCst);
            if !pending {
                self.slave_mode.store(false, Ordering::Release);
                stale::note_role(false);
            }
            self.promotion_seq.fetch_add(1, Ordering::SeqCst) + 1
        };
        // A test writes to the node here, the moment it takes writes.
        crate::aof::failpoint("promotion-takes-writes");
        *self.master_addr.write() = None;
        *self.role.write() = "master".into();
        // A master has no upstream link. Leaving these set would have a later
        // demotion briefly report the previous master's link state.
        self.slave_link_up.store(false, Ordering::Release);
        self.slave_link_state
            .store(LinkState::Connect as u8, Ordering::Release);
        self.slave_sync_in_progress.store(false, Ordering::Release);
        self.master_link_down_since_ms.store(0, Ordering::Relaxed);
        // As a replica again, it is in step with its next master only once
        // it has streamed from it.
        self.in_step_ms.store(0, Ordering::Relaxed);
        self.full_sync_unfinished.store(false, Ordering::SeqCst);
        *self.last_sync_refusal.write() = None;
        // A master's dataset is its own from here on.
        self.set_resync_point(None);
        self.set_stream_origin(None);
        if let Some(Some(point)) = followed {
            log_info!(
                "Replication: Promoted; the stream {} goes on as {} from offset {} — its replicas \
                 can be continued",
                point.repl_id,
                self.repl_id(),
                point.offset
            );
        }
        // Its links go into its own stream and AOF, after where the old
        // stream ends, as `TS.CREATERULE`s.
        if let (Some(linker), Some(candidates)) = (linker, candidates) {
            linker.link(self, candidates);
        } else if pending {
            self.link_on_own_thread(Some(seq));
        }
    }

    /// Replica side: record what was just read of the master's stream and
    /// applied, ending at `end`, in this node's own backlog, so that if it is
    /// promoted the master's other replicas can be continued from it.
    pub fn record_received(&self, bytes: Vec<u8>, end: u64) {
        if bytes.is_empty() {
            return;
        }
        if let Some(hub) = self.hub.get().and_then(|w| w.upgrade()) {
            let _ = hub.send(HubMsg::Received { bytes, end });
        }
    }

    /// Whether a replica asking to continue `repl_id` from `offset` (the
    /// first byte it wants) followed this node's stream: under its own id,
    /// or under the one it followed before it was promoted, up to where it
    /// had read it.
    pub fn continues_stream(&self, repl_id: &str, offset: u64) -> bool {
        repl_id == self.repl_id()
            || self
                .repl_id2
                .read()
                .as_ref()
                .is_some_and(|(id, until)| id == repl_id && offset <= *until)
    }

    #[inline]
    pub fn become_slave(&self) {
        // A master's dataset is its own write stream up to where that stream
        // stands, read where no write is half-way. Kept as where this node
        // stands, a master that continues the stream — its replica, promoted
        // in a failover — continues this node from there instead of sending
        // it everything (as Redis keeps a demoted master's stream as its
        // cached master). Only while the stream counted every write
        // (`feeds_hub`); a write of this node's own after it clears it
        // (`note_local_write`). The new master continues it only if it read
        // exactly this far: a byte more here, and it sends the dataset.
        //
        // A promotion left pending (`promotion_pending`) counts as a master
        // here: its stream is its own from the promotion on, and its thread
        // may be about to end it. Both read under `promotion`, which that
        // thread holds as it ends the promotion.
        let was_master = {
            let _promotion = self.promotion.lock();
            !self.slave_mode.load(Ordering::Acquire)
                || self.promotion_pending.load(Ordering::SeqCst)
        };
        let _cut = if was_master {
            crate::write_gate::cut()
        } else {
            None
        };
        // A promotion left pending is not ended: the node is a replica. Its
        // thread, holding writes after this, finds nothing pending and
        // neither links nor changes the role; holding them before, it ended
        // the promotion and linked, and the node is demoted as a master.
        {
            let _promotion = self.promotion.lock();
            self.promotion_pending.store(false, Ordering::SeqCst);
            self.promotion_deferred.store(0, Ordering::SeqCst);
            self.rewrite_once_promoted.lock().take();
        }
        if was_master && self.feeds_hub() {
            let offset = self.repl_offset.load(Ordering::Relaxed);
            if offset > 0 {
                let db = match self.repl_stream_last_db.load(Ordering::Relaxed) {
                    u64::MAX => 0,
                    db => db as usize,
                };
                let repl_id = self.repl_id();
                log_info!(
                    "Replication: This node's dataset is offset {offset} of its own stream \
                     {repl_id}: a master that continues that stream can continue this node"
                );
                self.set_resync_point(Some(ResyncPoint {
                    repl_id,
                    offset,
                    db,
                }));
            }
        }
        self.slave_mode.store(true, Ordering::Release);
        stale::note_role(true);
        // Unknown until this replica's handshake reads its master's INFO.
        self.master_keeps_vset_quant.store(false, Ordering::Relaxed);
        *self.role.write() = "slave".into();
        // A `WAIT` waiting on this master's replicas ends now (see
        // `wait_for_replicas`).
        self.replicas_changed.notify_waiters();
        // Its own replicas would get nothing from here on: a replica does
        // not pass its master's stream on.
        if let Some(hub) = self.hub.get().and_then(|w| w.upgrade()) {
            let _ = hub.send(HubMsg::DropReplicas);
        }
        *self.repl_id2.write() = None;
        // The stream this node wrote as a master ends here. Were it promoted
        // again later under the same id, a replica that had followed the old
        // stream could be continued from an offset in another one.
        *self.repl_id.write() = generate_repl_id();
        // So does what its startup fingerprint describes: the dataset at
        // offset 0 of a stream this node kept writing. As a replica it may
        // be sent another dataset, or another master's stream in another
        // numbering; promoted again, it has no offset 0 that fingerprint is
        // the dataset of, and a replica holding that old dataset must not be
        // continued from there. See `digest_offer`.
        *self.startup_digest.lock() = None;
    }

    /// The stream stops here: from now on this master's writes are not sent
    /// to the hub, and without the AOF not counted either, so that the
    /// offset stands still while the dataset goes on. No position in the
    /// stream so far may be continued after that, not even one at the offset
    /// the next full sync starts from: a new id, no second one, and no
    /// fingerprint of the dataset at offset 0, as Redis takes a new
    /// replication id when it frees its backlog. A replica that comes back
    /// is sent the dataset.
    ///
    /// And the offset takes one step, which no byte of a stream stands for:
    /// a replica that syncs from here on is ahead of every one that was
    /// away since before, for an election that compares their offsets. The
    /// backlog, empty now, starts at the offset of the next full sync.
    ///
    /// Called inside the write gate, with no replica attached.
    fn stop_feeding(&self) {
        self.repl_offset.fetch_add(1, Ordering::Relaxed);
        *self.repl_id2.write() = None;
        *self.repl_id.write() = generate_repl_id();
        *self.startup_digest.lock() = None;
        self.backlog_active.store(false, Ordering::Release);
    }

    /// This node's replication id, as a master.
    pub fn repl_id(&self) -> String {
        self.repl_id.read().clone()
    }

    /// Fingerprint the dataset as this master starts (see `digest`), and
    /// keep the stream from its first byte, so that a replica whose dataset
    /// has the same fingerprint can be continued from there. Call before any
    /// client is served.
    pub fn fingerprint_at_start(&self, store: &crate::store::Store, hub_tx: &HubTx) {
        let started = std::time::Instant::now();
        let digest = digest::dataset_digest(store, digest::AT_START);
        let why_none = digest.as_ref().err().map(ToString::to_string);
        *self.startup_digest.lock() = digest.ok();
        self.resume_as_master(self.repl_id(), 0, hub_tx);
        if let Some(why) = why_none {
            log_info!(
                "Replication: the dataset has no fingerprint: {why} — a replica is sent the \
                 dataset, whatever it holds"
            );
            return;
        }
        log_info!(
            "Replication: dataset fingerprinted in {} ms — a replica that holds the same \
             data will be continued rather than sent it",
            started.elapsed().as_millis()
        );
    }

    /// Why this node takes no replica now, whoever asks (`PSYNC`, `SYNC`):
    /// it is a replica itself (#144), or a cluster master that has just
    /// started and does not know yet whether another node has taken its slots
    /// over (`ClusterState::checking_its_slots`). Its dataset may be older
    /// than what the replica holds or can get from the new owner; the replica
    /// asks again a second later. A master back without its dataset answers in
    /// its own words ([`Self::psync_offer`]).
    pub fn takes_no_replica(&self, cluster: &crate::cluster::ClusterState) -> Option<&'static str> {
        if self.is_slave() {
            Some(NOT_A_MASTER)
        } else if cluster.checking_its_slots() && !cluster.lost_dataset() {
            Some(SLOTS_NOT_CHECKED)
        } else {
            None
        }
    }

    /// What to answer a replica's `PSYNC` with, if not the sync itself.
    ///
    /// A cluster master that came back without its dataset (see
    /// `ClusterState::check_dataset_at_start`) first tells a replica that
    /// takes the word (`REPLCONF capa lost-data`) so: `+LOSTDATA <node id>`.
    /// A replica that holds the dataset takes over instead of syncing; one
    /// that holds nothing asks again, and once every replica of this master
    /// has said that, this master serves what it has and the sync goes
    /// ahead. A replica that does not take the word is offered the sync as
    /// before: its own guard refuses an empty master.
    ///
    /// Otherwise the fingerprint offer, [`Self::digest_offer`].
    pub fn psync_offer(
        &self,
        cluster: &crate::cluster::ClusterState,
        registry: &crate::client_registry::ClientRegistry,
        client_id: u64,
        cmd: &[&[u8]],
        store: &crate::store::Store,
    ) -> Option<Vec<u8>> {
        if let Some(refusal) = self.vset_quant_refusal(registry, client_id, cmd, store) {
            return Some(refusal);
        }
        if cluster.lost_dataset() && !self.is_slave() {
            let (mut stage, mut addr, mut port) = (0u8, String::new(), 0u16);
            registry.update(client_id, |info| {
                stage = info.replica_lost_data;
                if stage == 1 {
                    info.replica_lost_data = 2;
                }
                addr = info.addr.clone();
                port = info.replica_listening_port;
            });
            match stage {
                1 => {
                    let (ip, source_port) = replica_client::peer_ip_port(&addr);
                    let port = if port != 0 { port } else { source_port };
                    cluster.note_lost_dataset_offer(&ip, port);
                    log_warn!("Replication: Told replica {addr} that this master lost its dataset");
                    return Some(
                        format!(
                            "+LOSTDATA {}\r\n",
                            crate::cluster::node_id_str(&cluster.myself())
                        )
                        .into_bytes(),
                    );
                }
                2 => {
                    let (ip, source_port) = replica_client::peer_ip_port(&addr);
                    let port = if port != 0 { port } else { source_port };
                    if !cluster.replica_has_nothing(&ip, port) {
                        return Some(
                            b"-LOSTDATA this master lost its dataset and waits for its other \
                              replicas\r\n"
                                .to_vec(),
                        );
                    }
                }
                _ => {}
            }
        }
        self.digest_offer(registry, client_id, cmd)
    }

    /// 1.2 replicas refuse Q8/BIN snapshots and retry forever; tell them why instead.
    fn vset_quant_refusal(
        &self,
        registry: &crate::client_registry::ClientRegistry,
        client_id: u64,
        cmd: &[&[u8]],
        store: &crate::store::Store,
    ) -> Option<Vec<u8>> {
        if self.is_slave() {
            return None;
        }
        let mut reads = None;
        registry.update(client_id, |info| reads = info.replica_vset_quant);
        if reads != Some(false) {
            return None;
        }
        let dropped = self.vset_quant_dropped_until.load(Ordering::Relaxed);
        let continued = PsyncRequest::parse(cmd)
            .is_some_and(|p| self.continues_stream(&p.repl_id, p.offset) && p.offset > dropped);
        if continued || !crate::vector::quant::store_holds_quantized_set(store) {
            return None;
        }
        let mut addr = String::new();
        registry.update(client_id, |info| addr.clone_from(&info.addr));
        log_throttled!(
            60,
            crate::loglevel::WARN,
            "Replication: Not syncing replica {addr}: it is an older KiviDB, which cannot read \
             the Q8 or BIN vector sets this master holds. Upgrade replicas before masters"
        );
        Some(VSET_QUANT_REFUSAL.as_bytes().to_vec())
    }

    /// The answer to a `PSYNC` that cannot be continued, from a replica that
    /// takes a fingerprint: this node's stream and its dataset's fingerprint
    /// at that stream's start. Offered once per connection; the replica
    /// compares and asks again. Only by a node that has been a master since
    /// it took the fingerprint ([`Self::become_slave`] lets go of it).
    pub fn digest_offer(
        &self,
        registry: &crate::client_registry::ClientRegistry,
        client_id: u64,
        cmd: &[&[u8]],
    ) -> Option<Vec<u8>> {
        if self.is_slave() {
            return None;
        }
        let digest = (*self.startup_digest.lock())?;
        let continues = PsyncRequest::parse(cmd).is_some_and(|p| p.repl_id == self.repl_id());
        if continues {
            return None;
        }
        let mut takes = false;
        registry.update(client_id, |info| {
            takes = info.replica_takes_digest;
            info.replica_takes_digest = false;
        });
        takes.then(|| format!("+DIGEST {} {digest:016x}\r\n", self.repl_id()).into_bytes())
    }

    /// Carry on, as a master, the stream a clean shutdown left off: the
    /// dataset just loaded is exactly `repl_id`'s stream up to `offset`
    /// (see [`load_saved_master_point`]). The backlog is kept from there, so
    /// that a replica that was caught up when it was stopped cleanly too is
    /// continued instead of being sent everything again. Call before any
    /// client is served.
    pub fn resume_as_master(&self, repl_id: String, offset: u64, hub_tx: &HubTx) {
        *self.repl_id.write() = repl_id;
        self.repl_offset.store(offset, Ordering::Relaxed);
        self.backlog_active.store(true, Ordering::Relaxed);
        let _ = hub_tx.send(HubMsg::Resume { offset });
    }

    /// Carry on from a point a save left beside the dump just loaded
    /// ([`load_saved_master_point`]): the dataset is `saved_id`'s stream up
    /// to `offset`. The stream goes on under a new id from `offset`, with
    /// `saved_id` kept as the second, up to `offset`, as a promoted replica
    /// keeps the stream it followed: a replica stopped at that point (or
    /// before it, within the backlog) is continued, and one that holds more
    /// of `saved_id`'s stream than the dump does is sent the dataset. The
    /// dump and its point can be the one a later start loads again (no AOF,
    /// a restored copy), and a stream started from it under the old id
    /// would number other writes with the same offsets.
    pub fn resume_saved_stream(&self, saved_id: String, offset: u64, hub_tx: &HubTx) {
        let repl_id = generate_repl_id();
        log_info!("Replication: The stream {saved_id} goes on as {repl_id} from offset {offset}");
        *self.repl_id2.write() = Some((saved_id, offset + 1));
        self.resume_as_master(repl_id, offset, hub_tx);
    }

    /// Hot-path: one load (no [`Self::role`] lock — use [`Self::become_master`] /
    /// [`Self::become_slave`] whenever the string changes).
    ///
    /// `Acquire`, for the `Release` a promotion stores it with
    /// ([`Self::promote`]): a write that finds this node a master finds the
    /// offset, the second replication id and the backlog the promotion set
    /// before it too, on a CPU that reorders loads (ARM64) as on x86, where
    /// it is the same instruction as a relaxed load.
    #[inline]
    pub fn is_slave(&self) -> bool {
        self.slave_mode.load(Ordering::Acquire)
    }

    /// A master's stream keeps `VADD` quantization; a replica's only if its master's does.
    pub fn keeps_vset_quant(&self) -> bool {
        !hides_vset_quant_capability()
            && (!self.is_slave() || self.master_keeps_vset_quant.load(Ordering::Relaxed))
    }

    /// What ends `+FULLRESYNC` or `+CONTINUE` for a replica that announced `vset-quant`.
    pub fn vset_quant_word(&self, announced: bool) -> &'static str {
        if announced && self.keeps_vset_quant() {
            VSET_QUANT_WORD
        } else {
            ""
        }
    }

    /// Whether a replica that did (`announced`) or did not ask for them is
    /// sent [`SLOT_IMPORTS_MARKER`]s.
    pub fn sends_slot_imports_to(&self, announced: bool) -> bool {
        announced && self.sends_slot_imports.load(Ordering::Relaxed)
    }

    /// What ends `+FULLRESYNC` or `+CONTINUE` for a replica: the
    /// `vset-quant` word ([`Self::vset_quant_word`]), and the
    /// `slot-imports` one for a replica sent the markers.
    pub fn psync_words(&self, vset_quant: bool, slot_imports: bool) -> String {
        let mut words = self.vset_quant_word(vset_quant).to_string();
        if self.sends_slot_imports_to(slot_imports) {
            words.push_str(SLOT_IMPORTS_WORD);
        }
        words
    }
}

/// Left beside `dump.kdb` by a cluster node whose final save at shutdown
/// succeeded: that dump is everything the node had. A master that starts
/// without it (and without an AOF) did not stop cleanly, and its dataset may
/// be behind its replicas' — see `ClusterState::check_dataset_at_start`.
pub const CLEAN_EXIT_PATH: &str = "dump.kdb.clean";
const CLEAN_EXIT_MAGIC: &str = "kividb-clean-exit 1";

/// Whether this process leaves [`CLEAN_EXIT_PATH`]: set in cluster mode.
pub static CLEAN_EXIT_MARKER: AtomicBool = AtomicBool::new(false);

/// After a successful final save at shutdown: say so beside the dump.
pub fn note_clean_exit() {
    if !CLEAN_EXIT_MARKER.load(Ordering::Relaxed) {
        return;
    }
    if let Ok((len, hash)) = dump_fingerprint("dump.kdb") {
        let tmp = format!("{CLEAN_EXIT_PATH}.tmp");
        if std::fs::write(&tmp, format!("{CLEAN_EXIT_MAGIC}\n{len}\n{hash}\n")).is_ok() {
            let _ = std::fs::rename(&tmp, CLEAN_EXIT_PATH);
        }
    }
}

/// Whether the previous process stopped cleanly with the `dump.kdb` this
/// process loaded: `loaded` is the fingerprint of the bytes that were read
/// ([`load_dump`]), not of the file there now, which another process may
/// have replaced since (#303). The marker is removed — durably, before
/// anything is served — so that a crash later in this process is not taken
/// for a clean stop.
pub fn take_clean_exit_marker(loaded: Option<DumpFingerprint>) -> bool {
    let Ok(text) = std::fs::read_to_string(CLEAN_EXIT_PATH) else {
        return false;
    };
    let _ = std::fs::remove_file(CLEAN_EXIT_PATH);
    if let Ok(dir) = std::fs::File::open(".") {
        let _ = dir.sync_all();
    }
    let mut lines = text.lines();
    if lines.next() != Some(CLEAN_EXIT_MAGIC) {
        return false;
    }
    let len: Option<u64> = lines.next().and_then(|l| l.parse().ok());
    let hash: Option<u64> = lines.next().and_then(|l| l.parse().ok());
    matches!((len, hash, loaded), (Some(l), Some(h), Some((dl, dh))) if l == dl && h == dh)
}

/// Where a save leaves the resync point of the dataset it wrote.
pub const RESYNC_PATH: &str = "dump.kdb.repl";

/// Remove the point saved beside the dump, durably: for a master that
/// resumes from it with nothing (no AOF) to carry the dataset past it
/// on disk. See `main`.
pub fn consume_saved_point() {
    match std::fs::remove_file(RESYNC_PATH) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            log_warn!("Replication: {RESYNC_PATH} could not be removed: {e}");
            return;
        }
    }
    match std::fs::File::open(".").and_then(|dir| dir.sync_all()) {
        Ok(()) => {}
        Err(e) => {
            log_warn!("Replication: removed {RESYNC_PATH}, but syncing the directory failed: {e}")
        }
    }
}
const RESYNC_MAGIC: &str = "kividb-resync 1";
/// Magic for a master resync point written by a clean `SHUTDOWN SAVE` without
/// an AOF. Older releases only accept [`RESYNC_MAGIC`], so they ignore this
/// file on a downgrade rather than reusing it without removing it.
const RESYNC_NO_AOF_MAGIC: &str = "kividb-resync 2";

/// A dump's length, and a hash of its first and last 64 KiB: enough to tell
/// whether a dump is the one a resync point or a clean-exit marker was
/// written for.
pub type DumpFingerprint = (u64, u64);

/// A hash of the whole of the file at `path`. A dump's fingerprint is the same
/// for two that differ in the middle only, a value of the same length written over;
/// a point is gone on from only with every byte of its dump there.
fn whole_hash(path: &str) -> std::io::Result<u64> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = xxhash_rust::xxh3::Xxh3::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hasher.digest()),
            n => hasher.update(&buf[..n]),
        }
    }
}

/// How much of each end of a dump its fingerprint hashes.
const FINGERPRINT_EDGE: usize = 64 * 1024;

/// The fingerprint of a dump `len` bytes long, from its first
/// [`FINGERPRINT_EDGE`] bytes and the last ones after those, up to as many
/// again. Both [`dump_fingerprint`] and [`FingerprintReader`] end here.
fn fingerprint(len: u64, head: &[u8], tail: &[u8]) -> DumpFingerprint {
    let mut sample = Vec::with_capacity(head.len() + tail.len());
    sample.extend_from_slice(head);
    sample.extend_from_slice(tail);
    (len, xxhash_rust::xxh3::xxh3_64(&sample))
}

/// The fingerprint of the file at `path` as it is now.
fn dump_fingerprint(path: &str) -> std::io::Result<DumpFingerprint> {
    use std::io::{Read, Seek, SeekFrom};
    const EDGE: u64 = FINGERPRINT_EDGE as u64;
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut head = Vec::with_capacity(FINGERPRINT_EDGE);
    (&mut file).take(EDGE).read_to_end(&mut head)?;
    let mut tail = Vec::new();
    if len > EDGE {
        file.seek(SeekFrom::Start(len - EDGE.min(len - EDGE)))?;
        file.read_to_end(&mut tail)?;
    }
    Ok(fingerprint(len, &head, &tail))
}

/// A reader that takes the fingerprint of what is read through it.
///
/// The dump is loaded through one, so that what was loaded is what a saved
/// point is compared with. Compared with the file on disk instead, a point
/// saved for a newer dump, written by another process after this one had
/// read the older one, was taken for the point of the older (#303).
pub struct FingerprintReader<R> {
    inner: R,
    len: u64,
    head: Vec<u8>,
    /// The last bytes read after the head, at most [`FINGERPRINT_EDGE`]: a
    /// ring once full, its oldest byte at `tail_at`.
    tail: Vec<u8>,
    tail_at: usize,
}

impl<R: std::io::Read> FingerprintReader<R> {
    pub fn new(inner: R) -> Self {
        FingerprintReader {
            inner,
            len: 0,
            head: Vec::with_capacity(FINGERPRINT_EDGE),
            tail: Vec::with_capacity(FINGERPRINT_EDGE),
            tail_at: 0,
        }
    }

    fn note(&mut self, mut bytes: &[u8]) {
        self.len += bytes.len() as u64;
        if self.head.len() < FINGERPRINT_EDGE {
            let take = (FINGERPRINT_EDGE - self.head.len()).min(bytes.len());
            self.head.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
        }
        if bytes.len() >= FINGERPRINT_EDGE {
            self.tail.clear();
            self.tail
                .extend_from_slice(&bytes[bytes.len() - FINGERPRINT_EDGE..]);
            self.tail_at = 0;
            return;
        }
        if self.tail.len() < FINGERPRINT_EDGE {
            let take = (FINGERPRINT_EDGE - self.tail.len()).min(bytes.len());
            self.tail.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
        }
        while !bytes.is_empty() {
            let take = (FINGERPRINT_EDGE - self.tail_at).min(bytes.len());
            self.tail[self.tail_at..self.tail_at + take].copy_from_slice(&bytes[..take]);
            self.tail_at = (self.tail_at + take) % FINGERPRINT_EDGE;
            bytes = &bytes[take..];
        }
    }

    /// Read the rest, to the end, and give the fingerprint of everything.
    pub fn finish(mut self) -> std::io::Result<DumpFingerprint> {
        std::io::copy(&mut self, &mut std::io::sink())?;
        let (newer, older) = self.tail.split_at(self.tail_at);
        let mut tail = Vec::with_capacity(self.tail.len());
        tail.extend_from_slice(older);
        tail.extend_from_slice(newer);
        Ok(fingerprint(self.len, &self.head, &tail))
    }
}

impl<R: std::io::Read> std::io::Read for FingerprintReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.note(&buf[..n]);
        Ok(n)
    }
}

/// Load the dump at `path`, as `snapshot::load_snapshot` does, with the
/// fingerprint of the bytes that were loaded. What it names of values on disk is not
/// loaded here but before, by `snapshot::on_disk::restore_places`.
pub fn load_dump(
    path: &str,
) -> std::io::Result<(crate::snapshot::LoadedSnapshot, DumpFingerprint)> {
    // Opened again for each reading `load_snapshot_with` makes: the
    // fingerprint is of the reading that loaded it.
    let (loaded, reader) = crate::snapshot::load_snapshot_with(|| {
        let file = std::fs::File::open(path)?;
        let mut reader = std::io::BufReader::new(FingerprintReader::new(file));
        crate::snapshot::on_disk::skip_places(&mut reader)?;
        Ok(reader)
    })
    .map_err(|e| crate::snapshot::refusal_of_file(e, path))?;
    // What the buffer holds beyond what was parsed has been fingerprinted.
    let fingerprint = reader.into_inner().finish()?;
    Ok((loaded, fingerprint))
}

/// Write the dataset to disk — `dump.kdb`, and with the AOF on, the log reset
/// to an empty delta on top of it — and beside it, on a replica, the position
/// in its master's stream that the dataset corresponds to.
///
/// That position is what lets a replica that is restarted cleanly ask its
/// master to continue rather than send everything again.
pub fn save_dataset(
    store: &crate::store::Store,
    index_store: &crate::vector::IndexStore,
    repl_state: &ReplState,
) -> std::io::Result<()> {
    // No other checkpoint or save from here to the point saved beside the
    // dump below, which must be the point of this dump. Taken before the
    // applier's lock, so the applier does not wait while this waits for
    // its turn. A shutdown and a save hold their turn while they wait for
    // that lock; the applier never waits for a turn holding it.
    let turn = crate::aof::checkpoint_turn()?;
    save_dataset_with(
        &turn,
        store,
        index_store,
        repl_state,
        Some(&repl_state.apply_lock),
        false,
    )
}

/// [`save_dataset`], with the checkpoint turn held. `applier`: the applier's
/// lock, to take while the dataset is captured, or `None` when the caller
/// holds it. The applier is then between commands at the capture, and the
/// point read there is the point of the dataset captured; it goes on
/// applying, past that point, while the dataset is written. `clean_shutdown`: the
/// save is a shutdown's, after which nothing is written.
fn save_dataset_with(
    turn: &crate::aof::CheckpointTurn,
    store: &crate::store::Store,
    index_store: &crate::vector::IndexStore,
    repl_state: &ReplState,
    applier: Option<&parking_lot::Mutex<()>>,
    clean_shutdown: bool,
) -> std::io::Result<()> {
    // First, so that a save that fails half-way cannot leave an old point
    // beside a new dump.
    let _ = std::fs::remove_file(RESYNC_PATH);

    // Both read at the instant the dataset is captured, with writes held: on
    // a replica, the point of its master's stream its dataset is at; on a
    // master with its stream live, where that stream stands.
    let mut point: Option<ResyncPoint> = None;
    let mut master_point: Option<(String, u64)> = None;
    let aof_on = crate::aof::AOF_ENABLED.load(Ordering::Relaxed);
    if aof_on {
        crate::aof::checkpoint_noting(turn, store, index_store, applier, &mut || {
            if repl_state.is_slave() {
                point = repl_state.resync_point.lock().clone();
            } else if repl_state.feeds_hub() {
                master_point = Some((
                    repl_state.repl_id(),
                    repl_state.repl_offset.load(Ordering::Relaxed),
                ));
            }
        })?;
    } else {
        // One instant, as with the AOF on: the dataset is captured with
        // writes held, then written while they go on. It was copied a shard
        // at a time, so a transaction, a script or an MSET whose keys were
        // in two shards could be saved half applied (#148).
        //
        // Only a clean `SHUTDOWN SAVE` may save a master's resync point when
        // the AOF is off: a `BGSAVE` or `SAVE` may be followed by more writes
        // and a crash, and without an AOF those writes would be lost while
        // `exact_dump` would still be true on restart.
        let mut turn =
            crate::snapshot::on_disk::Turn::take(crate::tier::capture::CaptureKind::Checkpoint)?;
        let frozen = {
            // Before the cut, and only for it: see `checkpoint_noting`.
            let applying = applier.map(|lock| lock.lock());
            if applying.is_some() {
                crate::aof::failpoint("save-applying");
            }
            let cut = crate::write_gate::cut();
            if repl_state.is_slave() {
                point = repl_state.resync_point.lock().clone();
            } else if clean_shutdown && repl_state.feeds_hub() {
                master_point = Some((
                    repl_state.repl_id(),
                    repl_state.repl_offset.load(Ordering::Relaxed),
                ));
            }
            crate::snapshot::freeze_disk_at_cut(&mut turn, store, Some(index_store), cut.as_ref())
        }?;
        // With a save number of its own, as a checkpoint's: put in place
        // without one, the dump kept the number of the log beside it, and a
        // start with the AOF on replayed that log over it (#354).
        let generation = crate::aof::next_generation();
        crate::aof::write_and_install(frozen, generation, true)?;
        // The open log no longer goes on from it (#350); none on disk goes
        // with it (#354).
        crate::aof::dump_saved_without_log();
        // As the writer this replaced said it: operators and tests look for it.
        let shown = std::env::current_dir()
            .map(|dir| dir.join("dump.kdb"))
            .unwrap_or_else(|_| "dump.kdb".into());
        log_info!(
            "Snapshot saved  → {} ({} databases)",
            shown.display(),
            store.len()
        );
    }

    // Best effort: without the file, the next start does a full resync.
    let saved = match (point, master_point) {
        (Some(point), _) => Some((
            RESYNC_MAGIC,
            point.repl_id,
            point.offset,
            point.db,
            "replica",
        )),
        (None, Some((repl_id, offset))) if offset > 0 => Some((
            if aof_on {
                RESYNC_MAGIC
            } else {
                RESYNC_NO_AOF_MAGIC
            },
            repl_id,
            offset,
            0,
            "master",
        )),
        _ => None,
    };
    if let Some((magic, repl_id, offset, db, role)) = saved
        && let Ok((len, hash)) = dump_fingerprint("dump.kdb")
        && let Ok(whole) = whole_hash("dump.kdb")
    {
        // Older releases read the first seven lines.
        let text = format!("{magic}\n{repl_id}\n{offset}\n{db}\n{len}\n{hash}\n{role}\n{whole}\n");
        let tmp = format!("{RESYNC_PATH}.tmp");
        let write_ok = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&tmp, RESYNC_PATH)?;
            if magic == RESYNC_NO_AOF_MAGIC {
                std::fs::File::open(".")?.sync_all()?;
            }
            Ok(())
        })();
        if write_ok.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    crate::stats::RDB_SAVES.fetch_add(1, Ordering::Relaxed);
    crate::stats::record_save();
    Ok(())
}

/// How far a replica's AOF is known to hold a stream (`ReplState::aof_holds`).
#[derive(Debug, Clone)]
pub struct AofHolds {
    /// The stream's replication id.
    pub repl_id: String,
    /// The offset up to which the AOF holds the stream's records.
    pub offset: u64,
    /// Whether they were synced to disk (`appendfsync always`), not only
    /// written to the file.
    pub synced: bool,
}

/// The resync point saved beside `dump.kdb`, if it was saved for the dump
/// this process loaded, `loaded` being that dump's fingerprint
/// ([`load_dump`]). The caller must also know that the dataset in memory is
/// that dump and nothing more — see `aof::LocalRecovery::exact_dump`.
pub fn load_saved_resync_point(loaded: DumpFingerprint) -> Option<ResyncPoint> {
    saved_point(RESYNC_PATH, loaded, false)
}

/// The point a master saved at a clean shutdown, if it was saved for the
/// dump this process loaded: its replication id and offset. Same caveat as
/// [`load_saved_resync_point`].
pub fn load_saved_master_point(loaded: DumpFingerprint) -> Option<(String, u64)> {
    saved_point_with(RESYNC_PATH, loaded, true, true).map(|point| (point.repl_id, point.offset))
}

/// The point saved at `path` by a master (`master`) or a replica (a file
/// without the role is a replica's, from before masters saved theirs), if
/// it was saved for the dump whose fingerprint is `loaded`.
fn saved_point(path: &str, loaded: DumpFingerprint, master: bool) -> Option<ResyncPoint> {
    saved_point_with(path, loaded, master, false)
}

fn saved_point_with(
    path: &str,
    loaded: DumpFingerprint,
    master: bool,
    accept_no_aof: bool,
) -> Option<ResyncPoint> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let magic = lines.next()?;
    if magic != RESYNC_MAGIC && !(accept_no_aof && magic == RESYNC_NO_AOF_MAGIC) {
        return None;
    }
    let repl_id = lines.next()?.to_string();
    let offset: u64 = lines.next()?.parse().ok()?;
    let db: usize = lines.next()?.parse().ok()?;
    let len: u64 = lines.next()?.parse().ok()?;
    let hash: u64 = lines.next()?.parse().ok()?;
    if (lines.next() == Some("master")) != master || repl_id.len() != 40 {
        return None;
    }
    if loaded != (len, hash) {
        log_info!(
            "Replication: {path} was saved for another dump than the one loaded — \
             not continuing from it"
        );
        return None;
    }
    // Not there in a point an older release saved, which had none without an AOF.
    let whole: Option<u64> = match lines.next() {
        Some(line) => Some(line.parse().ok()?),
        None if magic == RESYNC_NO_AOF_MAGIC => return None,
        None => None,
    };
    let dump = path.strip_suffix(".repl").unwrap_or(path);
    if whole.is_some_and(|whole| !whole_hash(dump).is_ok_and(|now| now == whole)) {
        log_info!(
            "Replication: {path} was saved for a dump that differs from the one there —              not continuing from it"
        );
        return None;
    }
    Some(ResyncPoint {
        repl_id,
        offset,
        db,
    })
}

#[cfg(test)]
mod dump_fingerprint_tests {
    use super::*;
    use std::io::Read;

    /// The fingerprint taken while reading is the one taken of the file,
    /// however the reads are cut up and wherever the reader stops.
    #[test]
    fn the_fingerprint_of_what_was_read_is_the_fingerprint_of_the_file() {
        const EDGE: usize = FINGERPRINT_EDGE;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dump.kdb");
        let path = path.to_str().unwrap();
        for len in [
            0,
            1,
            1000,
            EDGE - 1,
            EDGE,
            EDGE + 1,
            2 * EDGE - 1,
            2 * EDGE,
            2 * EDGE + 1,
            5 * EDGE + 12_345,
        ] {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 7 % 251) as u8).collect();
            std::fs::write(path, &bytes).unwrap();
            let expected = dump_fingerprint(path).unwrap();
            for chunk in [1, 7, 4096, EDGE - 1, EDGE, EDGE + 3, 3 * EDGE] {
                for stop in [0, len / 3, len] {
                    let mut reader = FingerprintReader::new(&bytes[..]);
                    let mut buf = vec![0u8; chunk];
                    let mut read = 0;
                    while read < stop {
                        let want = chunk.min(stop - read);
                        let n = reader.read(&mut buf[..want]).unwrap();
                        assert!(n > 0);
                        read += n;
                    }
                    assert_eq!(
                        reader.finish().unwrap(),
                        expected,
                        "length {len}, reads of {chunk}, stopped at {stop}"
                    );
                }
            }
        }
    }

    /// A point saved for a later dump than the one loaded is not used,
    /// though it matches the dump on disk (#303).
    #[test]
    fn a_saved_point_is_used_only_for_the_dump_that_was_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let dump = dir.path().join("dump.kdb");
        let dump = dump.to_str().unwrap();
        let point = dir.path().join("dump.kdb.repl");
        let point = point.to_str().unwrap();

        std::fs::write(dump, vec![1u8; 100_000]).unwrap();
        let older = FingerprintReader::new(std::fs::File::open(dump).unwrap())
            .finish()
            .unwrap();
        // Another process saves a newer dump, and its point beside it.
        std::fs::write(dump, vec![2u8; 150_000]).unwrap();
        let (len, hash) = dump_fingerprint(dump).unwrap();
        let repl_id = "a".repeat(40);
        std::fs::write(
            point,
            format!("{RESYNC_MAGIC}\n{repl_id}\n4242\n0\n{len}\n{hash}\nmaster\n"),
        )
        .unwrap();

        assert!(saved_point(point, older, true).is_none());
        assert!(saved_point(point, (len, hash), false).is_none());
        let saved = saved_point(point, (len, hash), true).unwrap();
        assert_eq!((saved.repl_id, saved.offset), (repl_id, 4242));
    }

    #[test]
    fn no_aof_master_point_is_rejected_by_saved_point() {
        let dir = tempfile::tempdir().unwrap();
        let point = dir.path().join("dump.kdb.repl");
        let point_str = point.to_str().unwrap();
        let repl_id = "b".repeat(40);
        let dump = dir.path().join("dump.kdb");
        std::fs::write(&dump, vec![7u8; 300_000]).unwrap();
        let fp = dump_fingerprint(dump.to_str().unwrap()).unwrap();
        let whole = whole_hash(dump.to_str().unwrap()).unwrap();

        std::fs::write(
            &point,
            format!(
                "{RESYNC_NO_AOF_MAGIC}\n{repl_id}\n200\n0\n{}\n{}\nmaster\n{whole}\n",
                fp.0, fp.1
            ),
        )
        .unwrap();
        assert!(saved_point(point_str, fp, true).is_none());
        assert!(saved_point(point_str, fp, false).is_none());
        let loaded = saved_point_with(point_str, fp, true, true).unwrap();
        assert_eq!((loaded.repl_id, loaded.offset), (repl_id, 200));

        // A dump that differs in one byte in the middle, where its fingerprint does
        // not look.
        let mut other = vec![7u8; 300_000];
        other[150_000] = 8;
        std::fs::write(&dump, other).unwrap();
        assert_eq!(dump_fingerprint(dump.to_str().unwrap()).unwrap(), fp);
        assert!(saved_point_with(point_str, fp, true, true).is_none());
    }

    /// The stream before a restart is continued up to the saved offset, and not a
    /// byte further.
    #[test]
    fn a_saved_stream_is_continued_up_to_its_point() {
        let state = ReplState::new_master();
        let saved = "c".repeat(40);
        *state.repl_id2.write() = Some((saved.clone(), 501));
        assert!(state.continues_stream(&saved, 500));
        assert!(state.continues_stream(&saved, 501));
        assert!(!state.continues_stream(&saved, 502));
        assert!(!state.continues_stream(&"d".repeat(40), 1));
    }
}

/// `repl-diskless-load`: whether a replica drops its dataset before loading a
/// full sync (`true`) or keeps it until the new one is loaded (`false`).
///
/// * `disabled`, `flushdb`, `on-empty-db` — drop first. Needs memory for one
///   dataset. The payload is received whole and read through to the end
///   before anything is dropped, so a transfer that is cut off, or a payload
///   that cannot be read, costs the replica nothing.
/// * `swapdb` — keep the old dataset, serving it, until the new one has
///   loaded, and swap. Needs memory for two.
pub fn flush_before_load(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "disabled" | "flushdb" | "on-empty-db" => Some(true),
        "swapdb" => Some(false),
        _ => None,
    }
}

/// Admin / connection commands still accepted on replicas during bulk snapshot apply.
#[inline]
pub fn slave_command_allowed_during_loading(name: &str) -> bool {
    matches!(
        name,
        "AUTH"
            | "HELLO"
            | "QUIT"
            | "RESET"
            | "PING"
            | "ECHO"
            | "CLIENT"
            | "REPLCONF"
            | "PSYNC"
            | "WAIT"
            | "WAITAOF"
            | "REPLICAOF"
            | "SLAVEOF"
            | "INFO"
            | "ROLE"
            | "LASTSAVE"
            | "TIME"
            | "COMMAND"
            | "CONFIG"
            | "SLOWLOG"
            | "LATENCY"
            | "MEMORY"
            | "MODULE"
            | "CLUSTER"
            | "READONLY"
            | "READWRITE"
            | "FAILOVER"
            | "SHUTDOWN"
            | "SELECT"
            | "ASKING"
            | "SUBSCRIBE"
            | "UNSUBSCRIBE"
            | "PSUBSCRIBE"
            | "PUNSUBSCRIBE"
    )
}

/// `KIVIDB_TEST_BARE_WRITE_DELAY_MS`, never set otherwise: the first write
/// encoded with no `SELECT` of its own, to a key whose name begins with
/// `delayed:`, waits this long, in the write gate, before it is queued. A
/// test's window to send another command meanwhile (#423). Unset, a load
/// and a branch, on a write that is propagated.
fn test_delay_of_a_bare_write<A: AsRef<[u8]>>(parts: &[A]) {
    static DELAY: std::sync::OnceLock<Option<std::time::Duration>> = std::sync::OnceLock::new();
    static TAKEN: AtomicBool = AtomicBool::new(false);
    let delay = DELAY.get_or_init(|| {
        std::env::var("KIVIDB_TEST_BARE_WRITE_DELAY_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
            .map(std::time::Duration::from_millis)
    });
    if let Some(delay) = *delay
        && parts
            .get(1)
            .is_some_and(|key| key.as_ref().starts_with(b"delayed:"))
        && !TAKEN.swap(true, Ordering::Relaxed)
    {
        crate::cluster::migration::off_the_runtime(|| std::thread::sleep(delay));
    }
}

/// The refusal of a write for want of good replicas, as Redis words it.
pub const NOREPLICAS: &str = "NOREPLICAS Not enough good replicas to write.";

#[inline]
pub fn is_write_command_bytes(cmd0: &[u8]) -> bool {
    // Avoid String allocation — just uppercase the bytes and check
    let mut buf = [0u8; 32];
    if cmd0.len() > 32 {
        return false;
    }
    for (i, &b) in cmd0.iter().enumerate() {
        buf[i] = b.to_ascii_uppercase();
    }
    let name = std::str::from_utf8(&buf[..cmd0.len()]).unwrap_or("");
    is_write_command(name)
}

fn generate_repl_id() -> String {
    // 40 hex digits of randomness. A replica decides whether it can continue
    // from its master's history by comparing this ID, so two masters must not
    // share one — and the clock and the PID it used to be made from are not
    // far from shared between containers started together.
    let bytes: [u8; 20] = rand::random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ── Hub ────────────────────────────────────────────────────────────────────

/// What is queued for one replica and not yet taken by its connection's
/// forwarder. The hub adds each payload before it hands it over; the
/// forwarder takes away what it takes off the queue, a batch at a time.
#[derive(Debug, Default)]
pub struct ReplicaQueue {
    /// Bytes of the stream: `queued` in `INFO replication`, and what
    /// `repl-replica-max-backlog-bytes` and `repl-replica-sync-max-backlog-bytes`
    /// hold a replica to.
    bytes: AtomicU64,
    /// The memory those bytes take while they wait ([`ReplicaQueue::held_for`]):
    /// what is not counted against `maxmemory` for the replica.
    held: AtomicU64,
    /// Set by the hub when it lets the replica go for falling too far
    /// behind ([`ReplicaQueue::abandon`]).
    abandoned: AtomicBool,
    /// Set once the forwarder's end of the queue has been dropped, and with
    /// it everything still in the queue ([`QueueRx`]).
    receiver_gone: AtomicBool,
    /// Set once the replica has closed its side
    /// ([`ReplicaQueue::note_replica_left`]).
    replica_left: AtomicBool,
}

impl ReplicaQueue {
    /// The replica has closed its side: its full sync, if it is still being
    /// made, is for nobody.
    pub fn note_replica_left(&self) {
        self.replica_left.store(true, Ordering::Relaxed);
    }

    fn replica_left(&self) -> bool {
        self.replica_left.load(Ordering::Relaxed)
    }

    /// The memory a payload of `len` bytes takes while it is queued: its
    /// allocation, an `Arc<[u8]>` (two counts ahead of the bytes, the whole
    /// rounded up to their alignment), and its slot in the queue. The
    /// queue's blocks hold 32 slots and four words besides: those words are
    /// left out.
    ///
    /// Only the bytes used to be taken off what is counted (#542). A
    /// replica's queue is mostly small writes: a `SET` of a 100-byte value is
    /// a payload of about 140 bytes in an allocation of 160, and its slot is
    /// 16 more. With a replica gigabytes behind, the rest came to hundreds
    /// of megabytes, counted against `maxmemory`: the master evicted nearly
    /// every key for it, and then refused writes.
    #[inline]
    pub fn held_for(len: usize) -> u64 {
        let counts = 2 * std::mem::size_of::<usize>();
        let allocation = (counts + len).next_multiple_of(std::mem::align_of::<usize>());
        (allocation + std::mem::size_of::<ReplPayload>()) as u64
    }

    /// The hub queues `len` bytes. Returns the bytes queued now.
    #[inline]
    pub fn add(&self, len: usize) -> u64 {
        self.held.fetch_add(Self::held_for(len), Ordering::Relaxed);
        self.bytes
            .fetch_add(len as u64, Ordering::Relaxed)
            .saturating_add(len as u64)
    }

    /// The forwarder took payloads of `bytes` bytes off the queue, which
    /// held `held` ([`ReplicaQueue::held_for`] of each).
    #[inline]
    pub fn taken(&self, bytes: usize, held: u64) {
        self.bytes.fetch_sub(bytes as u64, Ordering::Relaxed);
        self.held.fetch_sub(held, Ordering::Relaxed);
    }

    /// Bytes of the stream queued.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// The memory they take.
    pub fn held(&self) -> u64 {
        self.held.load(Ordering::Relaxed)
    }

    /// The memory the queue holds, not counted against `maxmemory`:
    /// [`ReplicaQueue::held`], or nothing once the forwarder's end of the
    /// queue has been dropped, which freed what was in it. Read that way,
    /// a payload the hub queues as the queue is dropped is not left counted
    /// out for good.
    pub fn memory(&self) -> u64 {
        if self.receiver_gone.load(Ordering::Acquire) {
            0
        } else {
            self.held()
        }
    }

    /// The hub has let the replica go: its queue passed its limit. What is
    /// in it is not to be sent (the replica resyncs: from the backlog, which
    /// holds the same stream, or in full) but let go of, at once: its
    /// forwarder, seeing this, ends, and its end of the queue is dropped
    /// ([`QueueRx`]), and the connection with it.
    ///
    /// The forwarder used to send it all first, at the replica's pace, a
    /// gigabyte or two. The hub had forgotten the replica, so none of it
    /// was taken off what is counted against `maxmemory` any more, and the
    /// master evicted every key and refused writes until it was sent (#542).
    pub fn abandon(&self) {
        self.abandoned.store(true, Ordering::Release);
    }

    /// Whether the hub has let the replica go ([`ReplicaQueue::abandon`]).
    /// Everything the hub queued for it is then counted here.
    pub fn abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Acquire)
    }

    /// The forwarder's end of the queue has been dropped: nothing is held.
    fn receiver_dropped(&self) {
        self.receiver_gone.store(true, Ordering::Release);
        self.bytes.store(0, Ordering::Relaxed);
        self.held.store(0, Ordering::Relaxed);
    }
}

/// The forwarder's end of a replica's queue. However the connection ends
/// (the forwarder sees it was let go of, its write fails, it is aborted at
/// `repl-timeout`, the payload or the greeting could not be written and it
/// never ran), dropping this frees what is queued and tells the hub
/// ([`ReplicaQueue::memory`]). Only some of those ways used to say so, and a
/// queue let go of the others stayed counted out of `maxmemory` for good,
/// up to the queue limit each time.
pub struct QueueRx {
    rx: Option<mpsc::UnboundedReceiver<ReplPayload>>,
    queue: Arc<ReplicaQueue>,
    /// Where what the queues hold is said
    /// ([`ReplState::publish_replica_queued`]): once a batch is written, and
    /// once this is dropped ([`Self::publishing_to`]).
    state: std::sync::Weak<ReplState>,
    /// The payloads of the batch being copied ([`Self::batch`]), its room
    /// kept from one batch to the next.
    payloads: Vec<ReplPayload>,
}

/// The room [`QueueRx`] keeps for a batch's payloads, at most: a burst of
/// small payloads does not leave a large list behind.
const BATCH_PAYLOADS_KEPT: usize = 1024;

impl QueueRx {
    pub fn new(rx: mpsc::UnboundedReceiver<ReplPayload>, queue: Arc<ReplicaQueue>) -> Self {
        Self {
            rx: Some(rx),
            queue,
            state: std::sync::Weak::new(),
            payloads: Vec::new(),
        }
    }

    /// Say what the queues hold to `state` once a batch is written
    /// ([`Self::written`]) and once this is dropped.
    pub fn publishing_to(mut self, state: &Arc<ReplState>) -> Self {
        self.state = Arc::downgrade(state);
        self
    }

    fn publish(&self) {
        if let Some(state) = self.state.upgrade() {
            state.publish_replica_queued();
        }
    }

    pub async fn recv(&mut self) -> Option<ReplPayload> {
        self.rx.as_mut()?.recv().await
    }

    pub fn try_recv(&mut self) -> Result<ReplPayload, mpsc::error::TryRecvError> {
        match self.rx.as_mut() {
            Some(rx) => rx.try_recv(),
            None => Err(mpsc::error::TryRecvError::Disconnected),
        }
    }

    /// The forwarder's next batch for the replica's socket: `first`, and
    /// the payloads queued behind it up to `max` bytes, copied into one
    /// buffer of exactly their size. The buffer is part of the queue until
    /// [`Self::written`], as the payloads were: left out of what
    /// `maxmemory` is measured against, and held to the replica's limits.
    /// While it is filled, the payloads and the buffer both exist, and both
    /// are left out ([`InFlightCopy`]); the payloads are let go of before
    /// the buffer is counted with the queue alone.
    pub fn batch(&mut self, first: ReplPayload, max: usize) -> StreamBatch {
        let mut len = first.len();
        let mut payloads = std::mem::take(&mut self.payloads);
        payloads.push(first);
        let mut closed = false;
        while len < max {
            match self.try_recv() {
                Ok(payload) => {
                    len += payload.len();
                    payloads.push(payload);
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    closed = true;
                    break;
                }
            }
        }
        let held: u64 = payloads
            .iter()
            .map(|payload| ReplicaQueue::held_for(payload.len()))
            .sum();
        let copying = InFlightCopy::new(len);
        let mut buf = Vec::with_capacity(len);
        for payload in &payloads {
            buf.extend_from_slice(payload);
        }
        payloads.clear();
        if payloads.capacity() <= BATCH_PAYLOADS_KEPT {
            self.payloads = payloads;
        }
        drop(copying);
        StreamBatch { buf, held, closed }
    }

    /// A batch of `len` bytes, whose payloads held `held`
    /// ([`StreamBatch`]), has been written or given up, and freed: taken off
    /// the queue, and said at once ([`ReplState::publish_replica_queued`]).
    pub fn written(&self, len: usize, held: u64) {
        self.queue.taken(len, held);
        self.publish();
    }
}

/// What [`QueueRx::batch`] copies out of a replica's queue.
pub struct StreamBatch {
    /// The payloads' bytes, in order: as much room as that.
    pub buf: Vec<u8>,
    /// The memory the payloads took while queued
    /// ([`ReplicaQueue::held_for`] of each).
    pub held: u64,
    /// The hub's end of the queue is gone: nothing more will come.
    pub closed: bool,
}

/// A copy of part of the stream on its way to the replicas, made while
/// another copy of it is left out of what `maxmemory` is measured against:
/// left out too, from just before it is allocated until it is the only
/// copy, or is counted out with a replica's queue
/// (`memory_use::in_flight`). Counted out on the thread that makes it, back
/// in on the thread that drops it; the sum over the threads is exact.
pub struct InFlightCopy(usize);

impl InFlightCopy {
    pub fn new(bytes: usize) -> Self {
        crate::memory_use::in_flight(crate::memory_use::Queue::Hub, bytes as isize);
        InFlightCopy(bytes)
    }
}

impl Drop for InFlightCopy {
    fn drop(&mut self) {
        crate::memory_use::in_flight(crate::memory_use::Queue::Hub, -(self.0 as isize));
    }
}

impl Drop for QueueRx {
    fn drop(&mut self) {
        // The queue's contents first, then the word that they are gone,
        // said at once.
        drop(self.rx.take());
        self.queue.receiver_dropped();
        self.publish();
    }
}

/// A connected replica's write socket, registered with the hub.
pub struct ReplicaConn {
    pub addr: String,
    pub writer: OwnedWriteHalf,
}

/// Messages sent to the hub from the registration task.
// Add to HubMsg enum:
pub enum HubMsg {
    Register(ReplicaConn),
    RegisterChannel {
        addr: String,
        peer_ip: String,
        peer_port: u16,
        tx: mpsc::UnboundedSender<ReplPayload>,
        replica_id: u64,
        /// Shared with the replica's forwarder task: hub adds on enqueue,
        /// forwarder takes away what it takes off the queue. Lets the hub evict a
        /// replica whose outbound queue has grown past the configured limit instead
        /// of buffering an unbounded backlog for a replica that never catches up.
        pending_bytes: Arc<ReplicaQueue>,
        /// The offset this replica's `+FULLRESYNC` announced. Its ACKs count
        /// from here; see [`ReplicaProgress`].
        base: u64,
        /// It is sent [`SLOT_IMPORTS_MARKER`]s.
        slot_imports: bool,
    },
    Propagate(ReplPayload),
    /// Replica side: bytes of the master's stream this node has read and
    /// applied, ending at offset `end`. Kept in the backlog, not forwarded.
    Received {
        bytes: Vec<u8>,
        end: u64,
    },
    AckOffset {
        replica_id: u64,
        offset: u64,
    }, // NEW
    Deregister(u64), // NEW
    /// A replica asking to continue from `offset` instead of taking a full
    /// sync. If the backlog still holds everything after that offset, the hub
    /// queues it for the replica, registers it and answers `Ok`; otherwise
    /// the registration is handed back and a full sync follows.
    Continue {
        registration: ReplicaRegistration,
        /// The stream it asked for, looked at again by the hub: the id it
        /// was allowed by may have been given up while this was queued.
        repl_id: String,
        offset: u64,
        reply: tokio::sync::oneshot::Sender<Result<(), ReplicaRegistration>>,
    },
    /// Resolved once every message queued ahead of it has been processed.
    ///
    /// `propagate` is fire-and-forget, so a write can have returned to its
    /// client while its payload still sits in this inbox. `WAIT` sends a
    /// barrier first; when it resolves, every earlier write has been handed to
    /// the replicas and their `sent` counters are final for that write.
    Barrier(tokio::sync::oneshot::Sender<()>),
    /// Start the backlog at `offset`: see [`ReplState::resume_as_master`].
    Resume {
        offset: u64,
    },
    /// Let go of every replica: this node has become a replica itself, and
    /// does not pass its master's stream on (#144). Their connections close,
    /// and when they connect again they are told why.
    DropReplicas,
    /// The atomic slot imports this master has under way changed: `live`
    /// goes to each replica that takes [`SLOT_IMPORTS_MARKER`]s, here among
    /// the writes; `sync` is kept, for each that attaches from now on. Not
    /// in the backlog, nor counted in any offset (#741).
    SlotImports {
        live: ReplPayload,
        sync: ReplPayload,
    },
    /// This master's claim of its slots changed (it took slots over):
    /// `marker` goes to each replica that takes [`SLOT_IMPORTS_MARKER`]s,
    /// here among the writes, and is kept for each that attaches from now
    /// on, after the imports. Not in the backlog, nor counted in any offset.
    SlotClaims {
        marker: ReplPayload,
    },
    /// `marker` goes to each replica that takes [`SLOT_IMPORTS_MARKER`]s,
    /// here among the writes, and is not kept (an `ARRIVED`, see
    /// [`ReplState::send_slot_marker`]).
    SlotMarker {
        marker: ReplPayload,
    },
}

/// A replica [`ReplState::replicas_have_all_blocking`] did not find caught
/// up: its index among those it was given, whether a link was found for it
/// (`None`: not known, the wait ended before it looked), and where the links
/// to this master are attached from (`ip:port`, and the node id each gave).
#[derive(Debug, Clone)]
pub struct ReplicaBehind {
    pub index: usize,
    pub linked: Option<bool>,
    pub attached_from: Vec<String>,
}

/// A replica of this node as the cluster knows it, for
/// [`ReplState::replicas_have_all_blocking`]: its node id, and the addresses
/// a link of a replica that gives no node id may come from (the IPs the
/// cluster has for it, and the ports it may announce with
/// `REPLCONF listening-port`: its client port, plaintext or TLS, and the one
/// it announces).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaWanted {
    pub node_id: String,
    pub ips: Vec<String>,
    pub ports: Vec<u16>,
}

/// A replica link as [`links_of_replicas`] sees it: its id, the IP it is
/// attached from, the port it announced, and the node id it gave, if any.
#[derive(Debug, Clone)]
pub struct LinkSeen {
    pub id: u64,
    pub ip: String,
    pub port: u16,
    pub node_id: Option<String>,
}

/// An IP as text, the same for every way of writing it: without brackets,
/// an IPv4-mapped IPv6 address as the IPv4 one, and in canonical form. A
/// name that is not an IP, as it is, in lower case.
pub fn canonical_ip(ip: &str) -> String {
    let bare = ip
        .strip_prefix('[')
        .and_then(|i| i.strip_suffix(']'))
        .unwrap_or(ip);
    let bare = bare.split('%').next().unwrap_or(bare);
    match bare.parse::<std::net::IpAddr>() {
        Ok(addr) => addr.to_canonical().to_string(),
        Err(_) => bare.to_ascii_lowercase(),
    }
}

/// For each of `wanted`, the links of `links` that are that replica's:
///
/// - a link that gave a node id (`REPLCONF node-id`) is the replica's with
///   that id, and no other's;
/// - a link that gave none (a replica of an earlier release) is the
///   replica's whose IPs and ports it comes from, compared as
///   [`canonical_ip`] has them;
/// - and, for a replica no link was found for so, one that gave none and
///   comes from one of its ports, but not from another wanted replica's
///   address: as the cluster bus matches a replica's link when its IP is
///   not the one the cluster has (NAT, an announced address). Found by the
///   port alone, more than one link is no telling which is the replica's
///   (two replicas of an earlier release behind one NAT, on one port): it
///   counts as caught up only once every one of them is ([`LinksOf::all`]).
pub fn links_of_replicas(wanted: &[ReplicaWanted], links: &[LinkSeen]) -> Vec<LinksOf> {
    let canon: Vec<Vec<String>> = wanted
        .iter()
        .map(|w| w.ips.iter().map(|ip| canonical_ip(ip)).collect())
        .collect();
    let exact = |i: usize, l: &LinkSeen| {
        l.node_id.is_none()
            && wanted[i].ports.contains(&l.port)
            && canon[i].contains(&canonical_ip(&l.ip))
    };
    (0..wanted.len())
        .map(|i| {
            let by_id: Vec<u64> = links
                .iter()
                .filter(|l| l.node_id.as_deref() == Some(wanted[i].node_id.as_str()))
                .map(|l| l.id)
                .collect();
            if !by_id.is_empty() {
                return LinksOf {
                    ids: by_id,
                    all: false,
                };
            }
            let by_address: Vec<u64> = links.iter().filter(|l| exact(i, l)).map(|l| l.id).collect();
            if !by_address.is_empty() {
                return LinksOf {
                    ids: by_address,
                    all: false,
                };
            }
            let by_port: Vec<u64> = links
                .iter()
                .filter(|l| {
                    l.node_id.is_none()
                        && wanted[i].ports.contains(&l.port)
                        && !(0..wanted.len()).any(|j| j != i && exact(j, l))
                })
                .map(|l| l.id)
                .collect();
            LinksOf {
                all: by_port.len() > 1,
                ids: by_port,
            }
        })
        .collect()
}

/// The links [`links_of_replicas`] found for a replica, and whether it
/// counts as caught up only once all of them are (`all`; otherwise once
/// any is).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinksOf {
    pub ids: Vec<u64>,
    pub all: bool,
}

impl LinksOf {
    /// Whether the replica has caught up, by `caught_up` of each link.
    pub fn caught_up(&self, caught_up: impl Fn(u64) -> bool) -> bool {
        if self.all {
            !self.ids.is_empty() && self.ids.iter().all(|id| caught_up(*id))
        } else {
            self.ids.iter().any(|id| caught_up(*id))
        }
    }
}

/// What a cluster master that has just started answers a `PSYNC` with: see
/// [`ReplState::takes_no_replica`].
pub const SLOTS_NOT_CHECKED: &str = "LOADING this master has just started, and does not know yet \
     whether its slots are still its own";

/// What a replica answers a node that asks to replicate from it: KiviDB does
/// not chain replicas, and one that took the request would send its data
/// once and nothing after (#144).
pub const NOT_A_MASTER: &str = "ERR this server is a replica, and KiviDB does not chain replicas: \
     replicate from its master instead";

/// The most recent part of the write stream, kept by the hub so that a
/// replica which lost its connection can be sent what it missed instead of
/// the whole dataset.
///
/// Offsets are positions in the stream: after the byte at offset *n* has been
/// applied, a replica's offset is *n*. The backlog holds the bytes
/// `start()+1 ..= end`.
struct Backlog {
    buf: std::collections::VecDeque<u8>,
    /// Offset of the last byte in `buf` — the stream's offset as the hub has
    /// seen it.
    end: u64,
    /// False until the first full sync, and again after the backlog is given
    /// up: there is nothing to continue from.
    valid: bool,
}

impl Backlog {
    fn new() -> Self {
        Self {
            buf: std::collections::VecDeque::new(),
            end: 0,
            valid: false,
        }
    }

    fn start(&self) -> u64 {
        self.end - self.buf.len() as u64
    }

    /// What the ring has allocated: its capacity. The ring grows to
    /// `repl-backlog-size` and no further ([`Backlog::push`]); after the
    /// setting is lowered it keeps what it had until a push finds it holding
    /// more than twice the new size ([`Backlog::fit`]).
    fn allocated(&self) -> usize {
        self.buf.capacity()
    }

    /// A full sync was cut at `base`. If the backlog already ends there it
    /// carries on; if not — it was inactive, so writes went by unrecorded —
    /// it starts again from `base`.
    fn align(&mut self, base: u64) {
        if !self.valid || self.end != base {
            if self.valid {
                log_info!(
                    "Replication: Backlog restarted at offset {base} (it ended at {})",
                    self.end
                );
            }
            self.buf.clear();
            self.end = base;
            self.valid = true;
        }
    }

    fn push(&mut self, payload: &[u8], capacity: usize) {
        if !self.valid {
            return;
        }
        self.end += payload.len() as u64;
        let capacity = capacity.max(16 * 1024);
        if payload.len() >= capacity {
            self.buf.clear();
            crate::memory_use::set_backlog_allocated(self.buf.capacity().max(capacity));
            self.buf.extend(&payload[payload.len() - capacity..]);
            self.fit(capacity);
            crate::memory_use::set_backlog_allocated(self.buf.capacity());
            return;
        }
        let overflow = (self.buf.len() + payload.len()).saturating_sub(capacity);
        self.buf.drain(..overflow);
        // Grown by doubling while that stays within `capacity`, and then
        // to it exactly: a ring left to grow by itself doubles to twice it.
        let needed = self.buf.len() + payload.len();
        if needed > self.buf.capacity() {
            let to = (self.buf.capacity().max(4096) * 2)
                .max(needed)
                .min(capacity);
            // Left out of what `maxmemory` is measured against before it is
            // allocated, not after: a write on another thread that looks
            // meanwhile finds the larger ring left out a moment early,
            // rather than counted, and evicts nothing for it.
            crate::memory_use::set_backlog_allocated(to.max(self.buf.capacity()));
            self.buf.reserve_exact(to - self.buf.len());
        }
        self.buf.extend(payload);
        self.fit(capacity);
        crate::memory_use::set_backlog_allocated(self.buf.capacity());
    }

    /// After `repl-backlog-size` was lowered: shrink to it, on the next push,
    /// once the ring holds more than twice it.
    fn fit(&mut self, capacity: usize) {
        if self.buf.capacity() > 2 * capacity {
            self.buf.shrink_to(capacity);
        }
    }

    /// Everything after `offset`, if all of it is still here.
    fn after(&self, offset: u64) -> Option<Vec<u8>> {
        if !self.valid || offset < self.start() || offset > self.end {
            return None;
        }
        let skip = (offset - self.start()) as usize;
        Some(self.buf.iter().skip(skip).copied().collect())
    }

    fn give_up(&mut self) {
        self.buf = std::collections::VecDeque::new();
        self.valid = false;
    }

    fn report(&self, state: &ReplState) {
        state.backlog_first_offset.store(
            if self.valid { self.start() + 1 } else { 0 },
            Ordering::Relaxed,
        );
        state
            .backlog_histlen
            .store(self.buf.len() as u64, Ordering::Relaxed);
    }
}

/// The replication stream's heartbeat: an inline-safe `PING`, RESP-encoded.
const REPL_PING: &[u8] = b"*1\r\n$4\r\nPING\r\n";

/// How long the hub sleeps, with no replica attached, once it has emptied
/// its inbox of writes for the backlog (#894): what the backlog may lag the
/// writes by, and so how many it is handed at once, about 300 at 300,000
/// writes a second.
const BACKLOG_PACE: std::time::Duration = std::time::Duration::from_millis(1);

/// How many messages the hub takes in a row that way before it goes
/// through its wait once, so that its once-a-second work is not held off
/// by writes that keep coming faster than it takes them.
const BACKLOG_DRAIN: u32 = 1024;

// NEW: global replica id counter
static NEXT_REPLICA_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Whether KiviDB `version` (`kividb_version` of `INFO server`) deleted the
/// documents of `FT.DROPINDEX … DD`, and sent the command on as typed.
/// 1.1 and before kept them. 1.2.0's release candidates deleted them;
/// releases since send the deletes instead, and never `DD`, so whatever
/// this says of them is not asked. A version that cannot be read is taken
/// to have kept them: deleting what such a master kept would lose data.
pub fn dd_deleted_by(version: &str) -> bool {
    let mut numbers = version
        .split(['.', '-'])
        .map(|part| part.parse::<u32>().ok());
    match (numbers.next().flatten(), numbers.next().flatten()) {
        (Some(major), Some(minor)) => (major, minor) >= (1, 2),
        _ => false,
    }
}

/// The line of `INFO server` by which a KiviDB master says it sends a `DEL`
/// for every key it expires. Releases before it that did so are known by
/// their version ([`expiry_propagated_by`]).
pub const EXPIRY_PROPAGATED_INFO: &str = "kividb_expired_keys_propagated:1";

/// Whether a master whose `INFO server` reply is `info` sends a `DEL` (or
/// `UNLINK`) for every key it expires, so that its replicas need not
/// expire keys themselves (see `ReplState::master_propagates_expiry`).
///
/// * It says so ([`EXPIRY_PROPAGATED_INFO`]): yes.
/// * It is KiviDB (`kividb_version`) and does not say so: 1.1.3 and the
///   1.1 releases after it do; 1.1.2 and before do not, nor do 1.2.0-rc1 and
///   -rc2, which were cut before the fix reached 1.2. A version that cannot
///   be read is taken to send them, as below.
/// * It is not KiviDB (no `kividb_version`; every KiviDB release has said
///   its version there): Redis and Valkey have always sent them.
/// * It did not answer (`None`): `INFO` refused to the replication user by
///   an ACL, say. Taken to send them, as 1.1.3 replicas take every master:
///   a replica that waits for `DEL`s that never come keeps keys that read
///   as gone, using memory, while one that deletes keys by its own clock
///   under a master that also sends them can come apart from that master
///   (a write the master made to a key still alive by its clock lands on
///   a key the replica already deleted). Memory over divergence.
pub fn expiry_propagated_by(info: Option<&str>) -> bool {
    let Some(info) = info else {
        return true;
    };
    if info
        .lines()
        .any(|line| line.trim() == EXPIRY_PROPAGATED_INFO)
    {
        return true;
    }
    let Some(version) = info
        .lines()
        .find_map(|line| line.strip_prefix("kividb_version:"))
        .map(str::trim)
    else {
        return true;
    };
    let (release, pre) = match version.split_once('-') {
        Some((release, pre)) => (release, Some(pre)),
        None => (version, None),
    };
    let numbers: Option<Vec<u32>> = release.split('.').map(|n| n.parse().ok()).collect();
    match numbers.as_deref() {
        Some(&[major, minor, patch]) => match (major, minor, patch, pre) {
            // The release candidates of 1.2.0 cut before the fix.
            (1, 2, 0, Some(_)) => false,
            _ => (major, minor, patch) >= (1, 1, 3),
        },
        _ => true,
    }
}

/// What a replica that cannot read quantized sets is told (see
/// [`ReplState::vset_quant_refusal`]).
pub const VSET_QUANT_REFUSAL: &str = "-ERR this master holds Q8 or BIN vector sets, which this \
     replica's KiviDB release cannot read: upgrade the replica to KiviDB 1.3 or later\r\n";

/// Says this node's stream keeps the quantization `VADD` asks for.
pub const VSET_QUANT_INFO: &str = "kividb_vset_quantization:1";

/// The capability a replica announces, and its master's `PSYNC` reply repeats.
pub const VSET_QUANT_CAPA: &str = "vset-quant";

/// Added to a `PSYNC` reply only for replicas announcing [`VSET_QUANT_CAPA`].
const VSET_QUANT_WORD: &str = " vset-quant";

/// Whether a `+FULLRESYNC` or `+CONTINUE` line says the stream keeps the options.
pub fn psync_reply_keeps_vset_quant(reply: &str) -> bool {
    // After the id and offset: neither can be this word.
    reply
        .split_whitespace()
        .skip(1)
        .any(|word| word == VSET_QUANT_CAPA)
}

/// The capability by which a replica says it reads a compressed snapshot
/// (`snapshot::blocks`, #879): a master with `rdbcompression yes` sends it its
/// full sync compressed. One that does not say it (KiviDB 1.2 and earlier,
/// Redis) is sent the plain image, as before.
pub const KDB_BLOCKS_CAPA: &str = "kdb-blocks";

/// The capability by which a replica says it passes over empty lines before the
/// reply to its `PSYNC`: it is sent one every [`SIGN_OF_LIFE`] while its full
/// sync is made, however long that takes, and does not run into its
/// `repl-timeout`. KiviDB before 1.3.1 would take one for the reply.
pub const EMPTY_LINES_CAPA: &str = "empty-lines";

/// As often as Redis sends them.
pub const SIGN_OF_LIFE: std::time::Duration = std::time::Duration::from_secs(1);

/// The capability by which a replica asks to be told of its master's atomic
/// slot imports, and a master's `PSYNC` reply says it tells (#741).
pub const SLOT_IMPORTS_CAPA: &str = "slot-imports";

/// Added to a `PSYNC` reply only for replicas announcing [`SLOT_IMPORTS_CAPA`].
const SLOT_IMPORTS_WORD: &str = " slot-imports";

/// The command by which a master tells a replica that took
/// [`SLOT_IMPORTS_CAPA`] which atomic slot imports it has under way (#741):
///
/// `KIVIDB.IMPORTS LIVE|SYNC [<task-id> <slots> <kept>] ...`
///
/// `<slots>` is the import's slot ranges, `a-b,c-d`; `<kept>` the ranges
/// of those of its slots of which the master held keys before it began, or
/// `-` for none, or `*` while it has not looked yet (the source has been
/// asked for nothing). `LIVE` is sent in its place among the writes, when
/// the list changes; `SYNC` once to each such replica as it attaches, ahead
/// of everything else it is sent.
///
/// It is not part of the stream: never in the backlog, the AOF or a
/// snapshot, never counted in an offset, and never sent to a replica that
/// did not ask for it, such as one of an earlier release.
pub const SLOT_IMPORTS_MARKER: &[u8] = b"KIVIDB.IMPORTS";

/// Whether a `+FULLRESYNC` or `+CONTINUE` line says markers follow.
pub fn psync_reply_has_slot_imports(reply: &str) -> bool {
    reply
        .split_whitespace()
        .skip(1)
        .any(|word| word == SLOT_IMPORTS_CAPA)
}

/// Test only: `KIVIDB_TEST_NO_SLOT_IMPORTS_CAPABILITY` makes this node act
/// as one of an earlier release: as a replica it does not ask for the
/// markers, as a master it does not send them.
pub fn hides_slot_imports_capability() -> bool {
    static HIDES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HIDES.get_or_init(|| std::env::var_os("KIVIDB_TEST_NO_SLOT_IMPORTS_CAPABILITY").is_some())
}

/// Test only: `KIVIDB_TEST_NO_VSET_QUANT_CAPABILITY` acts as an older master.
pub fn hides_vset_quant_capability() -> bool {
    static HIDES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HIDES.get_or_init(|| std::env::var_os("KIVIDB_TEST_NO_VSET_QUANT_CAPABILITY").is_some())
}

/// Without the `PSYNC` word: Redis keeps options; KiviDB 1.2, or no answer, drops them.
pub fn vset_quant_kept_by(info: Option<&str>) -> bool {
    let Some(info) = info else {
        return false;
    };
    let mut kividb = false;
    for line in info.lines() {
        let line = line.trim();
        if line == VSET_QUANT_INFO {
            return true;
        }
        kividb |= line.starts_with("kividb_version:");
    }
    !kividb
}

/// The line of `INFO server` by which a KiviDB master says it sends an
/// `HDEL` (or a `DEL`) for every hash field it expires.
pub const FIELD_EXPIRY_PROPAGATED_INFO: &str = "kividb_expired_fields_propagated:1";

/// For the tests of a replica of an older master, and never set otherwise:
/// `KIVIDB_TEST_NO_FIELD_EXPIRY_CAPABILITY` keeps
/// [`FIELD_EXPIRY_PROPAGATED_INFO`] out of `INFO server`.
pub fn hides_field_expiry_capability() -> bool {
    static HIDES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HIDES.get_or_init(|| std::env::var_os("KIVIDB_TEST_NO_FIELD_EXPIRY_CAPABILITY").is_some())
}

/// Whether a master whose `INFO server` reply is `info` sends the deletion
/// of every hash field it expires (see
/// `ReplState::master_propagates_field_expiry`).
///
/// * It says so ([`FIELD_EXPIRY_PROPAGATED_INFO`]): yes.
/// * It is KiviDB and does not say so: no. Every release that sends them
///   says so; none before did.
/// * It is Redis, Valkey or KeyDB (`redis_version`, and neither
///   `kividb_version` nor `dragonfly_version`): yes. Each deletes expired
///   fields on the master alone and propagates `HDEL` (Redis 7.4+, Valkey
///   9's `propagateFieldsDeletion`, KeyDB's `propagateSubkeyExpire` for a
///   member TTL, outside active replication, which is refused anyway); a
///   release without field TTLs has no field to expire.
/// * It is Dragonfly (`dragonfly_version`): no. Its fields expire by each
///   side's clock, and it sends an `HDEL` only for a field a command found
///   expired; not one for every field.
/// * No answer (`None`), or one that is neither: no. Unlike the keys, a
///   replica that expires its own fields under a master that also sends
///   them only removes earlier what the master's `HDEL` would remove, while
///   one that waits for an `HDEL` that never comes keeps the field for ever.
pub fn field_expiry_propagated_by(info: Option<&str>) -> bool {
    let Some(info) = info else {
        return false;
    };
    // KiviDB, which says so when it sends them, or Dragonfly, which does not.
    let mut other = false;
    let mut redis = false;
    for line in info.lines() {
        let line = line.trim();
        if line == FIELD_EXPIRY_PROPAGATED_INFO {
            return true;
        }
        other |= line.starts_with("kividb_version:") || line.starts_with("dragonfly_version:");
        redis |= line.starts_with("redis_version:");
    }
    redis && !other
}

/// The master's `uptime_in_seconds` in its `INFO server` reply `info`.
pub fn uptime_in(info: &str) -> Option<u64> {
    info.lines()
        .find_map(|line| line.strip_prefix("uptime_in_seconds:"))
        .and_then(|n| n.trim().parse().ok())
}

#[cfg(test)]
mod expiry_version_tests {
    use super::{EXPIRY_PROPAGATED_INFO, expiry_propagated_by, uptime_in};

    fn kividb(version: &str) -> String {
        format!("# Server\r\nredis_version:8.10.0\r\nkividb_version:{version}\r\n")
    }

    #[test]
    fn masters_from_1_1_3_send_their_expired_keys_as_deletions() {
        for old in [
            "1.1.2",
            "1.1.0-rc1",
            "1.0.6",
            "0.9.0",
            "1.2.0-rc1",
            "1.2.0-rc2",
        ] {
            assert!(!expiry_propagated_by(Some(&kividb(old))), "{old}");
        }
        for new in ["1.1.3", "1.1.4", "1.2.0", "1.2.1", "1.3.0-rc1", "2.0.0"] {
            assert!(expiry_propagated_by(Some(&kividb(new))), "{new}");
        }
        // A build that says so, whatever its version.
        let says = format!("{}{EXPIRY_PROPAGATED_INFO}\r\n", kividb("1.2.0-rc2"));
        assert!(expiry_propagated_by(Some(&says)));
    }

    #[test]
    fn a_master_that_is_not_kividb_or_does_not_say_is_taken_to_send_them() {
        let redis = "# Server\r\nredis_version:8.10.0\r\nuptime_in_seconds:5\r\n";
        assert!(expiry_propagated_by(Some(redis)));
        assert!(expiry_propagated_by(None));
        assert!(expiry_propagated_by(Some(&kividb("garbage"))));
        assert_eq!(uptime_in(redis), Some(5));
        assert_eq!(uptime_in(&kividb("1.1.2")), None);
    }
}

#[cfg(test)]
mod vset_quant_version_tests {
    use super::{VSET_QUANT_INFO, psync_reply_keeps_vset_quant, vset_quant_kept_by};

    #[test]
    fn only_older_kividb_masters_drop_quantization() {
        let old = "# Server\r\nredis_version:8.10.0\r\nkividb_version:1.2.1\r\n";
        assert!(!vset_quant_kept_by(Some(old)));
        assert!(vset_quant_kept_by(Some(&format!(
            "{old}{VSET_QUANT_INFO}\r\n"
        ))));
        // Redis keeps what it is asked for.
        assert!(vset_quant_kept_by(Some(
            "# Server\r\nredis_version:8.10.3\r\n"
        )));
        // No answer: taken as an older master, which loses nothing.
        assert!(!vset_quant_kept_by(None));
    }

    #[test]
    fn the_psync_word_is_read_after_the_id() {
        let id = "a".repeat(40);
        for (reply, keeps) in [
            (format!("+FULLRESYNC {id} 1234 vset-quant"), true),
            (format!("+FULLRESYNC {id} 1234"), false),
            (format!("+CONTINUE {id} vset-quant"), true),
            (format!("+CONTINUE {id}"), false),
            ("+CONTINUE".to_string(), false),
            ("+vset-quant".to_string(), false),
        ] {
            assert_eq!(psync_reply_keeps_vset_quant(&reply), keeps, "{reply}");
        }
    }
}

#[cfg(test)]
mod field_expiry_version_tests {
    use super::{FIELD_EXPIRY_PROPAGATED_INFO, field_expiry_propagated_by};

    fn kividb(version: &str) -> String {
        format!("# Server\r\nredis_version:8.10.0\r\nkividb_version:{version}\r\n")
    }

    #[test]
    fn only_a_kividb_master_that_says_so_sends_its_expired_fields() {
        for old in ["1.2.0", "1.1.3", "1.2.0-rc2", "1.3.0", "garbage", ""] {
            assert!(!field_expiry_propagated_by(Some(&kividb(old))), "{old}");
        }
        let says = format!("{}{FIELD_EXPIRY_PROPAGATED_INFO}\r\n", kividb("1.2.0"));
        assert!(field_expiry_propagated_by(Some(&says)));
        // The key line alone says nothing of fields.
        let keys_only = format!("{}{}\r\n", kividb("1.2.0"), super::EXPIRY_PROPAGATED_INFO);
        assert!(!field_expiry_propagated_by(Some(&keys_only)));
    }

    #[test]
    fn redis_sends_them_and_no_answer_is_taken_as_not() {
        let redis = "# Server\r\nredis_version:8.10.0\r\nuptime_in_seconds:5\r\n";
        assert!(field_expiry_propagated_by(Some(redis)));
        assert!(!field_expiry_propagated_by(None));
        assert!(!field_expiry_propagated_by(Some("")));
        assert!(!field_expiry_propagated_by(Some("garbage\r\n")));
    }

    #[test]
    fn valkey_and_keydb_send_them_and_dragonfly_does_not() {
        let valkey = "# Server\r\nredis_version:7.2.4\r\nvalkey_version:9.0.7\r\n";
        assert!(field_expiry_propagated_by(Some(valkey)));
        let keydb = "# Server\r\nredis_version:6.3.4\r\n";
        assert!(field_expiry_propagated_by(Some(keydb)));
        let dragonfly = "# Server\r\nredis_version:7.4.0\r\ndragonfly_version:v1.30.0\r\n";
        assert!(!field_expiry_propagated_by(Some(dragonfly)));
    }
}

#[cfg(test)]
mod dd_version_tests {
    use super::dd_deleted_by;

    #[test]
    fn only_1_2_and_later_deleted_the_documents_of_dd() {
        for kept in ["1.1.2", "1.1.0-rc1", "1.0.6", "0.9.0", "", "garbage", "1"] {
            assert!(!dd_deleted_by(kept), "{kept}");
        }
        for deleted in ["1.2.0-rc1", "1.2.0-rc2", "1.2.0", "1.3.0", "2.0.0"] {
            assert!(dd_deleted_by(deleted), "{deleted}");
        }
    }
}

pub fn next_replica_id() -> u64 {
    NEXT_REPLICA_ID.fetch_add(1, Ordering::Relaxed)
}

/// The hub's inbox, as the rest of the server sends to it: its messages,
/// and the writes for the stream.
///
/// Each write used to be a message of its own: copied into an `Arc` of its
/// own, queued, and taken off the queue by the hub one at a time. With a
/// backlog kept, a write paid about 11% of its time for that (#894): the
/// send, the allocation and the copy, the free. Now a write is appended to
/// the open *run* of writes, one buffer under one lock. Runs are numbered as
/// they are opened, and only the write that opens one queues anything: the
/// news that run *n* is open ([`Inbox::Run`]), which tells the hub to take
/// it, and every run before it it has not taken yet. The hub takes a run as
/// one piece, which holds every write appended to it before it was taken.
///
/// The order is the queue's as before, message for message. Every other
/// message is queued under the same lock, closes the open run first, and
/// carries the number of runs opened before it ([`HubTx::send`],
/// [`Inbox::Ordered`]): the hub takes those runs before it handles the
/// message, and none opened after it (each such run's news is queued after
/// the message, since the run is opened after the lock is let go of). So a
/// write the queue had ahead of a message, before, is in a run taken ahead
/// of it now, and one it had behind is in a run taken behind it. Writes to
/// one key are appended, as they were sent, holding the key's order
/// (`write_order`), so they are in the stream in the order they took effect;
/// a write never waits for another to be sent, and a run is taken as soon as
/// the hub gets to its news or to a later message, so no write waits for a
/// later one either.
///
/// The news of a run is queued after the lock is let go of: queuing wakes
/// the hub, a system call when it is asleep, and other writers waited for
/// that under the lock, often enough to park on it (#950: about 650
/// parkings a second at 100k writes a second with a replica attached). It
/// can come after a later message then, which has taken the run already:
/// there is nothing left to take for it.
///
/// Two exceptions, each with its order kept: a write of
/// `OWN_MESSAGE_FROM` bytes or more is a message of its own, sent as any
/// other message is (`HubTx::append_large`); and a replica's
/// acknowledgement, which needs no place among the writes, is queued
/// without the lock and without closing the open run ([`HubTx::send_ack`]).
#[derive(Clone)]
pub struct HubTx {
    tx: mpsc::UnboundedSender<Inbox>,
    writes: Arc<WriteRuns>,
}

/// What goes through the hub's inbox (see [`HubTx`]).
enum Inbox {
    /// A message, which the hub handles after the first `after_runs` runs of
    /// writes, and before any other.
    Ordered { after_runs: u64, msg: HubMsg },
    /// Run `n` (counted from 0) is open: the hub takes it, and every run
    /// before it that it has not taken.
    Run(u64),
    /// A message with no place among the writes ([`HubTx::send_ack`]).
    Unordered(HubMsg),
}

/// What the hub's end of the inbox hands over, in the stream's order.
enum Delivery {
    /// A run of writes, whole.
    Run(Run),
    Msg(HubMsg),
}

/// The buffer a run of writes is copied into ([`HubTx::append`]), from the
/// moment a writer opens it until it is freed: queued, taken by the hub,
/// or kept empty to be filled again ([`WriteRuns::give_back`]). The whole
/// of its allocation, whether full or empty, is left out of what
/// `maxmemory` is measured against (`memory_use::in_flight`), as Redis
/// leaves out its replicas' output buffers: deleting keys gives none of it
/// back, and the `DEL` of an evicted key adds nothing to what is counted.
/// Counted out on the thread that allocates it, as it is allocated, and
/// back in on the thread that frees it, as it is freed; the sum over the
/// threads is exact. It is never grown (a write that does not fit opens
/// another run), so what was counted out is its capacity throughout. While
/// the hub keeps up, the open run, the one it is copying and the
/// [`SPARE_RUNS`] it keeps, of [`RUN_ROOM_MAX`] at most, are left out
/// besides the cap on what is in flight (`memory_use::HUB_ROOM_KEPT`).
struct Run(Vec<u8>);

impl Run {
    /// A run with room for `room` bytes of writes.
    fn with_room(room: usize) -> Self {
        Self::from_vec(Vec::with_capacity(room))
    }

    /// `buf` as a run: its allocation counted out from now on.
    fn from_vec(buf: Vec<u8>) -> Self {
        crate::memory_use::in_flight(crate::memory_use::Queue::Hub, buf.capacity() as isize);
        Run(buf)
    }

    /// Append `write`, for which there is room: the buffer is not moved.
    #[inline]
    fn push(&mut self, write: &[u8]) {
        debug_assert!(self.0.capacity() - self.0.len() >= write.len());
        self.0.extend_from_slice(write);
    }

    /// Empty, its room kept.
    fn clear(&mut self) {
        self.0.clear();
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        crate::memory_use::in_flight(crate::memory_use::Queue::Hub, -(self.0.capacity() as isize));
    }
}

impl std::ops::Deref for Run {
    type Target = Vec<u8>;
    fn deref(&self) -> &Vec<u8> {
        &self.0
    }
}

/// [`HubTx`] that does not keep the hub alive.
#[derive(Debug)]
pub struct WeakHubTx {
    tx: mpsc::WeakUnboundedSender<Inbox>,
    writes: std::sync::Weak<WriteRuns>,
}

/// The hub's end of the inbox: the messages, and the runs of writes they
/// refer to.
pub struct HubRx {
    rx: mpsc::UnboundedReceiver<Inbox>,
    writes: Arc<WriteRuns>,
    /// Taken off the inbox, not yet handed over: the runs a message or a
    /// run's news took, and the message.
    ready: std::collections::VecDeque<Delivery>,
}

/// Writes on their way to the hub, in runs (see [`HubTx`]).
#[derive(Default)]
struct WriteRuns {
    queue: parking_lot::Mutex<RunQueue>,
}

struct RunQueue {
    /// Not yet taken by the hub, oldest first: runs `taken` to `opened - 1`.
    runs: std::collections::VecDeque<Run>,
    /// The last of `runs` takes the next write.
    open: bool,
    /// Runs opened so far, and taken by the hub so far.
    opened: u64,
    taken: u64,
    /// Runs the hub has emptied, kept to be filled again.
    spare: Vec<Run>,
    /// The room a run is opened with: from [`RUN_ROOM_MIN`] to
    /// [`RUN_ROOM_MAX`], doubled when a run fills up before the hub takes
    /// it, halved when the hub takes one filled to less than a quarter.
    room: usize,
    /// The hub has taken a run since its clock last looked
    /// ([`WriteRuns::trim_if_idle`]).
    taken_lately: bool,
}

impl Default for RunQueue {
    fn default() -> Self {
        Self {
            runs: std::collections::VecDeque::new(),
            open: false,
            opened: 0,
            taken: 0,
            spare: Vec::new(),
            room: RUN_ROOM_MIN,
            taken_lately: false,
        }
    }
}

/// How many emptied runs are kept to be filled again.
const SPARE_RUNS: usize = 2;
// What the hub has of runs alive while it keeps up, at most (the open run,
// the one being copied, the spares), is what is left out for it besides the
// cap on what is in flight (`memory_use::HUB_ROOM_KEPT`).
const _: () = assert!((SPARE_RUNS + 2) * RUN_ROOM_MAX <= crate::memory_use::HUB_ROOM_KEPT);
/// The room a run is opened with, at least and at most. A run is never
/// grown under the lock: a write that does not fit in the open run opens
/// another (whose room is then doubled), so no write waits for a run to be
/// copied into a larger buffer, and a run holds at most its room. At most,
/// a millisecond of SETs at 2.6M a second (about 340 KB, #894) fits in
/// one; what is kept between bursts is at most `SPARE_RUNS` of these, and
/// let go of after a second in which the hub took none.
const RUN_ROOM_MIN: usize = 64 * 1024;
const RUN_ROOM_MAX: usize = 1024 * 1024;
/// A write at least this large is not copied into a run under the lock: it
/// is copied into a payload of its own before the lock is taken, and sent as
/// a message of its own ([`HubTx::send`], which closes the open run, so it
/// keeps its place). At most [`RUN_ROOM_MIN`], so that every smaller write
/// fits in a run just opened.
const OWN_MESSAGE_FROM: usize = 64 * 1024;

impl HubTx {
    /// An inbox, and its hub's end of it.
    pub fn channel() -> (HubTx, HubRx) {
        let (tx, rx) = mpsc::unbounded_channel();
        let writes = Arc::new(WriteRuns::default());
        (
            HubTx {
                tx,
                writes: Arc::clone(&writes),
            },
            HubRx {
                rx,
                writes,
                ready: std::collections::VecDeque::new(),
            },
        )
    }

    /// Queue `msg` behind every write appended before it, and ahead of
    /// every write appended after it. Queued under the lock: a run opened
    /// after it has its news queued after it.
    pub fn send(&self, msg: HubMsg) -> Result<(), mpsc::error::SendError<HubMsg>> {
        let mut queue = self.writes.queue.lock();
        queue.open = false;
        let after_runs = queue.opened;
        self.tx
            .send(Inbox::Ordered { after_runs, msg })
            .map_err(|mpsc::error::SendError(item)| match item {
                Inbox::Ordered { msg, .. } => mpsc::error::SendError(msg),
                _ => unreachable!("sent as ordered"),
            })
    }

    pub fn downgrade(&self) -> WeakHubTx {
        WeakHubTx {
            tx: self.tx.downgrade(),
            writes: Arc::downgrade(&self.writes),
        }
    }

    /// A replica's `REPLCONF ACK`, without the lock and without closing
    /// the open run: the only message that needs no place among the
    /// writes, and the most frequent (a replica acknowledges as it
    /// applies). Closing the run for each split the writes into a run per
    /// acknowledgement, each a wake-up of the hub and a write to every
    /// replica's socket of its own (#950: replica lag and `WAIT` p99 at
    /// 100k writes a second).
    ///
    /// Handed to the hub in its place among the other messages, but not
    /// among the writes: before or after writes appended before or after it.
    /// No client is told anything different for that: the hub records the
    /// offset as the replica's (`replica_acks`, `ReplicaProgress::acked`)
    /// and marks it online, a number the replica sent of the stream it has
    /// applied, which no write the hub handles before or after it changes.
    /// Whatever reads it (`WAIT`, `WAITAOF`, `min-replicas`, a failover, a
    /// shutdown) compares it with a target of its own (the hub's `sent`
    /// count for the replica, or an offset), which is not taken from it.
    /// It still comes after its replica's registration, a message queued
    /// before the replica could have acknowledged anything.
    pub fn send_ack(&self, replica_id: u64, offset: u64) -> bool {
        self.tx
            .send(Inbox::Unordered(HubMsg::AckOffset { replica_id, offset }))
            .is_ok()
    }

    /// Append a write to the stream, after the writes appended before it.
    /// False once the hub has gone.
    #[inline]
    fn append(&self, write: &[u8]) -> bool {
        if write.len() >= OWN_MESSAGE_FROM {
            return self.append_large(write);
        }
        // Not counted against `maxmemory`: the run's room is not, whether
        // full or empty (see `Run`).
        let opened = {
            let mut queue = self.writes.queue.lock();
            let fits = queue.open && {
                let run = queue.runs.back().expect("an open run");
                run.capacity() - run.len() >= write.len()
            };
            let opened = (!fits).then(|| {
                if queue.open {
                    // Filled before the hub took it: the next is opened
                    // larger.
                    queue.room = (queue.room * 2).min(RUN_ROOM_MAX);
                }
                let room = queue.room;
                let run = match queue.spare.pop() {
                    Some(run) if run.capacity() >= room => run,
                    _ => Run::with_room(room),
                };
                queue.runs.push_back(run);
                queue.open = true;
                queue.opened += 1;
                queue.opened - 1
            });
            // Never more than the run's room (`write.len()` is under
            // `OWN_MESSAGE_FROM`, at most `RUN_ROOM_MIN`): no reallocation.
            queue.runs.back_mut().expect("an open run").push(write);
            opened
        };
        // The news of a run opened, out of the lock (see `HubTx`).
        opened.is_none_or(|n| self.tx.send(Inbox::Run(n)).is_ok())
    }

    /// [`Self::append`] of a write of [`OWN_MESSAGE_FROM`] or more (a large
    /// value, a large transaction): copied into a payload of its own outside
    /// the lock, then queued as a message of its own, which closes the open
    /// run ([`Self::send`]). Copied into the run under the lock, every other
    /// writer waited for the copy (and for the run to be moved to a larger
    /// buffer), and the run then held it twice. It keeps its place: the
    /// writes appended before it are in runs taken ahead of it, those
    /// appended after it in a run opened behind it.
    #[cold]
    #[inline(never)]
    fn append_large(&self, write: &[u8]) -> bool {
        let payload: ReplPayload = Arc::from(write);
        self.send(HubMsg::Propagate(payload)).is_ok()
    }
}

impl WeakHubTx {
    pub fn upgrade(&self) -> Option<HubTx> {
        Some(HubTx {
            tx: self.tx.upgrade()?,
            writes: self.writes.upgrade()?,
        })
    }
}

impl WriteRuns {
    /// A run the hub is done with, to be filled again. Freed outside the
    /// lock when it is not kept.
    fn give_back(&self, mut run: Run) {
        if run.capacity() > RUN_ROOM_MAX {
            return;
        }
        run.clear();
        let mut queue = self.queue.lock();
        if queue.spare.len() < SPARE_RUNS && run.capacity() >= queue.room {
            queue.spare.push(run);
        }
    }

    /// The hub's clock, once a second: with no run taken since the last
    /// look, the runs kept are let go of, and runs open small again.
    fn trim_if_idle(&self) {
        let spare = {
            let mut queue = self.queue.lock();
            if std::mem::take(&mut queue.taken_lately) {
                return;
            }
            queue.room = RUN_ROOM_MIN;
            std::mem::take(&mut queue.spare)
        };
        drop(spare);
    }
}

impl HubRx {
    /// The next message, with a run of writes handed over as the
    /// [`HubMsg::Propagate`] of all of them: for an inbox read by something
    /// else than the hub (a test).
    pub fn try_recv(&mut self) -> Result<HubMsg, mpsc::error::TryRecvError> {
        self.try_next().map(Self::as_message)
    }

    /// [`Self::try_recv`], waiting for the next message.
    pub async fn recv(&mut self) -> Option<HubMsg> {
        self.next().await.map(Self::as_message)
    }

    fn as_message(delivery: Delivery) -> HubMsg {
        match delivery {
            Delivery::Run(run) => HubMsg::Propagate(Arc::from(run.as_slice())),
            Delivery::Msg(msg) => msg,
        }
    }

    /// The next run or message, in the stream's order (see [`HubTx`]).
    fn try_next(&mut self) -> Result<Delivery, mpsc::error::TryRecvError> {
        loop {
            if let Some(ready) = self.ready.pop_front() {
                return Ok(ready);
            }
            let item = self.rx.try_recv()?;
            self.unfold(item);
        }
    }

    /// [`Self::try_next`], waiting for it. Cancel-safe: what is taken off
    /// the inbox is kept in `ready` before anything is awaited again.
    async fn next(&mut self) -> Option<Delivery> {
        loop {
            if let Some(ready) = self.ready.pop_front() {
                return Some(ready);
            }
            let item = self.rx.recv().await?;
            self.unfold(item);
        }
    }

    fn unfold(&mut self, item: Inbox) {
        match item {
            Inbox::Run(n) => self.take_runs_before(n + 1),
            Inbox::Ordered { after_runs, msg } => {
                self.take_runs_before(after_runs);
                self.ready.push_back(Delivery::Msg(msg));
            }
            Inbox::Unordered(msg) => self.ready.push_back(Delivery::Msg(msg)),
        }
    }

    /// Every run numbered under `end` not taken yet, into `ready`. Each is
    /// queued already: it was opened before the news or message that asks
    /// for it was queued.
    fn take_runs_before(&mut self, end: u64) {
        let mut queue = self.writes.queue.lock();
        while queue.taken < end {
            let run = queue
                .runs
                .pop_front()
                .expect("a run is queued before its news, and before any later message");
            queue.taken += 1;
            queue.taken_lately = true;
            if run.len() < queue.room / 4 {
                queue.room = (queue.room / 2).max(RUN_ROOM_MIN);
            }
            self.ready.push_back(Delivery::Run(run));
        }
        if queue.runs.is_empty() {
            queue.open = false;
        }
    }
}

#[cfg(test)]
mod write_run_tests {
    use super::{HubMsg, HubTx};

    /// What the hub's end is handed, in order: each run as its bytes,
    /// each other message as the number a `Deregister` carries.
    #[derive(Debug, PartialEq)]
    enum Got {
        Writes(Vec<u8>),
        Message(u64),
        /// The replica id and offset of an `AckOffset`.
        Ack(u64, u64),
    }

    fn take_all(rx: &mut super::HubRx) -> Vec<Got> {
        let mut got = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            got.push(match msg {
                HubMsg::Propagate(bytes) => Got::Writes(bytes.to_vec()),
                HubMsg::Deregister(n) => Got::Message(n),
                HubMsg::AckOffset { replica_id, offset } => Got::Ack(replica_id, offset),
                _ => panic!("not sent"),
            });
        }
        got
    }

    /// A write too large to be copied into a run under its lock is handed
    /// over as a message of its own, between the writes appended before it
    /// and those appended after it.
    #[test]
    fn a_large_write_is_handed_over_between_the_writes_around_it() {
        let large = vec![b'L'; super::OWN_MESSAGE_FROM];
        let (tx, mut rx) = HubTx::channel();
        super::propagate(&tx, b"a".to_vec());
        super::propagate(&tx, b"b".to_vec());
        super::propagate(&tx, large.clone());
        super::propagate(&tx, b"c".to_vec());
        super::propagate(&tx, large.clone());
        super::propagate(&tx, large.clone());
        super::propagate(&tx, b"d".to_vec());
        assert_eq!(
            take_all(&mut rx),
            [
                Got::Writes(b"ab".to_vec()),
                Got::Writes(large.clone()),
                Got::Writes(b"c".to_vec()),
                Got::Writes(large.clone()),
                Got::Writes(large),
                Got::Writes(b"d".to_vec()),
            ]
        );
        // One under the bound goes into the run.
        let under = vec![b'u'; super::OWN_MESSAGE_FROM - 1];
        super::propagate(&tx, b"e".to_vec());
        super::propagate(&tx, under.clone());
        assert_eq!(
            take_all(&mut rx),
            [Got::Writes([&b"e"[..], &under].concat())]
        );
    }

    /// An acknowledgement does not close the open run, and is handed over
    /// in its place among the messages.
    #[test]
    fn an_ack_does_not_split_the_run() {
        let (tx, mut rx) = HubTx::channel();
        super::propagate(&tx, b"a".to_vec());
        assert!(tx.send_ack(7, 1));
        super::propagate(&tx, b"b".to_vec());
        assert!(tx.send_ack(7, 2));
        tx.send(HubMsg::Deregister(1)).unwrap();
        super::propagate(&tx, b"c".to_vec());
        assert_eq!(
            take_all(&mut rx),
            [
                Got::Writes(b"ab".to_vec()),
                Got::Ack(7, 1),
                Got::Ack(7, 2),
                Got::Message(1),
                Got::Writes(b"c".to_vec()),
            ]
        );
        // With no run open, it is simply queued.
        assert!(tx.send_ack(7, 3));
        super::propagate(&tx, b"d".to_vec());
        assert_eq!(
            take_all(&mut rx),
            [Got::Ack(7, 3), Got::Writes(b"d".to_vec())]
        );
    }

    /// The news of a run is queued after its lock is let go of, so a
    /// message sent meanwhile can be queued ahead of it: the message takes
    /// the run first, in its place, and the late news finds nothing.
    #[test]
    fn a_message_queued_before_a_runs_news_still_comes_after_the_run() {
        let (tx, mut rx) = HubTx::channel();
        {
            // A writer that has opened run 0 and appended to it, and has
            // not queued the news yet.
            let mut queue = tx.writes.queue.lock();
            queue.runs.push_back(super::Run::from_vec(b"a".to_vec()));
            queue.open = true;
            queue.opened = 1;
        }
        tx.send(HubMsg::Deregister(1)).unwrap();
        super::propagate(&tx, b"b".to_vec());
        tx.tx.send(super::Inbox::Run(0)).unwrap();
        super::propagate(&tx, b"c".to_vec());
        assert_eq!(
            take_all(&mut rx),
            [
                Got::Writes(b"a".to_vec()),
                Got::Message(1),
                Got::Writes(b"bc".to_vec()),
            ]
        );
        let queue = tx.writes.queue.lock();
        assert_eq!((queue.opened, queue.taken), (2, 2));
        assert!(queue.runs.is_empty() && !queue.open);
    }

    /// A run is never grown, so never copied, under the lock: a write that
    /// does not fit opens another run, and the next run is opened larger,
    /// up to the bound. Taken nearly empty, runs open smaller again.
    #[test]
    fn a_run_is_never_moved_to_a_larger_buffer() {
        let (tx, mut rx) = HubTx::channel();
        let write = vec![b'w'; 1000];
        let mut sent = 0;
        for _ in 0..4000 {
            let before = {
                let queue = tx.writes.queue.lock();
                queue
                    .runs
                    .back()
                    .filter(|_| queue.open)
                    .map(|run| (run.as_ptr(), run.capacity()))
            };
            super::propagate(&tx, write.clone());
            sent += write.len();
            let queue = tx.writes.queue.lock();
            let run = queue.runs.back().expect("a run");
            assert!(run.len() <= super::RUN_ROOM_MAX);
            if let Some((ptr, capacity)) = before
                && queue.runs.len() > 1
                && run.len() == write.len()
            {
                // Opened afresh: the one before was left where it was.
                let previous = &queue.runs[queue.runs.len() - 2];
                assert_eq!((previous.as_ptr(), previous.capacity()), (ptr, capacity));
            } else if let Some((ptr, capacity)) = before {
                assert_eq!((run.as_ptr(), run.capacity()), (ptr, capacity));
            }
        }
        assert_eq!(tx.writes.queue.lock().room, super::RUN_ROOM_MAX);
        let mut got = 0;
        for one in take_all(&mut rx) {
            let Got::Writes(bytes) = one else {
                panic!("only writes were sent")
            };
            assert!(bytes.len() <= super::RUN_ROOM_MAX);
            got += bytes.len();
        }
        assert_eq!(got, sent);
        // Single writes, each taken at once: the room comes down again.
        for _ in 0..10 {
            super::propagate(&tx, b"x".to_vec());
            assert_eq!(take_all(&mut rx), [Got::Writes(b"x".to_vec())]);
        }
        assert_eq!(tx.writes.queue.lock().room, super::RUN_ROOM_MIN);
    }

    /// Writes in a row are one run; a message between them ends it, and
    /// is handed over between the writes before it and those after.
    #[test]
    fn a_message_comes_between_the_writes_it_was_sent_between() {
        let (tx, mut rx) = HubTx::channel();
        super::propagate(&tx, b"a".to_vec());
        super::propagate(&tx, b"b".to_vec());
        tx.send(HubMsg::Deregister(1)).unwrap();
        tx.send(HubMsg::Deregister(2)).unwrap();
        super::propagate(&tx, b"c".to_vec());
        tx.send(HubMsg::Deregister(3)).unwrap();
        assert_eq!(
            take_all(&mut rx),
            [
                Got::Writes(b"ab".to_vec()),
                Got::Message(1),
                Got::Message(2),
                Got::Writes(b"c".to_vec()),
                Got::Message(3),
            ]
        );
        // A run taken is closed: the next write opens another.
        super::propagate(&tx, b"d".to_vec());
        super::propagate(&tx, b"e".to_vec());
        assert_eq!(take_all(&mut rx), [Got::Writes(b"de".to_vec())]);
        super::propagate(&tx, b"f".to_vec());
        assert_eq!(take_all(&mut rx), [Got::Writes(b"f".to_vec())]);
    }

    /// Threads appending writes and sending messages at once: each thread's
    /// writes and messages are handed over in the order it made them, each
    /// once. That is what keeps the stream in the order writes took effect:
    /// two writes to one key are appended one after the other, holding the
    /// key's order (`write_order`), as they were sent before.
    #[test]
    fn each_thread_is_handed_over_in_its_own_order_whatever_the_others_do() {
        const THREADS: u64 = 4;
        const EACH: u64 = 20_000;
        let (tx, mut rx) = HubTx::channel();
        let threads: Vec<_> = (0..THREADS)
            .map(|t| {
                let tx = tx.clone();
                std::thread::spawn(move || {
                    for i in 0..EACH {
                        if i.is_multiple_of(97) {
                            tx.send(HubMsg::Deregister((t << 32) | i)).unwrap();
                        } else if i.is_multiple_of(89) {
                            // Sent as a message of its own.
                            let pad = "x".repeat(super::OWN_MESSAGE_FROM);
                            super::propagate(&tx, format!("{t}:{i}:{pad};").into_bytes());
                        } else if i.is_multiple_of(31) {
                            assert!(tx.send_ack(t, i));
                        } else {
                            super::propagate(&tx, format!("{t}:{i};").into_bytes());
                        }
                    }
                })
            })
            .collect();
        // Acknowledgements have no place among the writes (`send_ack`):
        // each is handed over once, anywhere among them.
        let is_ack =
            |i: u64| !i.is_multiple_of(97) && !i.is_multiple_of(89) && i.is_multiple_of(31);
        let mut next = [0u64; THREADS as usize];
        let mut acks = [0u64; THREADS as usize];
        let seen = |next: &mut [u64; THREADS as usize], t: u64, i: u64| {
            while is_ack(next[t as usize]) {
                next[t as usize] += 1;
            }
            assert_eq!(next[t as usize], i, "thread {t} out of order");
            next[t as usize] += 1;
        };
        let mut done = false;
        while !done {
            done = threads.iter().all(|t| t.is_finished());
            for got in take_all(&mut rx) {
                match got {
                    Got::Message(n) => seen(&mut next, n >> 32, n & 0xffff_ffff),
                    Got::Ack(t, i) => {
                        assert!(is_ack(i), "thread {t}: no ack {i} was sent");
                        acks[t as usize] += 1;
                    }
                    Got::Writes(bytes) => {
                        let text = String::from_utf8(bytes).unwrap();
                        for write in text.split_terminator(';') {
                            let mut fields = write.splitn(3, ':');
                            let t = fields.next().unwrap().parse().unwrap();
                            let i = fields.next().unwrap().parse().unwrap();
                            seen(&mut next, t, i);
                        }
                    }
                }
            }
        }
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(take_all(&mut rx), [], "left over");
        for n in next.iter_mut() {
            while *n < EACH && is_ack(*n) {
                *n += 1;
            }
        }
        assert_eq!(next, [EACH; THREADS as usize]);
        let per_thread = (0..EACH).filter(|&i| is_ack(i)).count() as u64;
        assert_eq!(acks.iter().sum::<u64>(), per_thread * THREADS);
    }

    /// The memory kept for runs once they are taken is bounded, and let go
    /// of once the hub has taken none for a while.
    #[test]
    fn emptied_runs_are_kept_only_up_to_a_bound() {
        let (tx, mut rx) = HubTx::channel();
        for _ in 0..10 {
            for _ in 0..3000 {
                super::propagate(&tx, vec![0u8; 1000]);
            }
            tx.send(HubMsg::Deregister(0)).unwrap();
            super::propagate(&tx, vec![0u8; 100]);
            tx.send(HubMsg::Deregister(0)).unwrap();
        }
        // Taken by the hub, which gives them back.
        while let Ok(delivery) = rx.try_next() {
            if let super::Delivery::Run(run) = delivery {
                rx.writes.give_back(run);
            }
        }
        {
            let queue = tx.writes.queue.lock();
            assert!(queue.runs.is_empty());
            assert!(!queue.spare.is_empty());
            assert!(queue.spare.len() <= super::SPARE_RUNS);
            assert!(
                queue
                    .spare
                    .iter()
                    .all(|run| run.is_empty() && run.capacity() <= super::RUN_ROOM_MAX)
            );
        }
        // The clock's first look sees runs taken; its next sees none.
        tx.writes.trim_if_idle();
        assert!(!tx.writes.queue.lock().spare.is_empty());
        tx.writes.trim_if_idle();
        let queue = tx.writes.queue.lock();
        assert!(queue.spare.is_empty());
        assert_eq!(queue.room, super::RUN_ROOM_MIN);
    }

    /// A run's room, full or empty, is left out of what is counted from the
    /// moment a writer opens it until it is freed, on whichever thread frees
    /// it. While runs are queued, what is in flight for the hub is their
    /// whole room, a run opened for one byte included, and the writer's
    /// share of memory use is as it was. Taken by the hub, emptied and kept,
    /// they are still in flight and the hub's share is as it was; let go of,
    /// what the writer allocated the hub has freed (but for what starting a
    /// thread and queuing the news of runs take).
    #[test]
    fn a_runs_room_is_left_out_until_it_is_freed_on_any_thread() {
        use crate::memory_use::{Queue, allocated_by_this_thread, counted_by_this_thread, queued};
        // In a process of its own: other tests' hubs open and free runs at
        // the same time, and a test binary that has run many tests has no
        // counters of their own left to give its threads.
        const CHILD: &str = "KIVIDB_WRITE_RUN_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "replication::write_run_tests::a_runs_room_is_left_out_until_it_is_freed_on_any_thread",
                    "--exact",
                    "--test-threads",
                    "1",
                ])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success(), "failed in a process of its own");
            return;
        }
        const SLACK: isize = 256 << 10;
        let (tx, mut rx) = HubTx::channel();
        let write = vec![b'w'; 1000];
        let counted = counted_by_this_thread().expect("a counter of its own");
        let allocated = allocated_by_this_thread().unwrap();
        for _ in 0..3000 {
            assert!(tx.append(&write));
        }
        // A message closes the open run: one byte then opens another, all
        // but empty.
        tx.send(HubMsg::Deregister(0)).unwrap();
        assert!(tx.append(b"x"));
        let (room, last) = {
            let queue = tx.writes.queue.lock();
            let room = queue.runs.iter().map(|run| run.capacity()).sum::<usize>();
            let last = queue.runs.back().expect("a run");
            assert_eq!(last.len(), 1);
            (room, last.capacity())
        };
        assert!(room >= 3_000_000, "{room} bytes of runs");
        let in_flight = queued(Queue::Hub);
        assert!(
            in_flight >= room,
            "{in_flight} bytes in flight for the hub, with {room} bytes of runs queued, \
             {last} of them in a run holding one byte"
        );
        let room = room as isize;
        let counted_now = counted_by_this_thread().unwrap();
        assert!(
            (counted_now - counted).abs() < SLACK,
            "{counted} counted here before, {counted_now} with {room} bytes of runs queued"
        );
        let allocated_now = allocated_by_this_thread().unwrap();
        assert!(
            (allocated_now - allocated - room).abs() < SLACK,
            "{allocated} allocated here before, {allocated_now} with {room} bytes of runs"
        );
        // Taken, emptied, kept and let go of by another thread, as the hub.
        let (kept, in_flight_kept, counted_kept, counted_there, allocated_there) =
            crate::cpus::spawn(move || {
                let counted = counted_by_this_thread().expect("a counter of its own");
                let allocated = allocated_by_this_thread().unwrap();
                while let Ok(delivery) = rx.try_next() {
                    if let super::Delivery::Run(run) = delivery {
                        rx.writes.give_back(run);
                    }
                }
                let kept = {
                    let queue = rx.writes.queue.lock();
                    assert!(queue.runs.is_empty());
                    queue.spare.iter().map(|run| run.capacity()).sum::<usize>()
                };
                let in_flight_kept = queued(Queue::Hub);
                let counted_kept = counted_by_this_thread().unwrap() - counted;
                rx.writes.trim_if_idle();
                rx.writes.trim_if_idle();
                assert!(rx.writes.queue.lock().spare.is_empty());
                (
                    kept,
                    in_flight_kept,
                    counted_kept,
                    counted_by_this_thread().unwrap() - counted,
                    allocated_by_this_thread().unwrap() - allocated,
                )
            })
            .join()
            .unwrap();
        assert!(kept > 0, "no run was kept");
        assert!(
            in_flight_kept >= kept,
            "{in_flight_kept} bytes in flight for the hub with {kept} bytes of runs kept"
        );
        assert!(
            counted_kept.abs() < SLACK,
            "the hub's share moved by {counted_kept} as it took and kept the runs"
        );
        assert!(
            counted_there.abs() < SLACK,
            "the hub's share moved by {counted_there}"
        );
        assert!(
            (allocated_there + room).abs() < SLACK,
            "the hub freed {} of {room} bytes of runs",
            -allocated_there
        );
        // Nothing was freed here.
        let allocated_after = allocated_by_this_thread().unwrap();
        assert!((allocated_after - allocated_now).abs() < SLACK);
    }
}

/// Spawn the replication hub task. Returns the sender used to
/// register replicas and to propagate write commands.
///
/// `repl-replica-max-backlog-bytes` (`ReplState::replica_max_backlog_bytes`)
/// bounds how much unflushed data the hub will queue for any single replica
/// (see [`HubMsg::RegisterChannel::pending_bytes`]). A replica that can't keep
/// up — slow network, stalled disk, wedged process — gets disconnected once its
/// queue crosses this line instead of growing the master's memory without
/// bound.
///
/// A replica in a full sync has its own, larger bound,
/// `repl-replica-sync-max-backlog-bytes` (#305). Everything written while its
/// dataset is sent and loaded waits in its queue: it reads nothing of the
/// stream until it has loaded, and has it all to read then. Held to the
/// streaming limit, a large dataset under heavy writes never synced: the queue
/// passed the limit before the load was done, the replica was dropped, and the
/// sync began again, for as long as the writes lasted. The sync's bound holds
/// from the cut until the replica, having loaded the dataset and acknowledged
/// it, has drained its queue to a quarter of the streaming limit; the
/// streaming limit holds from then on. Both are read for each write, so `CONFIG SET` changes
/// them for replicas already attached. The master logs how far each
/// replica's queue went during its sync.
pub fn start_hub(state: Arc<ReplState>) -> HubTx {
    let (hub_tx, mut hub_rx) = HubTx::channel();
    let writes = Arc::clone(&hub_rx.writes);
    let _ = state.hub.set(hub_tx.downgrade());
    let _ = state.this.set(Arc::downgrade(&state));
    // For the heartbeat, which the hub sends to itself. Weak, so that the hub
    // still ends when every real sender is gone.
    let own_tx = hub_tx.downgrade();

    tokio::spawn(async move {
        // Two lists: socket-backed and channel-backed replicas
        let mut socket_replicas: Vec<ReplicaConn> = Vec::new();
        let mut channel_replicas: Vec<ChannelReplica> = Vec::new();

        // Heartbeat clock. Checked once a second rather than slept for a whole
        // period so `CONFIG SET repl-ping-replica-period` takes effect promptly.
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_ping = tokio::time::Instant::now();
        let mut backlog = Backlog::new();
        // What a replica that takes them is told of this master's slot
        // imports as it attaches (#741): the last `SYNC` form.
        let mut slot_imports_sync: Option<ReplPayload> = None;
        // And of the slots this master took over: the last `TAKEN` marker,
        // with the stream's offset where it was sent (it belongs after the
        // writes before it, and before those after it).
        // In the stream's order: the last one at or before the backlog's
        // start, and every one after it (the backlog may be continued from
        // any point in it).
        let mut slot_claims_sync: Vec<(ReplPayload, u64)> = Vec::new();
        // A replica that asks to continue from before this offset is sent the
        // dataset: a claim it would have to be sent in its place is no
        // longer kept (`prune_kept_claims`).
        let mut claims_floor: u64 = 0;
        // Queues of replicas let go of for falling too far behind, until
        // their forwarders have let go of what is in them (see
        // `ReplicaQueue::abandon`): memory still held for a replica.
        let mut leaving: Vec<Arc<ReplicaQueue>> = Vec::new();
        // When the last replica went away, while the backlog is being kept.
        let mut without_replicas: Option<tokio::time::Instant> = None;
        // The last look at the inbox, with no replica attached, found
        // something: the next empty look sleeps `BACKLOG_PACE` rather than
        // waiting to be woken (#894).
        let mut paced = false;
        // Messages taken in a row without waiting.
        let mut drained = 0u32;
        // Ticks until the compaction links are tried again, if a linking
        // thread stopped (`ReplState::retry_compaction_links`).
        let mut links_wait = 0u32;

        loop {
            // What is queued for the replicas and not yet taken by their
            // forwarders is not counted against `maxmemory`, as Redis does not
            // count its replicas' output buffers: a full sync queues every
            // write made while its payload is laid out and sent, and evicting
            // keys for it gives nothing back (#284). All of the memory it
            // takes, not only the stream's bytes (#542). Each replica is
            // queued the same writes, shared: the longest queue is what they
            // hold. Said again after every message and every second, as soon
            // as a payload is queued, and by each forwarder as soon as it has
            // written a batch (`ReplState::publish_replica_queued`).
            if !leaving.is_empty() {
                leaving.retain(|queue| queue.memory() > 0);
            }
            state.publish_hub_queues(
                channel_replicas
                    .iter()
                    .map(|r| &r.pending_bytes)
                    .chain(leaving.iter()),
            );
            // Nor is what the backlog has allocated, bounded by
            // `repl-backlog-size`.
            crate::memory_use::set_backlog_allocated(backlog.allocated());
            // With no replica attached, the writes sent here only go into the
            // backlog, and nothing waits for that. Waiting on the inbox
            // between them had every write wake this thread (an eventfd write
            // on the writer's side, a wake-up here), and on a server held to
            // a few CPUs that thread took them from the connections: after a
            // restart, which keeps the backlog for an hour, a rate limiter's
            // p99 went from 0.1 ms to 4-8 ms (#894). So the inbox is emptied
            // as it comes, and once it is empty the hub sleeps a moment
            // instead, unwoken by the writes made meanwhile. A look that
            // finds nothing waits to be woken again, so an idle server stays
            // idle. A replica attaching is seen at most a moment late; once
            // one is attached, every write is handed on at once, as before.
            // At most `BACKLOG_DRAIN` in a row: then once through the wait
            // below, where the clock's turn comes too.
            let ready = if socket_replicas.is_empty()
                && channel_replicas.is_empty()
                && drained < BACKLOG_DRAIN
            {
                match hub_rx.try_next() {
                    Ok(m) => {
                        drained += 1;
                        Some(m)
                    }
                    Err(mpsc::error::TryRecvError::Disconnected) => break,
                    Err(mpsc::error::TryRecvError::Empty) => None,
                }
            } else {
                paced = false;
                None
            };
            if ready.is_none() {
                drained = 0;
            }
            let msg = match ready {
                Some(m) => {
                    paced = true;
                    m
                }
                None => {
                    let pace = std::mem::take(&mut paced);
                    #[cfg(test)]
                    if !pace {
                        state.hub_parks.fetch_add(1, Ordering::Relaxed);
                    }
                    tokio::select! {
                    msg = hub_rx.next(), if !pace => match msg {
                        // Woken by a write: the next empty look sleeps too,
                        // or writes that come one at a time would each wake
                        // it. With a replica attached `paced` is cleared
                        // above before it is looked at.
                        Some(m) => {
                            paced = true;
                            m
                        }
                        None => break,
                    },
                    () = tokio::time::sleep(BACKLOG_PACE), if pace => {
                        #[cfg(test)]
                        state.hub_sleeps.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    _ = tick.tick() => {
                        backlog.report(&state);
                        writes.trim_if_idle();
                        state.retry_compaction_links(&mut links_wait);
                        // A queue under the soft limit now is no longer over it,
                        // though nothing was written to find that out: its clock
                        // starts again. Without this, a replica that went over,
                        // drained, and stayed idle was dropped by the first
                        // large write after, as over it ever since (#774).
                        let soft = state.replica_soft_limit_bytes.load(Ordering::Relaxed);
                        if soft != 0 {
                            for replica in channel_replicas.iter_mut().filter(|r| !r.syncing) {
                                if replica.pending_bytes.bytes() < soft {
                                    replica.soft_armed = true;
                                    replica.over_soft_since = 0;
                                }
                            }
                        }
                        // Give the backlog up once no replica has been attached
                        // for `repl-backlog-ttl`: keeping it means encoding every
                        // write for a replica that is not coming back. Not on
                        // a replica, as in Redis: it has no replicas of its
                        // own, and what it keeps is for its master's others,
                        // should it be promoted. The time counts from then.
                        if channel_replicas.is_empty() && backlog.valid && !state.is_slave() {
                            let since = *without_replicas.get_or_insert_with(tokio::time::Instant::now);
                            let ttl = state.backlog_ttl_secs.load(Ordering::Relaxed);
                            // A test ends the time to live with a file.
                            if (ttl > 0 && since.elapsed() >= std::time::Duration::from_secs(ttl))
                                || crate::aof::injected_failure_for_now("repl-backlog-ttl")
                            {
                                // As a writer in the gate, so that this cannot
                                // cross the cut of a full sync that is switching
                                // the backlog on.
                                let _gate = crate::write_gate::enter();
                                if state.connected_replicas.load(Ordering::Relaxed) == 0
                                    && !state.is_slave()
                                {
                                    state.stop_feeding();
                                    backlog.give_up();
                                    backlog.report(&state);
                                    log_info!(
                                        "Replication: No replica for {ttl}s — replication backlog released"
                                    );
                                }
                            }
                        } else {
                            without_replicas = None;
                        }
                        let period = state.repl_ping_period_secs.load(Ordering::Relaxed);
                        if period == 0
                            || channel_replicas.is_empty()
                            || last_ping.elapsed() < std::time::Duration::from_secs(period)
                        {
                            continue;
                        }
                        last_ping = tokio::time::Instant::now();
                        // A master with nothing to replicate still has to say so:
                        // an idle link and a dead one are otherwise identical from
                        // the replica's side, which is how a replica came to
                        // report `master_link_status:up` for 15 minutes after its
                        // master was powered off. The PING is ordinary stream
                        // content, so it advances the offset like any other byte.
                        //
                        // Counted inside the write gate, like a write: a full
                        // sync's cut then reads an offset that either includes
                        // this PING, with the PING already in the stream, or does
                        // not — never one without the other.
                        //
                        // And queued, not handled here and now, for the same
                        // reason: its place in the stream has to be its place in
                        // the queue, relative to a registration made at a cut.
                        //
                        // None once a shutdown has ended the stream: the offset
                        // it saves is the last byte its replicas are sent. Looked
                        // at inside the gate, which the shutdown cycles after it
                        // sets the flag, so that a PING is either wholly before
                        // the end or not sent.
                        {
                            let _gate = crate::write_gate::enter();
                            // Nor while writes are paused (a manual failover's
                            // handoff, `CLIENT PAUSE`), as in Redis: a replica
                            // promoted at the offset it was told to reach must
                            // find this node there when it follows it.
                            if state.stream_closed.load(Ordering::SeqCst)
                                || crate::pause::expiry_deferred()
                            {
                                continue;
                            }
                            state
                                .repl_offset
                                .fetch_add(REPL_PING.len() as u64, Ordering::Relaxed);
                            if let Some(tx) = own_tx.upgrade() {
                                let _ = tx.send(HubMsg::Propagate(Arc::from(REPL_PING)));
                            }
                        }
                        continue;
                    }
                    }
                }
            };
            // The payload a run is copied into, left out of what `maxmemory`
            // is measured against until its replicas' queues count it out.
            let mut copy_in_flight: Option<InFlightCopy> = None;
            // A run of writes (see `HubTx`): into the backlog at once with no
            // replica attached, without the copy a payload to share is.
            let msg = match msg {
                Delivery::Run(run) => {
                    if socket_replicas.is_empty() && channel_replicas.is_empty() {
                        backlog.push(&run, state.backlog_size.load(Ordering::Relaxed) as usize);
                        writes.give_back(run);
                        continue;
                    }
                    // Left out from before it is made, as the run is.
                    copy_in_flight =
                        Some(InFlightCopy::new(ReplicaQueue::held_for(run.len()) as usize));
                    let payload: ReplPayload = Arc::from(run.as_slice());
                    writes.give_back(run);
                    HubMsg::Propagate(payload)
                }
                Delivery::Msg(msg) => msg,
            };
            match msg {
                HubMsg::AckOffset { replica_id, offset } => {
                    // Only for a replica the hub still has. A replica let go
                    // of for its queue limit can still have an ACK on the
                    // way: inserted, it brought back the row `forget_replica`
                    // had taken away, without the count, and its
                    // connection's `Deregister` took the count down a second
                    // time: `connected_slaves` went one lower at every such
                    // drop (#542).
                    if let Some(acked) = state.replica_acks.lock().get_mut(&replica_id) {
                        *acked = offset;
                    }
                    if let Some(p) = state.replica_progress.lock().get(&replica_id) {
                        p.acked.store(offset, Ordering::Relaxed);
                        p.last_ack_ms.store(unix_ms(), Ordering::Relaxed);
                        // A replica acknowledges only once it has the dataset
                        // loaded: this is what "online" means.
                        p.set_state(ReplicaState::Online);
                    }
                    state.replicas_changed.notify_waiters();
                }

                HubMsg::Continue {
                    registration,
                    repl_id,
                    offset,
                    reply,
                } => match backlog.after(offset) {
                    Some(_) if !state.continues_stream(&repl_id, offset + 1) => {
                        state.sync_partial_err.fetch_add(1, Ordering::Relaxed);
                        let _ = reply.send(Err(registration));
                    }
                    // What follows a replica's position begins a command. If
                    // it does not, the position is not one in this backlog's
                    // numbering, and a replica sent it would read nothing of
                    // it, ever.
                    // A claim it would be sent in its place is no longer
                    // kept (`prune_kept_claims`): the dataset instead.
                    Some(_) if registration.slot_imports && offset < claims_floor => {
                        log_info!(
                            "Replication: Partial resync not possible for {}: offset {offset} \
                             is before the oldest claim of slots this master keeps to send \
                             (at {claims_floor}) — sending the dataset",
                            registration.addr
                        );
                        state.sync_partial_err.fetch_add(1, Ordering::Relaxed);
                        let _ = reply.send(Err(registration));
                    }
                    Some(missed) if !crate::resp::parse::can_start_command(&missed) => {
                        log_warn!(
                            "Replication: Partial resync refused for {}: offset {offset} is not \
                             where a command begins in this master's stream — sending the dataset",
                            registration.addr
                        );
                        state.sync_partial_err.fetch_add(1, Ordering::Relaxed);
                        let _ = reply.send(Err(registration));
                    }
                    Some(missed) => {
                        let missed_len = missed.len() as u64;
                        // Online, and sent the backlog, from the moment it is
                        // seen: a `WAIT` must not count it before it has
                        // acknowledged the backlog, which may hold the very
                        // writes the `WAIT` is for; nor before it has
                        // acknowledged `offset` itself, which may follow
                        // writes its AOF does not hold yet.
                        let progress = state.register_replica_at(
                            registration.replica_id,
                            registration.peer_ip.clone(),
                            registration.peer_port,
                            offset,
                            missed_len,
                            ReplicaState::Online,
                        );
                        let _ = progress.queue.set(Arc::clone(&registration.pending_bytes));
                        // The imports under way first, as they stand at the
                        // end of what it missed (#741): what it knew of
                        // those that ended meanwhile goes, and those begun
                        // meanwhile it did not see begin.
                        let told = !registration.slot_imports
                            || queue_marker(
                                &registration.tx,
                                &registration.pending_bytes,
                                slot_imports_sync.get_or_insert_with(no_slot_imports),
                            );
                        let send = |bytes: &[u8]| {
                            bytes.is_empty() || {
                                registration.pending_bytes.add(bytes.len());
                                registration.tx.send(Arc::from(bytes)).is_ok()
                            }
                        };
                        // The claim of slots this master took over, in its
                        // place in what the replica missed: after the
                        // writes that came before it, before those after
                        // it. A replica that acknowledges a write after it
                        // has it, and none acknowledges one before it has
                        // what came before.
                        let delivered = told && {
                            let kept: &[(ReplPayload, u64)] = if registration.slot_imports {
                                &slot_claims_sync
                            } else {
                                &[]
                            };
                            // The last claim at or before its position first,
                            // then each later one in its place.
                            let mut ok =
                                kept.iter().rev().find(|(_, at)| *at <= offset).is_none_or(
                                    |(claims, _)| {
                                        queue_marker(
                                            &registration.tx,
                                            &registration.pending_bytes,
                                            claims,
                                        )
                                    },
                                );
                            let mut from = 0usize;
                            for (claims, at) in kept.iter().filter(|(_, at)| *at > offset) {
                                let cut = ((at - offset) as usize).min(missed.len());
                                ok = ok
                                    && send(&missed[from..cut])
                                    && queue_marker(
                                        &registration.tx,
                                        &registration.pending_bytes,
                                        claims,
                                    );
                                from = cut;
                            }
                            ok && send(&missed[from..])
                        };
                        if !delivered {
                            forget_replica(&state, registration.replica_id);
                            continue;
                        }
                        state.sync_partial_ok.fetch_add(1, Ordering::Relaxed);
                        log_info!(
                            "Replication: Partial resync for {}: continuing from offset {offset} \
                             ({missed_len} bytes of backlog)",
                            registration.addr
                        );
                        channel_replicas.push(ChannelReplica {
                            id: registration.replica_id,
                            addr: registration.addr,
                            tx: registration.tx,
                            pending_bytes: registration.pending_bytes,
                            progress,
                            syncing: false,
                            peak: missed_len,
                            over_soft_since: 0,
                            // What it missed is queued: not held to the soft
                            // limit until it has drained it.
                            soft_armed: false,
                            slot_imports: registration.slot_imports,
                        });
                        let replica_id = registration.replica_id;
                        if reply.send(Ok(())).is_err() {
                            // The connection went away while it was asking.
                            if let Some(gone) = channel_replicas.pop() {
                                let_go(&state, &gone, &mut leaving);
                            }
                        } else {
                            supersede_links(
                                &state,
                                &mut channel_replicas,
                                &mut leaving,
                                replica_id,
                            );
                        }
                    }
                    None => {
                        if backlog.valid {
                            log_info!(
                                "Replication: Partial resync not possible for {}: offset {offset} \
                                 is not in the backlog, which holds offsets {} to {} \
                                 (repl-backlog-size) — sending the dataset",
                                registration.addr,
                                backlog.start() + 1,
                                backlog.end
                            );
                        }
                        state.sync_partial_err.fetch_add(1, Ordering::Relaxed);
                        let _ = reply.send(Err(registration));
                    }
                },

                HubMsg::Resume { offset } => {
                    // `repl-backlog-ttl` counts from here.
                    without_replicas = None;
                    // Unless the clock ran out between the sender switching
                    // the backlog on and this: the writes made since are
                    // not in it, and a replica that asks for them is sent
                    // the dataset.
                    if state.backlog_active.load(Ordering::Relaxed) {
                        backlog.align(offset);
                    } else {
                        backlog.give_up();
                    }
                    backlog.report(&state);
                }
                HubMsg::Received { bytes, end } => {
                    // Contiguous with what is kept, or the start of a new run
                    // (after a full sync, or a gap).
                    let start = end.saturating_sub(bytes.len() as u64);
                    backlog.align(start);
                    backlog.push(&bytes, state.backlog_size.load(Ordering::Relaxed) as usize);
                    backlog.report(&state);
                }
                HubMsg::Barrier(done) => {
                    let _ = done.send(());
                }

                HubMsg::Deregister(replica_id) => {
                    // Tear down registration (client disconnect / rollback).
                    channel_replicas.retain(|r| {
                        if r.id == replica_id && r.syncing {
                            log_info!(
                                "Replication: Replica {} left during its full sync; its queue \
                                 peaked at {} bytes",
                                r.addr,
                                r.peak
                            );
                        }
                        r.id != replica_id
                    });
                    forget_replica(&state, replica_id);
                }
                HubMsg::DropReplicas => {
                    // `repl-backlog-ttl` does not count on a replica, however
                    // short the time it is one.
                    without_replicas = None;
                    // This node's claims as a master are no longer to be
                    // sent: it follows another's now, and makes new ones if
                    // promoted again.
                    slot_claims_sync.clear();
                    claims_floor = backlog.end;
                    // Dropping each `tx` ends its forwarder, and so its
                    // connection, as an eviction does: let go of as one.
                    for replica in channel_replicas.drain(..) {
                        let_go(&state, &replica, &mut leaving);
                        log_info!(
                            "Replication: Replica {} disconnected: this node is now a replica \
                             itself",
                            replica.addr
                        );
                    }
                    if !socket_replicas.is_empty() {
                        let n = socket_replicas.len();
                        socket_replicas.clear();
                        let before = state
                            .connected_replicas
                            .fetch_sub(n as i64, Ordering::Relaxed);
                        if before < n as i64 {
                            state.connected_replicas.store(0, Ordering::Relaxed);
                        }
                    }
                }
                HubMsg::Register(conn) => {
                    log_info!("Replication: Socket replica registered: {}", conn.addr);
                    state.connected_replicas.fetch_add(1, Ordering::Relaxed);
                    // Fresh replication consumer — force implicit SELECT on next propagated write.
                    state.repl_stream_last_db.store(u64::MAX, Ordering::Relaxed);
                    socket_replicas.push(conn);
                }

                HubMsg::RegisterChannel {
                    addr,
                    peer_ip,
                    peer_port,
                    tx,
                    replica_id,
                    pending_bytes,
                    base,
                    slot_imports,
                } => {
                    // Everything queued before this message is in the
                    // dataset the replica was sent; the backlog records what
                    // comes after.
                    if backlog.valid && backlog.end != base && !channel_replicas.is_empty() {
                        // The replicas attached count the stream to
                        // `backlog.end`, the master's offset to `base`: the
                        // two have come apart, and from here the backlog
                        // counts as the offset does. A replica continued
                        // later from a position it counted the old way
                        // would be sent the stream from somewhere else.
                        // So they are let go, and the stream gets a new
                        // id: none of them is continued, each is sent the
                        // dataset.
                        log_warn!(
                            "Replication: The stream's offset is {base} but {} replica(s) were \
                             sent it to {}; disconnecting them, and starting a new replication \
                             id so that each resyncs in full",
                            channel_replicas.len(),
                            backlog.end
                        );
                        for replica in channel_replicas.drain(..) {
                            let_go(&state, &replica, &mut leaving);
                        }
                        *state.repl_id.write() = generate_repl_id();
                        *state.repl_id2.write() = None;
                        if let Some((claims, _)) = slot_claims_sync.pop() {
                            slot_claims_sync.clear();
                            slot_claims_sync.push((claims, base));
                        }
                        claims_floor = base;
                    }
                    let realigned = backlog.end != base;
                    backlog.align(base);
                    // The dataset sent is at `base`, and the last claim kept
                    // is in it: that one it is sent below. The others are
                    // kept, in their places, for the replicas that continue
                    // later; unless the backlog starts a new run at `base`,
                    // where no place before it can be continued from.
                    if realigned {
                        if let Some((claims, at)) = slot_claims_sync.pop() {
                            slot_claims_sync.clear();
                            slot_claims_sync.push((claims, at.min(base)));
                        }
                        claims_floor = base;
                    }
                    prune_kept_claims(&mut slot_claims_sync, &mut claims_floor, backlog.start());
                    state.backlog_active.store(true, Ordering::Relaxed);
                    // Already done at the cut by `begin_full_sync`; a no-op
                    // then. Done here for registrations that did not come
                    // through it.
                    let progress = state.register_replica(replica_id, peer_ip, peer_port, base);
                    let _ = progress.queue.set(Arc::clone(&pending_bytes));
                    // The imports under way as the dataset it is sent has
                    // them, ahead of the writes that follow it (#741).
                    // The claim of slots this master took over first, then
                    // the imports: a replica sent the markers acknowledges
                    // nothing of its dataset before it has read the imports
                    // marker (`replica_client`), so it has the claim too.
                    if slot_imports
                        && !(slot_claims_sync
                            .last()
                            .is_none_or(|(claims, _)| queue_marker(&tx, &pending_bytes, claims))
                            && queue_marker(
                                &tx,
                                &pending_bytes,
                                slot_imports_sync.get_or_insert_with(no_slot_imports),
                            ))
                    {
                        forget_replica(&state, replica_id);
                        continue;
                    }
                    channel_replicas.push(ChannelReplica {
                        id: replica_id,
                        addr: addr.clone(),
                        tx,
                        pending_bytes,
                        progress,
                        // In its full sync until it has loaded the dataset
                        // and drained what was queued meanwhile.
                        syncing: true,
                        peak: 0,
                        over_soft_since: 0,
                        soft_armed: false,
                        slot_imports,
                    });
                    log_info!("Replication: Channel replica registered: {addr}");
                    supersede_links(&state, &mut channel_replicas, &mut leaving, replica_id);
                }

                HubMsg::SlotImports { live, sync } => {
                    slot_imports_sync = Some(sync);
                    channel_replicas.retain(|replica| {
                        if !replica.slot_imports
                            || queue_marker(&replica.tx, &replica.pending_bytes, &live)
                        {
                            return true;
                        }
                        let_go(&state, replica, &mut leaving);
                        false
                    });
                }

                HubMsg::SlotClaims { marker } => {
                    channel_replicas.retain(|replica| {
                        if !replica.slot_imports
                            || queue_marker(&replica.tx, &replica.pending_bytes, &marker)
                        {
                            return true;
                        }
                        let_go(&state, replica, &mut leaving);
                        false
                    });
                    slot_claims_sync.push((marker, backlog.end));
                    prune_kept_claims(&mut slot_claims_sync, &mut claims_floor, backlog.start());
                }

                HubMsg::SlotMarker { marker } => {
                    channel_replicas.retain(|replica| {
                        if !replica.slot_imports
                            || queue_marker(&replica.tx, &replica.pending_bytes, &marker)
                        {
                            return true;
                        }
                        let_go(&state, replica, &mut leaving);
                        false
                    });
                }

                HubMsg::Propagate(payload) => {
                    // `repl_offset` is advanced in `execute_command` when we encode replication
                    // bytes so standalone masters skip encode/hub entirely without paying twice here.
                    backlog.push(
                        &payload,
                        state.backlog_size.load(Ordering::Relaxed) as usize,
                    );

                    if socket_replicas.is_empty() && channel_replicas.is_empty() {
                        continue;
                    }

                    // Fan out to socket replicas
                    let mut alive_sockets = Vec::with_capacity(socket_replicas.len());
                    for mut r in socket_replicas.drain(..) {
                        match crate::server::write_whole(&mut r.writer, &payload).await {
                            Ok(_) => {
                                crate::stats::TOTAL_NET_REPL_OUTPUT_BYTES
                                    .fetch_add(payload.len() as u64, Ordering::Relaxed);
                                alive_sockets.push(r)
                            }
                            Err(e) => {
                                log_warn!("Replication: Socket replica {} dropped: {e}", r.addr);
                                state.connected_replicas.fetch_sub(1, Ordering::Relaxed);
                            }
                        }
                    }
                    socket_replicas = alive_sockets;

                    // Fan out to channel replicas (unbounded outbound — never fills before drain,
                    // but capped in bytes below so a replica that never catches up can't hold
                    // an unbounded amount of undelivered data in master memory).
                    let mut alive_channels = Vec::with_capacity(channel_replicas.len());
                    // Read for each write, so that `CONFIG SET` applies at once.
                    // 0: no limit, as `client-output-buffer-limit replica 0 0 0`
                    // means in Redis (#774). The sync's limit is never under the
                    // streaming one, so no streaming limit lifts it too.
                    let unlimited_if_0 = |limit: u64| if limit == 0 { u64::MAX } else { limit };
                    let streaming_limit =
                        unlimited_if_0(state.replica_max_backlog_bytes.load(Ordering::Relaxed));
                    let soft = crate::output_limits::Limit {
                        hard: 0,
                        soft: state.replica_soft_limit_bytes.load(Ordering::Relaxed),
                        soft_seconds: state.replica_soft_limit_secs.load(Ordering::Relaxed),
                    };
                    let sync_limit = unlimited_if_0(
                        state.replica_sync_max_backlog_bytes.load(Ordering::Relaxed),
                    )
                    .max(streaming_limit);
                    // The last replica is handed the hub's own reference:
                    // once the payload is queued the hub holds none, and it
                    // is freed as soon as the last forwarder has copied it.
                    let len = payload.len();
                    let last = channel_replicas.len().saturating_sub(1);
                    let mut payload = Some(payload);
                    for (i, mut replica) in channel_replicas.drain(..).enumerate() {
                        // Account for the payload *before* handing it over. The
                        // forwarder subtracts as soon as it has the payload, and
                        // it runs on another thread: counting afterwards let it
                        // subtract first, wrapping the counter below zero. A
                        // debug build then panicked on the addition here, which
                        // killed the hub and with it all replication.
                        let now_pending = replica.pending_bytes.add(len);
                        let queued = if i == last {
                            payload.take().expect("handed over once")
                        } else {
                            Arc::clone(payload.as_ref().expect("not handed over yet"))
                        };
                        let sent = replica.tx.send(queued);
                        if i == last {
                            // Every queue has it: counted out by the queues,
                            // and the copy let go of, before anything else is
                            // done for the replicas.
                            state.publish_hub_queues(
                                alive_channels
                                    .iter()
                                    .map(|r: &ChannelReplica| &r.pending_bytes)
                                    .chain(std::iter::once(&replica.pending_bytes))
                                    .chain(leaving.iter()),
                            );
                            drop(copy_in_flight.take());
                        }
                        if let Err(_closed) = sent {
                            let_go(&state, &replica, &mut leaving);
                            log_warn!(
                                "Replication: Channel replica {} disconnected (hub send failed)",
                                replica.addr
                            );
                            continue;
                        }
                        replica
                            .progress
                            .sent
                            .fetch_add(len as u64, Ordering::Relaxed);

                        replica.peak = replica.peak.max(now_pending);
                        let limit = if replica.syncing {
                            sync_limit
                        } else {
                            streaming_limit
                        };
                        // Streaming, it is held to the soft limit too: more
                        // than its seconds over it, without a break, and it
                        // is dropped. Not in its full sync, whose queue
                        // grows by design (#305), nor until its queue has
                        // been under the soft limit once since then: what
                        // queued up during a full sync, or before a partial
                        // resync, is still being drained (with a raised hard
                        // limit, a replica streams again with up to a
                        // quarter of it queued). The clock is read only over
                        // the limit.
                        let over_soft_too_long = if replica.syncing || soft.soft == 0 {
                            false
                        } else if now_pending < soft.soft {
                            replica.soft_armed = true;
                            replica.over_soft_since = 0;
                            false
                        } else {
                            replica.soft_armed
                                && soft.exceeded(
                                    now_pending,
                                    &mut replica.over_soft_since,
                                    crate::output_limits::now_secs(),
                                )
                        };
                        if now_pending > limit || over_soft_too_long {
                            crate::stats::OUTPUT_BUFFER_LIMIT_DISCONNECTIONS
                                .fetch_add(1, Ordering::Relaxed);
                            // Replica isn't draining its queue fast enough — evict rather than
                            // let the backlog grow without bound. Dropping `tx` here (by not
                            // pushing it back into `channel_replicas`) closes its forwarder's
                            // channel; the owning connection task treats "forwarder ended" as
                            // a disconnect and tears the rest of the connection down. It will
                            // need a full resync to catch back up. What is in its
                            // queue is let go of rather than sent: see
                            // `ReplicaQueue::abandon`.
                            let_go(&state, &replica, &mut leaving);
                            if over_soft_too_long && now_pending <= limit {
                                log_warn!(
                                    "Replication: Channel replica {} has had {now_pending} bytes \
                                     queued, over the soft limit of {} bytes, for more than {} \
                                     seconds (client-output-buffer-limit replica) — evicting",
                                    replica.addr,
                                    soft.soft,
                                    soft.soft_seconds
                                );
                                continue;
                            }
                            log_warn!(
                                "Replication: Channel replica {} exceeded backlog limit \
                                 ({now_pending} > {limit} bytes{}) — evicting",
                                replica.addr,
                                if replica.syncing {
                                    ", repl-replica-sync-max-backlog-bytes, during its full sync"
                                } else {
                                    ""
                                }
                            );
                            continue;
                        }
                        // The sync is over once the replica has loaded the
                        // dataset (it acknowledges only then) and drained
                        // its queue to a quarter of the streaming limit.
                        // Not at the limit itself: a replica still draining
                        // dips under it and climbs back over it as it
                        // pauses (its own AOF checkpoint holds its applier
                        // for a second or two), and was dropped moments
                        // after its sync had ended.
                        if replica.syncing
                            && now_pending <= streaming_limit / 4
                            && replica.progress.state() == ReplicaState::Online
                        {
                            replica.syncing = false;
                            log_info!(
                                "Replication: Replica {} is streaming: its queue peaked at {} \
                                 bytes during the full sync (repl-replica-sync-max-backlog-bytes \
                                 {sync_limit}, repl-replica-max-backlog-bytes {streaming_limit})",
                                replica.addr,
                                replica.peak
                            );
                        }

                        alive_channels.push(replica);
                    }
                    channel_replicas = alive_channels;
                    // The list of queues the forwarders read: a replica let
                    // go of above is in `leaving`, or gone.
                    state.publish_hub_queues(
                        channel_replicas
                            .iter()
                            .map(|r| &r.pending_bytes)
                            .chain(leaving.iter()),
                    );
                    drop(copy_in_flight.take());
                }
            }
        }
    });

    hub_tx
}

/// What the hub needs to start feeding a replica. Handed to
/// [`begin_full_sync`], which registers it at the cut.
pub struct ReplicaRegistration {
    pub replica_id: u64,
    pub addr: String,
    pub peer_ip: String,
    pub peer_port: u16,
    pub tx: mpsc::UnboundedSender<ReplPayload>,
    pub pending_bytes: Arc<ReplicaQueue>,
    /// It asked for [`SLOT_IMPORTS_MARKER`]s, and this node sends them
    /// ([`ReplState::sends_slot_imports_to`]).
    pub slot_imports: bool,
    /// It said `REPLCONF capa kdb-blocks` ([`KDB_BLOCKS_CAPA`]): it reads a
    /// compressed snapshot, and is sent one with `rdbcompression yes`.
    pub kdb_blocks: bool,
}

/// Take the cut for a full resync: register the replica with the hub and
/// serialise the dataset at one instant.
///
/// Returns the offset to announce in `+FULLRESYNC` and the payload. Blocks —
/// call it from a blocking thread, never from a runtime worker.
///
/// The two used to be separate steps with writes flowing in between: the
/// replica was registered, and then the dataset was walked. A write landing
/// in that window was both in the payload (the walk saw its effect) and in the
/// stream (the hub forwarded its payload), so the replica applied it twice. A
/// replica attached to a master taking `INCR`s or `RPUSH`es came up with
/// counters ahead of the master's and duplicated list elements, and stayed
/// that way.
///
/// With the write gate closed there is no "in between": every write in flight
/// has finished — store mutation *and* hub send — and no new one has started.
/// Whatever the hub was sent before the registration message is already in the
/// dataset and is not forwarded; whatever comes after is not in the dataset
/// and is.
///
/// Writes stall for the duration of the serialisation. Reads are not blocked.
pub fn begin_full_sync(
    store: &crate::store::Store,
    index_store: &crate::vector::IndexStore,
    repl_state: &Arc<ReplState>,
    hub_tx: &HubTx,
    registration: ReplicaRegistration,
) -> std::io::Result<FullSync> {
    let replica_id = registration.replica_id;
    // A replica of 1.2 or earlier does not read a compressed snapshot: it is
    // sent the plain image (#879).
    let announced = registration.kdb_blocks;
    let queue = Arc::clone(&registration.pending_bytes);
    let compressed = announced && crate::snapshot::blocks::enabled();
    let given_up = || {
        log_info!("Replication: Replica {replica_id} has left: its full sync is given up");
    };
    // Writes are not held for one that is gone already.
    if queue.replica_left() {
        given_up();
        return Err(std::io::ErrorKind::Interrupted.into());
    }
    // It may wait for another capture, and ending one that failed may take a
    // while: neither with writes held.
    let mut turn =
        crate::snapshot::on_disk::Turn::take(crate::tier::capture::CaptureKind::FullSync)?;
    // Nor for one that left while this waited.
    if queue.replica_left() {
        given_up();
        return Err(std::io::ErrorKind::Interrupted.into());
    }
    let started = std::time::Instant::now();
    let cut = crate::write_gate::cut();

    // From here every write goes to the hub, replicas attached or not, so
    // that the backlog has no holes in it.
    repl_state.backlog_active.store(true, Ordering::Relaxed);
    repl_state.sync_full.fetch_add(1, Ordering::Relaxed);
    let base = repl_state.repl_offset.load(Ordering::Relaxed);
    // The shared state changes now, under the cut — see `register_replica`.
    // The message tells the hub where to send; being queued before the gate
    // reopens, it is ahead of every payload a post-cut write will queue.
    repl_state.register_replica(
        registration.replica_id,
        registration.peer_ip.clone(),
        registration.peer_port,
        base,
    );
    if hub_tx
        .send(HubMsg::RegisterChannel {
            addr: registration.addr,
            peer_ip: registration.peer_ip,
            peer_port: registration.peer_port,
            tx: registration.tx,
            replica_id: registration.replica_id,
            pending_bytes: registration.pending_bytes,
            base,
            slot_imports: registration.slot_imports,
        })
        .is_err()
    {
        forget_replica(repl_state, registration.replica_id);
        return Err(std::io::Error::other("replication hub is gone"));
    }

    // Only what must be captured atomically is captured under the cut. String
    // values are immutable and shared, so they are merely referenced here and
    // copied out afterwards; see `snapshot::freeze_dataset`.
    let frozen = match crate::snapshot::freeze_dataset_at(&mut turn, store, Some(index_store)) {
        Ok(f) => f,
        Err(e) => {
            drop(cut);
            let _ = hub_tx.send(HubMsg::Deregister(registration.replica_id));
            return Err(e);
        }
    };
    drop(cut);
    let held = started.elapsed();

    // Laid out, and compressed, with writes going on again. No further once the
    // replica has closed its side, or is let go of, as when it has come back on
    // another link: that one has an image of its own made.
    let frozen = frozen.while_wanted({
        let repl_state = Arc::clone(repl_state);
        move || !queue.replica_left() && repl_state.replica(replica_id).is_some()
    });
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let (mut payload, not_counted) = frozen.into_image_as(compressed).inspect_err(|e| {
        if e.kind() == std::io::ErrorKind::Interrupted {
            given_up();
        }
    })?;
    #[cfg(debug_assertions)]
    crate::snapshot::blocks::test_damage_full_sync(&mut payload);
    log_info!(
        "Replication: full-sync payload of {} bytes, {}",
        payload.len(),
        if compressed {
            "a compressed snapshot (the replica takes kdb-blocks)"
        } else if announced {
            "a plain snapshot (rdbcompression no)"
        } else {
            "a plain snapshot (the replica does not take kdb-blocks)"
        }
    );
    if held > std::time::Duration::from_millis(100) {
        log_info!(
            "Replication: Full-sync cut held writes for {} ms ({} byte payload)",
            held.as_millis(),
            payload.len()
        );
    }
    Ok(FullSync {
        base,
        payload,
        not_counted,
    })
}

/// What [`begin_full_sync`] cut: the offset the payload corresponds to, and
/// the payload.
pub struct FullSync {
    pub base: u64,
    pub payload: Vec<u8>,
    /// The payload is not counted against `maxmemory` while this lives
    /// (#284): kept until the payload is sent, as Redis does not count what
    /// is queued for its replicas either.
    pub not_counted: crate::memory_use::NotCounted,
}

impl FullSync {
    /// The line that announces it; `word` from [`ReplState::vset_quant_word`].
    pub fn announcement(&self, repl_id: &str, word: &str) -> String {
        format!("+FULLRESYNC {repl_id} {}{word}\r\n", self.base)
    }
}

/// Ask the hub to continue a replica from where it says it is.
///
/// `Ok` means the replica is registered and what it missed is queued for it:
/// answer `+CONTINUE` and start forwarding. `Err` hands the registration back
/// for a full sync.
pub async fn request_continuation(
    hub_tx: &HubTx,
    repl_state: &ReplState,
    psync: Option<&PsyncRequest>,
    registration: ReplicaRegistration,
) -> Result<(), ReplicaRegistration> {
    let Some(psync) = psync else {
        return Err(registration);
    };
    if !repl_state.continues_stream(&psync.repl_id, psync.offset) {
        // It followed some other master.
        repl_state.sync_partial_err.fetch_add(1, Ordering::Relaxed);
        return Err(registration);
    }
    let dropped = repl_state.vset_quant_dropped_until.load(Ordering::Relaxed);
    if psync.offset <= dropped {
        let base = repl_state.full_sync_base.load(Ordering::Relaxed);
        if psync.offset <= base {
            // Before the dataset this node was last sent in full.
            log_info!(
                "Replication: Not continuing a replica from offset {}: this node holds the \
                 stream only from offset {base}, where it was last synced in full — syncing \
                 it in full",
                psync.offset
            );
        } else {
            // The backlog holds a `VADD` whose quantization was not applied here.
            log_info!(
                "Replication: Not continuing a replica from offset {}: the stream up to \
                 {dropped} holds a VADD whose quantization an older master ignored — syncing \
                 it in full",
                psync.offset
            );
        }
        repl_state.sync_partial_err.fetch_add(1, Ordering::Relaxed);
        return Err(registration);
    }
    let (reply, answer) = tokio::sync::oneshot::channel();
    let request = HubMsg::Continue {
        registration,
        repl_id: psync.repl_id.clone(),
        // It asked for the byte after the last one it has.
        offset: psync.offset - 1,
        reply,
    };
    if let Err(mpsc::error::SendError(HubMsg::Continue { registration, .. })) = hub_tx.send(request)
    {
        return Err(registration);
    }
    match answer.await {
        Ok(result) => result,
        // The hub is gone; so is the registration it was holding.
        Err(_) => Ok(()),
    }
}

/// The hub lets go of a replica whose connection may still be running:
/// every path that takes one out of `channel_replicas` other than the
/// link's own `Deregister` (its queue over its limit, a newer link of the
/// same replica, this node becoming a replica, the stream's offset moving
/// apart from what the replicas were sent, a payload or marker that could
/// not be queued). What is in its queue is not to be sent
/// ([`ReplicaQueue::abandon`]), and is kept in `leaving`, out of
/// `maxmemory` like any replica's queue, until its forwarder has let go of
/// it (`leaving` drops a queue once it holds nothing). The caller drops the
/// replica's `tx`, which ends its forwarder and so its connection; that
/// connection's own `Deregister` then finds nothing left to undo
/// ([`forget_replica`] is idempotent).
fn let_go(state: &ReplState, replica: &ChannelReplica, leaving: &mut Vec<Arc<ReplicaQueue>>) {
    replica.pending_bytes.abandon();
    leaving.push(Arc::clone(&replica.pending_bytes));
    forget_replica(state, replica.id);
}

/// Link `replica_id` has registered, and is in `channel_replicas`. Of the
/// links of the same replica (run id and port) fed here, all but the one
/// that started last (the highest link id: ids are taken as connections
/// turn into replica links) are let go of ([`let_go`]): the earlier links,
/// or this one, if it started before a link already registered (an older
/// link whose full sync was cut after a newer one had continued). A link
/// of the same replica registered but not yet fed here (its full sync
/// still being cut) is looked at when it is. Each replica is then counted
/// once, by its newest link: by `WAIT`, a shutdown's wait,
/// `connected_slaves`, `INFO`'s replica lines and `min-replicas-to-write`.
/// The newest, because the replica reads what is sent on that one only,
/// and what it acknowledged on the others is carried by the new link's own
/// first acknowledgement where that still holds (the same stream).
fn supersede_links(
    state: &ReplState,
    channel_replicas: &mut Vec<ChannelReplica>,
    leaving: &mut Vec<Arc<ReplicaQueue>>,
    replica_id: u64,
) {
    let others = state.other_links_of(replica_id);
    if others.is_empty() {
        return;
    }
    let newest = others.iter().copied().fold(replica_id, u64::max);
    channel_replicas.retain(|r| {
        let goes = r.id != newest && (r.id == replica_id || others.contains(&r.id));
        if goes {
            log_info!(
                "Replication: Replica {} has a newer link: this one is closed",
                r.addr
            );
            let_go(state, r, leaving);
        }
        !goes
    });
}

/// A replica fed through a channel (every replica today; the socket-backed
/// list above is legacy).
struct ChannelReplica {
    id: u64,
    addr: String,
    tx: mpsc::UnboundedSender<ReplPayload>,
    pending_bytes: Arc<ReplicaQueue>,
    progress: Arc<ReplicaProgress>,
    /// In its full sync: held to `repl-replica-sync-max-backlog-bytes`
    /// rather than `repl-replica-max-backlog-bytes`. See [`start_hub`].
    syncing: bool,
    /// The most that has been queued for it at once.
    peak: u64,
    /// When it went over the soft limit, on `output_limits::now_secs`'s
    /// clock; 0 while it is under it.
    over_soft_since: u64,
    /// Its queue has been under the soft limit since its full sync or
    /// partial resync: from then on it is held to it. See [`start_hub`].
    soft_armed: bool,
    /// It is sent [`SLOT_IMPORTS_MARKER`]s.
    slot_imports: bool,
}

/// `KIVIDB.IMPORTS SYNC` with no import: what a replica that takes the
/// markers is sent on attaching to a master that has never had any.
/// At most this many claims of slots ([`HubMsg::SlotClaims`]) are kept for
/// replicas that continue, and at most this many bytes of them.
const KEPT_CLAIMS_MAX: usize = 256;
const KEPT_CLAIMS_MAX_BYTES: usize = 16 << 20;

/// Of the claims of slots kept (`kept`, each with its place in the stream),
/// those a replica may still be sent: the last at or before the backlog's
/// start (`start`), which one continued from there is sent first, and each
/// after it. Within [`KEPT_CLAIMS_MAX`] and [`KEPT_CLAIMS_MAX_BYTES`]: beyond,
/// the oldest are let go of, and a replica that asks to continue from before
/// the place of the oldest kept is sent the dataset (`floor`).
fn prune_kept_claims(kept: &mut Vec<(ReplPayload, u64)>, floor: &mut u64, start: u64) {
    let before = kept.iter().filter(|(_, at)| *at <= start).count();
    if before > 1 {
        kept.drain(..before - 1);
    }
    let mut bytes: usize = kept.iter().map(|(m, _)| m.len()).sum();
    while kept.len() > 1 && (kept.len() > KEPT_CLAIMS_MAX || bytes > KEPT_CLAIMS_MAX_BYTES) {
        let (gone, _) = kept.remove(0);
        bytes -= gone.len();
        *floor = (*floor).max(kept[0].1);
    }
}

fn no_slot_imports() -> ReplPayload {
    Arc::from(crate::resp::write::encode_resp_command(&[
        SLOT_IMPORTS_MARKER.to_vec(),
        b"SYNC".to_vec(),
    ]))
}

/// Queue a [`SLOT_IMPORTS_MARKER`] for a replica: memory it takes while
/// queued, as a write's, but not in what it has been sent of the stream.
fn queue_marker(
    tx: &mpsc::UnboundedSender<ReplPayload>,
    pending: &ReplicaQueue,
    marker: &ReplPayload,
) -> bool {
    pending.add(marker.len());
    tx.send(Arc::clone(marker)).is_ok()
}

/// Drop every trace of a replica from the shared state. Idempotent: the
/// `connected_replicas` decrement is keyed on the ACK row still existing, so a
/// second teardown of the same replica cannot drive the count negative.
fn forget_replica(state: &ReplState, replica_id: u64) {
    state
        .replica_peers
        .lock()
        .retain(|(id, _, _)| *id != replica_id);
    state.replica_node_ids.lock().remove(&replica_id);
    state.replica_run_ids.lock().remove(&replica_id);
    state.replica_progress.lock().remove(&replica_id);
    if state.replica_acks.lock().remove(&replica_id).is_some() {
        // Pairs with fetch_add on successful RegisterChannel in the hub task.
        state.connected_replicas.fetch_sub(1, Ordering::Relaxed);
    }
    state.replicas_changed.notify_waiters();
}

/// Shutdown: end the write stream here. A master restarted from its final
/// save carries its stream on from the offset that save records, and
/// continues a replica only if that replica stopped at exactly that offset
/// (#306). Called once no command runs or can start (the clients are paused,
/// or the command gate is held alone); the sweeps of expired keys and fields
/// wait while clients are paused, and enter the command gate. What is left is
/// the replica `PING`, which the hub writes on its own. It looks at this flag
/// inside the write gate: cycling the gate after setting it waits for one
/// that was being written, and for any write still in flight, so every
/// `PING` is either wholly in the stream before the end or never sent. The
/// sweeps look at the flag too.
pub fn end_stream_for_shutdown(state: &ReplState) {
    state.stream_closed.store(true, Ordering::SeqCst);
    drop(crate::write_gate::cut());
}

/// Shutdown, just before the final save: the dataset may be saved, and stays
/// as it is until the save is done (while the guard lives); or `None`, while
/// a full sync is replacing this replica's dataset. Its dataset is then the
/// master's in part, or nothing at all (the default `repl-diskless-load`
/// drops the old one first), and a save would write that over the last good
/// `dump.kdb`, which the next start would load. The caller skips the save:
/// the last dump and its resync point stay, and the next start syncs again.
/// The guard is the lock a full sync holds from before it touches the
/// dataset until the master's is in place, waited for briefly: other
/// holders let go of it at once.
pub fn dataset_for_final_save(state: &ReplState) -> Option<parking_lot::MutexGuard<'_, ()>> {
    if state.slave_sync_in_progress.load(Ordering::SeqCst) {
        return None;
    }
    let settled = state
        .dataset_commit
        .try_lock_for(std::time::Duration::from_secs(1))?;
    (!state.slave_sync_in_progress.load(Ordering::SeqCst)).then_some(settled)
}

/// What a shutdown holds from when it closes the command gate to the exit:
/// the gate, alone, and what its final save takes ([`hold_for_final_save`]).
/// Never let go of: a gate opened again before the exit let writes run that
/// were acknowledged and lost with the process.
pub struct FinalSaveHold<'a> {
    _alone: crate::command_gate::AloneGuard,
    _applying: parking_lot::MutexGuard<'a, ()>,
    turn: crate::aof::CheckpointTurn,
}

/// Shutdown: close the command gate for the final save, then take the
/// replica applier's lock, which the save takes too: the checkpoint turn,
/// the gate, the lock, as every other holder of the lock takes them.
///
/// The applier takes the gate before its lock, for every turn of its
/// master's stream (#373), so once the gate is closed it holds the lock
/// only to publish its offset, a moment. It used to take the lock first and
/// enter the gate inside it: a shutdown that closed the gate and then waited
/// for the lock waited for ever (#308), and this took the lock first, then
/// the gate, the other way round from `SAVE` and a promotion.
///
/// A command already running that itself waits for the turn (`SAVE`) would
/// keep the gate from closing: if it does not close in a moment, the turn is
/// let go of, so that the command can finish, and both are taken again.
/// Clients are paused by then, so no new command starts meanwhile.
pub fn hold_for_final_save(state: &ReplState) -> std::io::Result<FinalSaveHold<'_>> {
    use std::time::{Duration, Instant};
    loop {
        // `SHUTDOWN ABORT` ends the wait for a command that keeps the gate
        // (a script that does not end): the caller then undoes the shutdown.
        if crate::shutdown::abort_requested() {
            return Err(std::io::Error::other("SHUTDOWN ABORT"));
        }
        let turn = crate::aof::checkpoint_turn()?;
        let deadline = Instant::now() + Duration::from_millis(50);
        if let Some(alone) =
            crate::command_gate::enter_alone_unless(Duration::from_millis(5), || {
                Instant::now() >= deadline
            })
        {
            let applying = state.apply_lock.lock();
            return Ok(FinalSaveHold {
                _alone: alone,
                _applying: applying,
                turn,
            });
        }
        drop(turn);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// [`save_dataset`] for a shutdown, under its [`hold_for_final_save`].
pub fn save_dataset_held(
    hold: &FinalSaveHold<'_>,
    store: &crate::store::Store,
    index_store: &crate::vector::IndexStore,
    repl_state: &ReplState,
) -> std::io::Result<()> {
    save_dataset_with(&hold.turn, store, index_store, repl_state, None, true)
}

/// What a shutdown logs when [`dataset_for_final_save`] says no.
pub const FINAL_SAVE_SKIPPED: &str = "Shutdown: this replica is in the middle of a full sync, and \
     its dataset is only part of the master's: the final save is skipped, so that dump.kdb (and \
     its resync point) stays the last good one. The next start syncs again";

/// How long clients stay paused for a shutdown: until the process exits.
const SHUTDOWN_PAUSE_MS: i64 = 100 * 365 * 24 * 3600 * 1000;

/// Shutdown, before the command gate is taken: pause every client, end the
/// stream ([`end_stream_for_shutdown`]) and wait, for at most
/// `shutdown-timeout`, until every streaming replica has acknowledged all it
/// has been sent. Returns when the wait ends, for [`report_replicas_at_shutdown`].
///
/// Clients are paused rather than held at the command gate for the wait: a
/// command that waits at the gate holds its worker thread, and on io_uring
/// that is every connection on the worker, the replica's among them, so the
/// replica was sent nothing more and the wait always ran out. A paused client
/// waits without holding its thread (`pause::gate`), as in Redis, which pauses
/// its clients while a shutdown waits for the replicas. No command starts
/// again before the exit: the pause has no end, and the caller then holds the
/// command gate alone. Blocking: called from the thread that then saves.
///
/// Returns the pause, for a shutdown that does not go ahead to take back
/// (`pause::undo_pause`), and when the wait ends. The wait for the writes in
/// flight ends early once `give_up` says so: the shutdown was aborted (the
/// caller sees it), or a script has run past its time limit, which holds the
/// write gate for as long as it runs, and `SHUTDOWN NOSAVE` is the way to
/// stop it. The replicas are then waited for all the same, as in Redis.
pub fn drain_replicas_for_shutdown(
    state: &ReplState,
    hub_tx: &HubTx,
    give_up: &dyn Fn() -> bool,
) -> (crate::pause::Undo, std::time::Instant) {
    let paused = crate::pause::set_pause_undoable(SHUTDOWN_PAUSE_MS, false);
    // `end_stream_for_shutdown`, with a wait that can be given up.
    state.stream_closed.store(true, Ordering::SeqCst);
    let never = std::time::Instant::now() + std::time::Duration::from_secs(365 * 24 * 3600);
    crate::write_gate::wait_out_writes(never, || !give_up());
    let timeout =
        std::time::Duration::from_secs(state.shutdown_timeout_secs.load(Ordering::Relaxed));
    if !timeout.is_zero() && !state.is_slave() && !state.replica_progress.lock().is_empty() {
        // As Redis says it.
        log_info!(
            "Waiting for replicas before shutting down (shutdown-timeout {} s)",
            timeout.as_secs()
        );
    }
    let deadline = std::time::Instant::now() + timeout;
    wait_for_replicas_until(state, hub_tx, deadline);
    (paused, deadline)
}

/// Shutdown, with the command gate held alone, just before the save: wait
/// what is left of `shutdown-timeout` for a write that was past the pause's
/// check when the pause began and has only now been queued (rare), and say
/// which replicas have the whole stream. One that has is continued from the
/// final save after the restart; one that has not, or that was still being
/// sent the dataset, gets the dataset again.
pub fn report_replicas_at_shutdown(
    state: &ReplState,
    hub_tx: &HubTx,
    started: std::time::Instant,
    deadline: std::time::Instant,
) {
    if state.is_slave() || state.shutdown_timeout_secs.load(Ordering::Relaxed) == 0 {
        return;
    }
    wait_for_replicas_until(state, hub_tx, deadline);
    let waited = started.elapsed().as_millis();
    for (addr, p) in replicas_at_shutdown(state) {
        let sent = p.sent.load(Ordering::Relaxed);
        let end = p.base + sent;
        if p.state() != ReplicaState::Online {
            log_warn!(
                "Replication: Shutdown: replica {addr} was still being sent the dataset ({}); it \
                 will be sent it again after the restart",
                p.state().as_str()
            );
        } else if p.reached(sent) {
            log_info!(
                "Replication: Shutdown: replica {addr} has the whole stream, to offset {end} \
                 ({waited} ms); it can be continued after the restart"
            );
        } else {
            let acked = p.acked.load(Ordering::Relaxed);
            let at = if acked < p.base {
                format!(
                    "it has acknowledged no offset since its link began at offset {}, of {end}",
                    p.base
                )
            } else {
                format!("it is at offset {acked} of {end}")
            };
            log_warn!(
                "Replication: Shutdown: replica {addr} did not acknowledge the end of the stream \
                 within shutdown-timeout ({} s): {at}; it will be sent the dataset after the \
                 restart",
                state.shutdown_timeout_secs.load(Ordering::Relaxed),
            );
        }
    }
}

/// Every registered replica and its progress, by address.
fn replicas_at_shutdown(state: &ReplState) -> Vec<(String, Arc<ReplicaProgress>)> {
    let peers = state.replica_peers.lock().clone();
    let progress = state.replica_progress.lock();
    peers
        .into_iter()
        .filter_map(|(id, ip, port)| {
            Some((
                crate::config::host_port(&ip, port),
                Arc::clone(progress.get(&id)?),
            ))
        })
        .collect()
}

/// Until `deadline`, or until every streaming replica has acknowledged all it
/// has been sent. A hub barrier first: once the hub has answered, everything
/// written before has been handed to the replicas' queues.
fn wait_for_replicas_until(state: &ReplState, hub_tx: &HubTx, deadline: std::time::Instant) {
    if state.is_slave() || state.replica_progress.lock().is_empty() {
        return;
    }
    let pause = std::time::Duration::from_millis(5);
    let (done_tx, mut done_rx) = tokio::sync::oneshot::channel();
    if hub_tx.send(HubMsg::Barrier(done_tx)).is_ok() {
        while matches!(
            done_rx.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ) && std::time::Instant::now() < deadline
            && !crate::shutdown::abort_requested()
        {
            std::thread::sleep(pause);
        }
    }
    while std::time::Instant::now() < deadline
        && !crate::shutdown::abort_requested()
        && replicas_at_shutdown(state).iter().any(|(_, p)| {
            p.state() == ReplicaState::Online && !p.reached(p.sent.load(Ordering::Relaxed))
        })
    {
        std::thread::sleep(pause);
    }
}

/// Convenience: propagate a write command from the sync command path.
/// Never drops commits: unbounded hub inbox; channel replicas accumulate backlog until drained.
#[inline]
pub fn propagate(hub_tx: &HubTx, raw: Vec<u8>) {
    append_to_stream(hub_tx, &raw);
}

/// [`propagate`] of bytes the caller keeps.
#[inline]
fn append_to_stream(hub_tx: &HubTx, raw: &[u8]) {
    if !hub_tx.append(raw) {
        log_warn!("Replication: Hub sender closed — replication cannot proceed");
    }
}

/// [`replicate_one_write`] of a write as most are: by a client of a master
/// that only ever used database 0, with the stream there, not in a
/// transaction or a script, for the hub alone (no AOF, no tap). Encoded
/// as [`ReplState::encode_for_stream`] would have encoded it, into a buffer
/// of the thread's that is kept from write to write (no allocation), and
/// only copied into the hub's run of writes (see [`HubTx`]) under its lock:
/// every worker takes that lock for each write, so it is held for one
/// copy, not for the encoding too (#894: encoding under it, 6 workers at
/// 2M SETs a second spent 7 % of their time in its slow path, and switched
/// context 85,000 times a second, 3.5 times as often as with no such
/// lock). False, having done nothing, for any other write.
#[inline]
fn straight_to_the_hub<A: AsRef<[u8]>>(ctx: &crate::commands::ctx::Ctx<'_>, parts: &[A]) -> bool {
    thread_local! {
        static ENCODED: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    /// What a write's buffer may keep between writes.
    const KEPT: usize = 64 * 1024;
    let state = ctx.repl_state;
    if *ctx.selected_db != 0
        || state.several_databases.load(Ordering::Relaxed)
        || state.repl_stream_last_db.load(Ordering::Relaxed) != 0
        || in_group()
    {
        return false;
    }
    test_delay_of_a_bare_write(parts);
    let len = ENCODED.with(|encoded| {
        let mut encoded = encoded.borrow_mut();
        encoded.clear();
        crate::resp::write::encode_resp_command_into(&mut encoded, parts);
        append_to_stream(ctx.hub_tx, &encoded);
        let len = encoded.len();
        if encoded.capacity() > KEPT {
            *encoded = Vec::new();
        }
        len
    });
    // Appended first and counted after, where `replicate_one_write` counts
    // first and appends after: the length is known only once the write is
    // encoded, and encoding it into the thread's buffer is what keeps it
    // out of the run lock. Either order is one step to everything that
    // takes the offset and the stream together: both happen inside the
    // write gate, which the caller holds from before the write took effect
    // until after this, and each of those takes them at a cut
    // (`write_gate::cut`: a full sync's `+FULLRESYNC` offset and its
    // registration with the hub, a backup's tap, the resync point saved
    // by a node turning into a replica or by an AOF checkpoint, a
    // shutdown's end of the stream). A cut waits for every writer in the
    // gate to leave and lets none in, so it sees the write both appended
    // and counted, or neither. What reads the offset outside a cut (`INFO`,
    // `ROLE`) only reports it; `WAIT`'s targets are the hub's `sent`
    // counts, not this offset.
    state.repl_offset.fetch_add(len as u64, Ordering::Relaxed);
    true
}

/// [`replicate_one_write`] of a command the stream carries as it came
/// ([`script_feed::sent_as_it_came`]), encoded from the client's own
/// arguments when it goes to the hub alone ([`straight_to_the_hub`]): not
/// copied into a `Vec<Vec<u8>>` of its own first, which, with the backlog
/// kept, was an allocation and a free per argument of every write (#894).
/// False, having done nothing, for any other write: the caller propagates
/// it as before. Out of line: only an observed write calls it, and inlined
/// it changed how the writes nothing observes are compiled (#867).
#[inline(never)]
pub fn write_as_it_came(ctx: &crate::commands::ctx::Ctx<'_>, name: &str, cmd: &[&[u8]]) -> bool {
    let state = ctx.repl_state;
    !ctx.aof_enabled
        && !ctx.apply_replication
        && state.stream_taps.load(Ordering::Relaxed) == 0
        && !state.is_slave()
        && state.feeds_hub()
        && script_feed::sent_as_it_came(name, cmd)
        && straight_to_the_hub(ctx, cmd)
}

/// One successful write: bump replication offset, fan out to replicas, optional AOF.
/// Skips when [`crate::commands::ctx::Ctx::apply_replication`] is true (replica applier).
/// True when a propagated write would actually be observed by anything.
///
/// [`replicate_one_write`] builds its RESP payload *before* it checks whether
/// there is a consumer, and its caller in `apply_write_side_effects` first
/// clones every argument into a `Vec<Vec<u8>>`. On a standalone master with AOF
/// off — the shape every throughput benchmark runs in — that means each write
/// allocated a vector of copies of its own arguments, encoded the full command
/// into another fresh buffer, and then dropped all of it because
/// `has_replicas || aof_enabled` was false.
///
/// This mirrors *exactly* the conditions under which `replicate_one_write` has
/// an observable effect: the offset advance, the hub propagate, the AOF append,
/// and the `repl_stream_last_db` store all live inside that same condition. When
/// this returns false the call is a no-op, so callers can skip building the
/// payload at all.
///
/// Kept next to `replicate_one_write` deliberately — if that function ever grows
/// an effect outside the `has_replicas || aof_enabled` branch, this predicate
/// has to grow with it.
#[inline]
pub fn write_is_observed(ctx: &crate::commands::ctx::Ctx<'_>) -> bool {
    if ctx.apply_replication {
        // A write arriving from the master still has exactly one observer: this
        // node's own AOF. Without this, a replica applied its master's stream
        // and logged none of it, so its AOF stayed empty for as long as it was
        // a replica — and promoting it produced a node that looked durable and
        // had nothing on disk to recover from.
        //
        // `aof_enabled` is false for AOF replay (which also sets this flag), so
        // replay still cannot write back into the log it is reading.
        //
        // A backup being taken on this replica is an observer too.
        return ctx.aof_enabled || ctx.repl_state.stream_taps.load(Ordering::Relaxed) > 0;
    }
    if ctx.repl_state.is_slave() {
        // Replicas only re-emit into their own AOF; they never propagate onward.
        return ctx.aof_enabled || ctx.repl_state.stream_taps.load(Ordering::Relaxed) > 0;
    }
    ctx.aof_enabled
        || ctx.repl_state.feeds_hub()
        || ctx.repl_state.stream_taps.load(Ordering::Relaxed) > 0
}

pub fn replicate_one_write(ctx: &crate::commands::ctx::Ctx<'_>, parts: &[Vec<u8>]) {
    // Two cases end at this node's own AOF and go no further:
    //
    // * `apply_replication` — a write handed to us by our master. It must not
    //   be forwarded, and must not advance `repl_offset`: the stream reader
    //   owns that counter, deriving it from bytes actually received. Counting
    //   it twice would make this replica ACK an offset its master never sent,
    //   breaking `WAIT`.
    // * `is_slave` with a client writing directly to the replica — same
    //   reasoning, different origin.
    let tapped = ctx.repl_state.stream_taps.load(Ordering::Relaxed) > 0;
    let local_aof_only = ctx.apply_replication || ctx.repl_state.is_slave();
    if local_aof_only {
        let payloads = in_db_for_stream(ctx.repl_state, *ctx.selected_db, parts).0;
        // A replica has no replicas of its own to forward to, but a backup
        // being taken on it reads the same stream.
        if tapped {
            for payload in &payloads {
                ctx.repl_state.feed_taps(payload);
            }
        }
        if ctx.aof_enabled {
            // Part of a transaction its master sent, applied as one: see
            // `PropagationGroup`.
            note_group_write(true);
            append_to_own_aof(ctx, parts, payloads);
        } else if tapped {
            advance_stream_db(ctx);
        }
        return;
    }

    // "Has replicas" in the sense that matters here: the hub wants the write
    // — for a replica, or for the backlog a replica may come back to.
    let has_replicas = ctx.repl_state.feeds_hub();
    if !has_replicas && !ctx.aof_enabled && !tapped {
        return;
    }
    if has_replicas && !ctx.aof_enabled && !tapped && straight_to_the_hub(ctx, parts) {
        return;
    }
    let payloads = in_db_for_stream(ctx.repl_state, *ctx.selected_db, parts).0;
    // One thread-local read, for a write that is not part of a transaction
    // or a script.
    let grouped = in_group();
    if grouped {
        note_group_write(ctx.aof_enabled);
    }

    // The command is the last payload; a `SELECT` may come first.
    let marked = ctx.aof_enabled && crate::vector::quant::carries_quant_option(parts);
    let count = payloads.len();
    for (n, payload_bytes) in payloads.into_iter().enumerate() {
        if tapped {
            ctx.repl_state.feed_taps(&payload_bytes);
        }
        let mut raw_opt = Some(payload_bytes);
        let enc_len = raw_opt.as_ref().expect("just encoded").len() as u64;
        if grouped && has_replicas {
            // Into the stream with the rest of the group, when it ends.
            GROUP_STREAM.with(|stream| {
                stream
                    .borrow_mut()
                    .extend_from_slice(raw_opt.as_ref().expect("just encoded"))
            });
        } else {
            // Counted, then appended: `straight_to_the_hub` does the two the
            // other way round, and says why both are one step to a cut.
            ctx.repl_state
                .repl_offset
                .fetch_add(enc_len, Ordering::Relaxed);
            if has_replicas {
                // Copied into the hub's run of writes: the AOF's record can
                // be this buffer itself.
                append_to_stream(ctx.hub_tx, raw_opt.as_ref().expect("just encoded"));
            }
        }
        if ctx.aof_enabled {
            let mut record = raw_opt.take().expect("encoded for AOF path");
            // In the same record, so no crash separates them. AOF only.
            if marked && n + 1 == count {
                record.extend_from_slice(crate::aof::VSET_QUANT_MARKER);
            }
            crate::aof::AOF_WRITTEN
                .fetch_add(record.len() as u64, std::sync::atomic::Ordering::Relaxed);
            crate::aof::queue_record(ctx.aof_tx, record);
        }
    }
    // Only advance after bytes are emitted: writes that ran with no replicas must not
    // consume the implicit `SELECT`, or the first observer would miss `{select *}` on stream.
    advance_stream_db(ctx);
}

/// The commands `feeds`, which stand for the one write `name` that has just
/// run (`script_feed::commands_for_propagation`). A `SORT` sent as the list
/// it stored is two, and a `CMS.INCRBY` that adds and takes away is two or
/// more: between a `MULTI` and an `EXEC`, so that no reader of a replica, and
/// no replay of an AOF cut short, finds the key between them.
#[inline(never)]
pub fn replicate_feeds(ctx: &crate::commands::ctx::Ctx<'_>, name: &str, feeds: &[Vec<Vec<u8>>]) {
    let _whole = (feeds.len() > 1 && matches!(name, "SORT" | "CMS.INCRBY"))
        .then(|| PropagationGroup::begin(ctx.repl_state, ctx.hub_tx, ctx.aof_tx));
    for parts in feeds {
        replicate_one_write(ctx, parts);
    }
}

/// Hand something other than a write — a `PUBLISH` — to replicas: now, or,
/// inside a transaction or a script, in its place among the group's writes.
pub fn propagate_in_order(repl_state: &ReplState, hub_tx: &HubTx, payload: Vec<u8>) {
    if in_group() {
        GROUP_STREAM.with(|stream| stream.borrow_mut().extend_from_slice(&payload));
        return;
    }
    repl_state
        .repl_offset
        .fetch_add(payload.len() as u64, Ordering::Relaxed);
    propagate(hub_tx, payload);
}

// ── Transactions and scripts in the stream ─────────────────────────────────
//
// On the master an `EXEC` is one step: it holds the command gate alone, so no
// client sees half of it. Its writes used to reach replicas, and the AOF, as
// one command after another. A replica applying them one by one showed its
// readers half a transfer for as long as the second half took to arrive, and
// a process killed while the AOF held half of them replayed half (#172).
//
// So, as in Redis, the writes of a transaction — and of a script, which is
// one step in the same way — go into the stream between a `MULTI` and an
// `EXEC`. A replica keeps what follows a `MULTI` until the `EXEC` has
// arrived, then applies it as one step (`replica_client`); an AOF replay
// drops a `MULTI` whose `EXEC` never made it to the file (`aof::replay_aof`).
//
// As in Redis 7, only a group that writes twice or more is wrapped: one
// write is one step already. A group that writes nothing sends nothing.
//
// What the group puts in the stream is held until it ends and handed to the
// hub as one piece, as its AOF records are (`aof::RecordGroup`). Sent as it
// was made, it could be split by what other threads put in the stream
// meanwhile: the hub's heartbeat, a slot migration's deletes — and, with
// scripts running beside each other by hash tag (`tag_locks`), another
// script's writes, whose own `MULTI` would then land inside this one. Holding
// it back changes no order that matters: no other command touches the
// group's keys until it ends — an `EXEC` runs alone, a script beside others
// holds its tag.
//
// The stream's taps (a backup, a slot migration) still get each write as it
// is made, without the `MULTI` and `EXEC`: a migration reads one command per
// piece, and a backup's file is replayed whole, by itself.

/// `MULTI` and `EXEC` as they go into the stream and the AOF.
pub(crate) const MULTI_RECORD: &[u8] = b"*1\r\n$5\r\nMULTI\r\n";
pub(crate) const EXEC_RECORD: &[u8] = b"*1\r\n$4\r\nEXEC\r\n";

/// What an open [`PropagationGroup`] has written so far.
#[derive(Default)]
struct GroupState {
    writes: u32,
    /// Its `MULTI` is at the front of its part of the stream.
    stream_wrapped: bool,
    /// Its `MULTI` is at the front of the AOF records held for it.
    aof_wrapped: bool,
}

thread_local! {
    /// Whether this thread has a [`PropagationGroup`] open: the one thing a
    /// write that is not in one has to read.
    static IN_GROUP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static GROUP: std::cell::RefCell<GroupState> = const {
        std::cell::RefCell::new(GroupState { writes: 0, stream_wrapped: false, aof_wrapped: false })
    };
    /// The group's part of the replication stream, sent when it ends. Empty
    /// when nothing it wrote is for the hub.
    static GROUP_STREAM: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[inline]
fn in_group() -> bool {
    IN_GROUP.with(|g| g.get())
}

/// Whether this thread runs a script or a transaction (a propagation group
/// is open): what it calls was admitted with it, and is not refused on its
/// own (`aof::refused_while_failing`).
pub(crate) fn in_propagation_group() -> bool {
    in_group()
}

/// Count a write of the open group, if one is open. At the second, the group
/// becomes a transaction: its `MULTI` goes in front of the first.
#[inline]
fn note_group_write(aof: bool) {
    if !in_group() {
        return;
    }
    GROUP.with(|group| {
        let mut group = group.borrow_mut();
        group.writes += 1;
        if group.writes != 2 {
            return;
        }
        GROUP_STREAM.with(|stream| {
            let mut stream = stream.borrow_mut();
            if !stream.is_empty() {
                stream.splice(0..0, MULTI_RECORD.iter().copied());
                group.stream_wrapped = true;
            }
        });
        if aof && crate::aof::put_in_front_of_group(MULTI_RECORD) {
            crate::aof::AOF_WRITTEN.fetch_add(MULTI_RECORD.len() as u64, Ordering::Relaxed);
            group.aof_wrapped = true;
        }
    });
}

/// The writes of one transaction or script, as one step to replicas and the
/// AOF: its part of the stream handed to the hub as one piece when it ends,
/// its AOF records queued as one (an [`crate::aof::RecordGroup`]), and both
/// wrapped in `MULTI` ... `EXEC` when it wrote more than once.
///
/// Open it where the transaction or script starts, holding what makes it one
/// step on this node — the command gate alone, or the script's tag; the write
/// gate — and let it be dropped before they are. A group opened inside
/// another (a script queued in a transaction) is part of that one.
pub struct PropagationGroup<'a> {
    repl_state: &'a ReplState,
    hub_tx: &'a HubTx,
    aof_tx: &'a dyn crate::commands::ctx::AofSender,
    /// False for a group opened inside another.
    outermost: bool,
    /// Dropped after [`Drop::drop`] has queued the `EXEC`: the records go
    /// to the AOF with it.
    _records: crate::aof::RecordGroup<'a>,
    /// Its state is this thread's.
    _not_send: std::marker::PhantomData<*const ()>,
}

impl<'a> PropagationGroup<'a> {
    pub fn begin(
        repl_state: &'a ReplState,
        hub_tx: &'a HubTx,
        aof_tx: &'a dyn crate::commands::ctx::AofSender,
    ) -> Self {
        let outermost = !IN_GROUP.with(|g| g.replace(true));
        PropagationGroup {
            repl_state,
            hub_tx,
            aof_tx,
            outermost,
            _records: crate::aof::RecordGroup::begin(aof_tx),
            _not_send: std::marker::PhantomData,
        }
    }
}

impl Drop for PropagationGroup<'_> {
    fn drop(&mut self) {
        if !self.outermost {
            return;
        }
        IN_GROUP.with(|g| g.set(false));
        let group = GROUP.with(|g| std::mem::take(&mut *g.borrow_mut()));
        if group.aof_wrapped {
            crate::aof::AOF_WRITTEN.fetch_add(EXEC_RECORD.len() as u64, Ordering::Relaxed);
            crate::aof::queue_record(self.aof_tx, EXEC_RECORD.to_vec());
        }
        let mut stream = GROUP_STREAM.with(|s| std::mem::take(&mut *s.borrow_mut()));
        if !stream.is_empty() {
            if group.stream_wrapped {
                stream.extend_from_slice(EXEC_RECORD);
            }
            self.repl_state
                .repl_offset
                .fetch_add(stream.len() as u64, Ordering::Relaxed);
            propagate(self.hub_tx, stream);
        }
    }
}

// Propagate a write made by the server itself rather than by a client's
/// command — a slot migration deleting the keys it has moved away, say —
/// to replicas, taps and the AOF, as [`replicate_one_write`] does for a
/// command. Call it holding the write gate, with the store already changed.
///
/// A replica originates nothing: its master tells it what to delete.
pub fn replicate_from_background(
    repl_state: &ReplState,
    hub_tx: &HubTx,
    db: usize,
    parts: &[Vec<u8>],
) {
    if repl_state.is_slave() {
        return;
    }
    let aof = crate::aof::AOF_ENABLED.load(Ordering::Relaxed);
    let has_replicas = repl_state.feeds_hub();
    let tapped = repl_state.stream_taps.load(Ordering::Relaxed) > 0;
    if !aof && !has_replicas && !tapped {
        return;
    }

    for payload in repl_state.encode_for_stream(db, parts) {
        repl_state
            .repl_offset
            .fetch_add(payload.len() as u64, Ordering::Relaxed);
        if tapped {
            repl_state.feed_taps(&payload);
        }
        if has_replicas {
            append_to_stream(hub_tx, &payload);
        }
        if aof {
            crate::aof::AOF_WRITTEN.fetch_add(payload.len() as u64, Ordering::Relaxed);
            crate::aof::send_to_global_writer(payload);
        }
    }
    repl_state
        .repl_stream_last_db
        .store(db as u64, Ordering::Relaxed);
}

/// A key this master has expired in database `db`: `parts`, its `DEL` (or
/// `UNLINK`), to replicas, taps and the AOF, as the write that deleted it
/// (see `expiry`). As [`replicate_from_background`], but also from inside a
/// command: in a transaction or a script it goes with the group's writes,
/// where it was made, and to the AOF through the group's records.
///
/// Call it holding the write gate and the key's place in the order of
/// writes (`expiry::order`), with the key already gone. A replica
/// propagates nothing: its master tells it what expired.
pub fn replicate_expired(repl_state: &ReplState, hub_tx: &HubTx, db: usize, parts: &[Vec<u8>]) {
    if repl_state.is_slave() {
        return;
    }
    let aof = crate::aof::AOF_ENABLED.load(Ordering::Relaxed);
    let has_replicas = repl_state.feeds_hub();
    let tapped = repl_state.stream_taps.load(Ordering::Relaxed) > 0;
    if !aof && !has_replicas && !tapped {
        return;
    }
    let grouped = in_group();
    if grouped {
        note_group_write(aof);
    }
    // One AOF record: a `SELECT` and the `DEL` it qualifies must not be
    // separable by a crash.
    let mut record = Vec::new();
    let (payloads, now_in) = in_db_for_stream(repl_state, db, parts);
    for payload in payloads {
        if tapped {
            repl_state.feed_taps(&payload);
        }
        if aof {
            record.extend_from_slice(&payload);
        }
        if grouped && has_replicas {
            GROUP_STREAM.with(|stream| stream.borrow_mut().extend_from_slice(&payload));
        } else {
            repl_state
                .repl_offset
                .fetch_add(payload.len() as u64, Ordering::Relaxed);
            if has_replicas {
                propagate(hub_tx, payload);
            }
        }
    }
    if aof {
        crate::aof::AOF_WRITTEN.fetch_add(record.len() as u64, Ordering::Relaxed);
        crate::aof::queue_record(&crate::commands::ctx::GlobalAofSender, record);
    }
    repl_state
        .repl_stream_last_db
        .store(now_in as u64, Ordering::Relaxed);
}

/// `parts`, a write of database `db`, encoded for the write stream; and the
/// database the stream is in after it.
///
/// Written for expiry first, and as true of a key evicted, or of the
/// documents `FT.DROPINDEX ... DD` deletes, in another database: those are
/// written in the key's database whichever one the client has selected
/// (`eviction`, `vector::propagate_in_db`), and were sent as a `SELECT` and
/// the command, with the stream then taken to be there (#423).
///
/// While no client has left database 0, a client's write carries no
/// `SELECT`: whether it needs one is read from `repl_stream_last_db` before
/// it is sent ([`ReplState::encode_for_stream`]). A key can be in another
/// database all the same (`MOVE`, `COPY ... DB`, `SWAPDB`, a dataset
/// loaded), and expiry deletes it beside those writes. Sent as a `SELECT`
/// and a `DEL`, with the stream then taken to be in the key's database, a
/// write that read 0 meanwhile went after the `SELECT` and was applied in
/// the key's database by the replica and by a replay of the AOF; and as it
/// stored 0 after, every write of database 0 from then on was too (3,300
/// keys deleted on the master stayed on its replica in 8 s of six clients
/// writing). So the deletion goes in one piece that goes back to 0, which
/// leaves the stream where those writes take it to be.
fn in_db_for_stream(repl_state: &ReplState, db: usize, parts: &[Vec<u8>]) -> (Vec<Vec<u8>>, usize) {
    if db == 0 || repl_state.several_databases.load(Ordering::Relaxed) {
        return (repl_state.encode_for_stream(db, parts), db);
    }
    let select = |db: usize| {
        crate::resp::write::encode_resp_command(&[b"SELECT".to_vec(), db.to_string().into_bytes()])
    };
    let mut piece = select(db);
    piece.extend_from_slice(&crate::resp::write::encode_resp_command(parts));
    piece.extend_from_slice(&select(0));
    (vec![piece], 0)
}

/// Append an already-encoded write to this node's own AOF and stop.
///
/// Used by both nodes that must log without forwarding: a replica applying its
/// master's stream, and a client writing directly to a replica. Neither touches
/// `repl_offset` (the stream reader owns it) or the hub (nothing downstream).
///
/// `payloads` already carries any `SELECT` the db switch required, built by the
/// caller against `repl_stream_last_db` — which here tracks the last db written
/// to *the AOF*, since that is the only stream this node emits.
fn append_to_own_aof(
    ctx: &crate::commands::ctx::Ctx<'_>,
    parts: &[Vec<u8>],
    payloads: Vec<Vec<u8>>,
) {
    // One record, not one per payload: a `SELECT` and the write it qualifies
    // must not be separable by a crash, or replay applies the write to
    // whichever db happened to be selected.
    let mut combined = Vec::new();
    for p in payloads {
        combined.extend_from_slice(&p);
    }
    // `parts` as applied: options a non-keeping master sent are gone already.
    if crate::vector::quant::carries_quant_option(parts) {
        combined.extend_from_slice(crate::aof::VSET_QUANT_MARKER);
    }
    crate::aof::AOF_WRITTEN.fetch_add(combined.len() as u64, Ordering::Relaxed);
    crate::aof::queue_record(ctx.aof_tx, combined);
    advance_stream_db(ctx);
}

/// Record which db the emitted stream is now positioned on, so the next write
/// only pays for a `SELECT` when it actually changes.
fn advance_stream_db(ctx: &crate::commands::ctx::Ctx<'_>) {
    // Before any client has left database 0, a write of another went in
    // one piece that goes back to 0 (`in_db_for_stream`).
    let db = if *ctx.selected_db != 0 && !ctx.repl_state.several_databases.load(Ordering::Relaxed) {
        0
    } else {
        *ctx.selected_db
    };
    ctx.repl_state
        .repl_stream_last_db
        .store(db as u64, Ordering::Relaxed);
}

/// Returns true if this command name mutates state and must be
/// propagated to replicas. Read-only commands are not propagated.
///
/// Dispatches on length before comparing any bytes. rustc lowers a flat
/// `matches!` over string literals to a chain of equality tests, so the *miss*
/// case — every read command, evaluated on every single dispatch via
/// `command_mutates_for_replication` — used to walk all 139 entries before
/// returning false. Bucketing by length turns that into a jump on `len()` plus a
/// handful of comparisons; `GET` now tests against 2 candidates instead of 139.
///
/// The buckets are generated from the flat list, and
/// `is_write_command_matches_reference` asserts the two agree on every name, so
/// a command cannot be silently dropped or added when this is edited.
#[inline]
pub fn is_write_command(name: &str) -> bool {
    match name.len() {
        3 => matches!(name, "DEL" | "SET"),
        4 => matches!(
            name,
            "COPY"
                | "DECR"
                | "HDEL"
                | "HSET"
                | "INCR"
                | "LPOP"
                | "LREM"
                | "LSET"
                | "MOVE"
                | "MSET"
                | "RPOP"
                | "SADD"
                | "SORT"
                | "SPOP"
                | "SREM"
                | "VADD"
                | "VREM"
                | "XACK"
                | "XADD"
                | "XDEL"
                | "ZADD"
                | "ZREM"
        ),
        5 => matches!(
            name,
            "ARDEL"
                | "ARSET"
                | "BITOP"
                | "BLPOP"
                | "BRPOP"
                | "DELEX"
                | "GETEX"
                | "HMSET"
                | "LMOVE"
                | "LMPOP"
                | "LPUSH"
                | "LTRIM"
                | "PFADD"
                | "RPUSH"
                | "SETEX"
                | "SETNX"
                | "SMOVE"
                | "XNACK"
                | "XTRIM"
                | "ZMOVE"
                | "ZMPOP"
        ),
        6 => {
            matches!(
                name,
                "APPEND"
                    | "BF.ADD"
                    | "ARMSET"
                    | "ARRING"
                    | "ARSEEK"
                    | "BLMOVE"
                    | "BLMPOP"
                    | "BZMOVE"
                    | "BZMPOP"
                    | "DECRBY"
                    | "EXPIRE"
                    | "GEOADD"
                    | "GETDEL"
                    | "GETSET"
                    | "HGETEX"
                    | "HSETEX"
                    | "HSETNX"
                    | "INCRBY"
                    | "INCREX"
                    | "LMOVEM"
                    | "LPUSHX"
                    | "MSETEX"
                    | "MSETNX"
                    | "PSETEX"
                    | "RENAME"
                    | "RPUSHX"
                    | "SADDEX"
                    | "SELECT"
                    | "SETBIT"
                    | "SWAPDB"
                    | "TS.ADD"
                    | "TS.DEL"
                    | "UNLINK"
                    | "XCLAIM"
                    | "XDELEX"
                    | "XGROUP"
                    | "XSETID"
            ) || (matches!(name.as_bytes()[0], b'C') && matches!(name, "CF.ADD" | "CF.DEL"))
        }
        7 => matches!(
            name,
            "BF.MADD"
                | "FLUSHDB"
                | "HEXPIRE"
                | "HGETDEL"
                | "HINCRBY"
                | "HIMPORT"
                | "LINSERT"
                | "PERSIST"
                | "PEXPIRE"
                | "PFDEBUG"
                | "PFMERGE"
                | "RESTORE"
                | "SEXPIRE"
                | "TS.MADD"
                | "XACKDEL"
                | "XCFGSET"
                | "BLMOVEM"
                | "ZINCRBY"
                | "ZPOPMAX"
                | "ZPOPMIN"
        ),
        8 => {
            matches!(
                name,
                "ARINSERT"
                    | "BITFIELD"
                    | "BZPOPMAX"
                    | "BZPOPMIN"
                    | "EXPIREAT"
                    | "FLUSHALL"
                    | "FT.ALTER"
                    | "HPERSIST"
                    | "HPEXPIRE"
                    | "JSON.DEL"
                    | "JSON.SET"
                    | "RENAMENX"
                    | "SETRANGE"
                    | "SPERSIST"
                    | "SPEXPIRE"
                    | "TS.ALTER"
                    | "VSETATTR"
            ) || (matches!(name.as_bytes()[0], b'C' | b'T')
                && matches!(name, "CF.ADDNX" | "TOPK.ADD"))
        }
        9 => {
            matches!(
                name,
                "BF.INSERT"
                    | "FT.CREATE"
                    | "HEXPIREAT"
                    | "JSON.MSET"
                    | "PEXPIREAT"
                    | "RPOPLPUSH"
                    | "SEXPIREAT"
                    | "TS.CREATE"
                    | "TS.DECRBY"
                    | "TS.INCRBY"
            ) || (matches!(name.as_bytes()[0], b'C') && matches!(name, "CF.INSERT" | "CMS.MERGE"))
        }
        10 => {
            matches!(
                name,
                "ARDELRANGE"
                    | "BF.RESERVE"
                    | "BRPOPLPUSH"
                    | "FT.DICTADD"
                    | "FT.DICTDEL"
                    | "HPEXPIREAT"
                    | "JSON.CLEAR"
                    | "JSON.MERGE"
                    | "SDIFFSTORE"
                    | "SPEXPIREAT"
                    | "XAUTOCLAIM"
                    | "XREADGROUP"
                    | "ZDIFFSTORE"
            ) || (matches!(name.as_bytes()[0], b'C')
                && matches!(name, "CF.COMPACT" | "CF.RESERVE" | "CMS.INCRBY"))
        }
        11 => {
            matches!(
                name,
                "FT.ALIASADD"
                    | "FT.ALIASDEL"
                    | "INCRBYFLOAT"
                    | "JSON.ARRPOP"
                    | "JSON.FORGET"
                    | "JSON.OBJDEL"
                    | "JSON.TOGGLE"
                    | "SINTERSTORE"
                    | "SUNIONSTORE"
                    | "XIDMPRECORD"
                    | "ZINTERSTORE"
                    | "ZMOVEMEMBER"
                    | "ZRANGESTORE"
                    | "ZUNIONSTORE"
            ) || (matches!(name.as_bytes()[0], b'C' | b'T')
                && matches!(name, "CF.INSERTNX" | "TDIGEST.ADD" | "TOPK.INCRBY"))
        }
        12 => {
            matches!(
                name,
                "BF.LOADCHUNK" | "FT.DROPINDEX" | "FT.SYNUPDATE" | "HINCRBYFLOAT" | "JSON.ARRTRIM"
            ) || (matches!(name.as_bytes()[0], b'C' | b'T')
                && matches!(name, "CF.LOADCHUNK" | "TOPK.RESERVE"))
        }
        13 => {
            matches!(name, "TS.CREATERULE" | "TS.DELETERULE")
                || (matches!(name.as_bytes()[0], b'C' | b'T')
                    && matches!(name, "CMS.INITBYDIM" | "TDIGEST.MERGE" | "TDIGEST.RESET"))
        }
        14 => {
            matches!(
                name,
                "FT.ALIASUPDATE"
                    | "GEOSEARCHSTORE"
                    | "JSON.ARRAPPEND"
                    | "JSON.ARRINSERT"
                    | "JSON.NUMINCRBY"
                    | "JSON.NUMMULTBY"
                    | "JSON.STRAPPEND"
                    | "ZREMRANGEBYLEX"
            ) || (matches!(name.as_bytes()[0], b'C' | b'T')
                && matches!(name, "CMS.INITBYPROB" | "TDIGEST.CREATE"))
        }
        15 => name == "ZREMRANGEBYRANK",
        16 => name == "ZREMRANGEBYSCORE",
        _ => false,
    }
}

/// The flat list this function's buckets are derived from, kept as the
/// authoritative reference for the equivalence test below.
/// The write-command names, for the bucketing equivalence test.
#[cfg(test)]
pub(crate) const WRITE_COMMANDS_FOR_TEST: &[&str] = &[
    "APPEND",
    "ARDEL",
    "ARDELRANGE",
    "ARINSERT",
    "ARMSET",
    "ARRING",
    "ARSEEK",
    "ARSET",
    "BF.ADD",
    "BF.INSERT",
    "BF.LOADCHUNK",
    "BF.MADD",
    "BF.RESERVE",
    "BITFIELD",
    "BITOP",
    "BLMOVE",
    "BLMOVEM",
    "BLMPOP",
    "BLPOP",
    "BRPOP",
    "BRPOPLPUSH",
    "BZMOVE",
    "BZMPOP",
    "BZPOPMAX",
    "BZPOPMIN",
    "CMS.INCRBY",
    "CMS.INITBYDIM",
    "CMS.INITBYPROB",
    "CMS.MERGE",
    "CF.ADD",
    "CF.ADDNX",
    "CF.COMPACT",
    "CF.DEL",
    "CF.INSERT",
    "CF.INSERTNX",
    "CF.LOADCHUNK",
    "CF.RESERVE",
    "COPY",
    "DECR",
    "DECRBY",
    "DEL",
    "DELEX",
    "EXPIRE",
    "EXPIREAT",
    "FLUSHALL",
    "FLUSHDB",
    "FT.ALIASADD",
    "FT.ALIASDEL",
    "FT.ALIASUPDATE",
    "FT.ALTER",
    "FT.CREATE",
    "FT.DICTADD",
    "FT.DICTDEL",
    "FT.DROPINDEX",
    "FT.SYNUPDATE",
    "GEOADD",
    "GEOSEARCHSTORE",
    "GETDEL",
    "GETEX",
    "GETSET",
    "HDEL",
    "HEXPIRE",
    "HEXPIREAT",
    "HGETDEL",
    "HGETEX",
    "HIMPORT",
    "HINCRBY",
    "HINCRBYFLOAT",
    "HMSET",
    "HPERSIST",
    "HPEXPIRE",
    "HPEXPIREAT",
    "HSET",
    "HSETEX",
    "HSETNX",
    "INCR",
    "INCRBY",
    "INCRBYFLOAT",
    "INCREX",
    "JSON.ARRAPPEND",
    "JSON.ARRINSERT",
    "JSON.ARRPOP",
    "JSON.ARRTRIM",
    "JSON.CLEAR",
    "JSON.DEL",
    "JSON.FORGET",
    "JSON.MERGE",
    "JSON.MSET",
    "JSON.NUMINCRBY",
    "JSON.NUMMULTBY",
    "JSON.OBJDEL",
    "JSON.SET",
    "JSON.STRAPPEND",
    "JSON.TOGGLE",
    "LINSERT",
    "LMOVE",
    "LMOVEM",
    "LMPOP",
    "LPOP",
    "LPUSH",
    "LPUSHX",
    "LREM",
    "LSET",
    "LTRIM",
    "MOVE",
    "MSET",
    "MSETEX",
    "MSETNX",
    "PERSIST",
    "PEXPIRE",
    "PEXPIREAT",
    "PFADD",
    "PFDEBUG",
    "PFMERGE",
    "PSETEX",
    "RENAME",
    "RENAMENX",
    "RESTORE",
    "RPOP",
    "RPOPLPUSH",
    "RPUSH",
    "RPUSHX",
    "SADD",
    "SADDEX",
    "SDIFFSTORE",
    "SELECT",
    "SET",
    "SETBIT",
    "SETEX",
    "SETNX",
    "SETRANGE",
    "SEXPIRE",
    "SEXPIREAT",
    "SINTERSTORE",
    "SMOVE",
    "SORT",
    "SPERSIST",
    "SPEXPIRE",
    "SPEXPIREAT",
    "SPOP",
    "SREM",
    "SUNIONSTORE",
    "SWAPDB",
    "TOPK.ADD",
    "TOPK.INCRBY",
    "TOPK.RESERVE",
    "TDIGEST.ADD",
    "TDIGEST.CREATE",
    "TDIGEST.MERGE",
    "TDIGEST.RESET",
    "TS.ADD",
    "TS.ALTER",
    "TS.CREATE",
    "TS.CREATERULE",
    "TS.DECRBY",
    "TS.DEL",
    "TS.DELETERULE",
    "TS.INCRBY",
    "TS.MADD",
    "UNLINK",
    "VADD",
    "VREM",
    "VSETATTR",
    "XACK",
    "XACKDEL",
    "XADD",
    "XAUTOCLAIM",
    "XCFGSET",
    "XIDMPRECORD",
    "XCLAIM",
    "XDEL",
    "XDELEX",
    "XGROUP",
    "XNACK",
    "XREADGROUP",
    "XSETID",
    "XTRIM",
    "ZADD",
    "ZDIFFSTORE",
    "ZINCRBY",
    "ZINTERSTORE",
    "ZMOVE",
    "ZMOVEMEMBER",
    "ZMPOP",
    "ZPOPMAX",
    "ZPOPMIN",
    "ZRANGESTORE",
    "ZREM",
    "ZREMRANGEBYLEX",
    "ZREMRANGEBYRANK",
    "ZREMRANGEBYSCORE",
    "ZUNIONSTORE",
];

#[cfg(test)]
fn is_write_command_reference(name: &str) -> bool {
    matches!(
        name,
        // Bloom filters
        "BF.RESERVE" | "BF.ADD" | "BF.MADD" | "BF.INSERT" | "BF.LOADCHUNK" |
        "CMS.INCRBY" | "CMS.INITBYDIM" | "CMS.INITBYPROB" | "CMS.MERGE" |
        "TOPK.ADD" | "TOPK.INCRBY" | "TOPK.RESERVE" |
        "CF.ADD" | "CF.ADDNX" | "CF.COMPACT" | "CF.DEL" | "CF.INSERT" | "CF.INSERTNX" | "CF.LOADCHUNK" | "CF.RESERVE" |
        "TDIGEST.ADD" | "TDIGEST.CREATE" | "TDIGEST.MERGE" | "TDIGEST.RESET" |
        // Strings
        "SET" | "SETNX" | "SETEX" | "PSETEX" | "MSET" | "MSETNX" | "GETSET" |
        "GETDEL" | "GETEX" | "APPEND" | "INCR" | "DECR" | "INCRBY" | "DECRBY" |
        "INCRBYFLOAT" | "SETRANGE" | "INCREX" |
        // Redis 8.4 string commands. These executed on the master but were in
        // neither list, so they never reached a replica or the AOF.
        "DELEX" | "MSETEX" |
        // Keys / generics
        "DEL" | "UNLINK" | "EXPIRE" | "PEXPIRE" | "EXPIREAT" | "PEXPIREAT" |
        "PERSIST" | "RESTORE" | "RENAME" | "RENAMENX" | "COPY" | "MOVE" | "SWAPDB" | "SORT" |
        // Lists
        "LPUSH" | "RPUSH" | "LPUSHX" | "RPUSHX" | "LPOP" | "RPOP" |
        "LSET" | "LINSERT" | "LREM" | "LTRIM" | "LMOVE" | "RPOPLPUSH" |
        "LMPOP" | "BLPOP" | "BRPOP" | "BLMOVE" | "BLMPOP" | "BRPOPLPUSH" |
        "LMOVEM" | "BLMOVEM" |
        // Sets
        "SADD" | "SREM" | "SPOP" | "SMOVE" | "SUNIONSTORE" | "SINTERSTORE" |
        "SDIFFSTORE" |
        // Set member expiry (Redis 8.12)
        "SEXPIRE" | "SPEXPIRE" | "SEXPIREAT" | "SPEXPIREAT" | "SPERSIST" | "SADDEX" |
        // Sorted sets
        "ZADD" | "ZREM" | "ZINCRBY" | "ZPOPMIN" | "ZPOPMAX" | "ZRANGESTORE" |
        "ZDIFFSTORE" | "ZUNIONSTORE" | "ZINTERSTORE" | "ZMPOP" | "BZMPOP" |
        "BZPOPMIN" | "BZPOPMAX" | "ZMOVE" | "BZMOVE" | "ZMOVEMEMBER" |
        "ZREMRANGEBYLEX" | "ZREMRANGEBYRANK" | "ZREMRANGEBYSCORE" |
        // Hashes
        "HSET" | "HMSET" | "HSETNX" | "HDEL" | 
        "HINCRBY" | "HINCRBYFLOAT" | "HEXPIRE" | "HPEXPIRE" | "HEXPIREAT" | "HPEXPIREAT" | "HPERSIST" |
        "HGETDEL" | "HGETEX" | "HSETEX" | "HIMPORT" |
        // Streams. The claim/read-group commands are here because they move
        // entries between consumers' pending lists — state a promoted replica
        // has to have, or a failover silently reassigns or redelivers work.
        "XADD" | "XDEL" | "XTRIM" | "XSETID" | "XGROUP" | "XACK" | "XDELEX" |
        "XNACK" | "XACKDEL" | "XCFGSET" | "XIDMPRECORD" | "XCLAIM" | "XAUTOCLAIM" | "XREADGROUP" |
        // JSON
        "JSON.SET" | "JSON.DEL" | "JSON.MSET" | "JSON.NUMINCRBY" |
        "JSON.NUMMULTBY" | "JSON.STRAPPEND" | "JSON.ARRAPPEND" | "JSON.ARRINSERT" |
        "JSON.ARRPOP" | "JSON.ARRTRIM" | "JSON.OBJDEL" | "JSON.CLEAR" |
        "JSON.TOGGLE" | "JSON.MERGE" | "JSON.FORGET" |
        // TimeSeries
        "TS.ADD" | "TS.MADD" | "TS.INCRBY" | "TS.DECRBY" | "TS.CREATE" |
        "TS.DEL" | "TS.ALTER" | "TS.CREATERULE" | "TS.DELETERULE" |
        // Vector sets
        "VADD" | "VREM" | "VSETATTR" |
        // FT (index mutations)
        "FT.CREATE" | "FT.ALTER" | "FT.DROPINDEX" | "FT.ALIASADD" |
        "FT.ALIASDEL" | "FT.ALIASUPDATE" | "FT.SYNUPDATE" |
        "FT.DICTADD" | "FT.DICTDEL" |
        // Bitmaps / HLL / Geo
        "SETBIT" | "BITOP" | "BITFIELD" | "PFADD" | "PFDEBUG" | "PFMERGE" |
        "GEOADD" | "GEOSEARCHSTORE" |
        // Arrays (Redis 8.8). ARSEEK counts as a write: it moves the insert
        // cursor, which is persisted state a replica must mirror or its
        // ARINSERT/ARNEXT would diverge from the master's.
        "ARSET" | "ARMSET" | "ARDEL" | "ARDELRANGE" | "ARINSERT" | "ARRING" |
        "ARSEEK" |
        // Persistence (master still propagates these)
        "FLUSHDB" | "FLUSHALL" | "SELECT"
    )
}

/// Redis's reply to `WAIT` on a replica.
pub const WAIT_ON_REPLICA: &[u8] = b"-ERR WAIT cannot be used with replica instances. Please also \
    note that since Redis 4.0 if a replica is configured to be writable (which is not the \
    default) writes to replicas are just local and are not propagated.\r\n";

/// `WAIT numreplicas timeout`'s arguments, or the error Redis gives for
/// them (#561): both integers, the timeout in milliseconds and not negative
/// (0 waits for ever). Each used to read as 0 when it was not a number, and
/// a negative timeout as 0, which waited for ever.
///
/// On a replica, `WAIT` is refused before its arguments are looked at, as
/// Redis refuses it: there is nothing it could wait for (it used to wait for
/// ever).
pub fn wait_args(cmd: &[&[u8]], on_replica: bool) -> Result<(i64, u64), Vec<u8>> {
    if cmd.len() != 3 {
        return Err(b"-ERR wrong number of arguments for 'wait' command\r\n".to_vec());
    }
    if on_replica {
        return Err(WAIT_ON_REPLICA.to_vec());
    }
    let int = crate::commands::login::strict_integer;
    let replicas =
        int(cmd[1]).ok_or_else(|| b"-ERR value is not an integer or out of range\r\n".to_vec())?;
    let timeout = int(cmd[2])
        .ok_or_else(|| b"-ERR timeout is not an integer or out of range\r\n".to_vec())?;
    if timeout < 0 {
        return Err(b"-ERR timeout is negative\r\n".to_vec());
    }
    Ok((replicas, timeout as u64))
}

/// The arguments of `WAITAOF numlocal numreplicas timeout`, read as Redis
/// reads them: `numlocal` 0 or 1, `numreplicas` not negative, `timeout` in
/// milliseconds, not negative. `cmd` has its four words.
pub fn waitaof_args(cmd: &[&[u8]]) -> Result<(i64, i64, u64), Vec<u8>> {
    let int = crate::commands::login::strict_integer;
    let numlocal =
        int(cmd[1]).ok_or_else(|| b"-ERR value is not an integer or out of range\r\n".to_vec())?;
    if !(0..=1).contains(&numlocal) {
        return Err(b"-ERR value is out of range, value must between 0 and 1\r\n".to_vec());
    }
    let numreplicas = int(cmd[2])
        .filter(|n| *n >= 0)
        .ok_or_else(|| b"-ERR value is out of range, must be positive\r\n".to_vec())?;
    let timeout = int(cmd[3])
        .ok_or_else(|| b"-ERR timeout is not an integer or out of range\r\n".to_vec())?;
    if timeout < 0 {
        return Err(b"-ERR timeout is negative\r\n".to_vec());
    }
    Ok((numlocal, numreplicas, timeout as u64))
}

/// Redis's reply to a client blocked in `WAIT` when this master becomes a
/// replica; the connection is then closed, as Redis closes it
/// (`disconnectAllBlockedClients`).
pub const UNBLOCKED_ROLE_CHANGE: &[u8] =
    b"-UNBLOCKED force unblock from blocking operation, instance state changed (master -> replica?)\r\n";

/// How a `WAIT` ended: its reply, and whether the connection is to be closed
/// once it is written.
pub struct WaitEnd {
    pub reply: Vec<u8>,
    pub close: bool,
}

/// What each replica has to have acknowledged for a `WAIT`, by replica id.
///
/// A replica counts only while it is connected (its id still registered: one
/// that reconnects comes back under a new id, and is not counted twice) and
/// online, and once it has acknowledged everything it had been sent when the
/// `WAIT` first saw it: for one there when the `WAIT` began, everything
/// written before the `WAIT`; for one that connected since, its full sync or
/// its partial resync's backlog (registered with `sent` already counting
/// it) covers those writes, and the rest is what was sent after.
///
/// Reached is judged in the replica's own acknowledged offset
/// ([`ReplicaProgress::reached`]), never assumed from where it registered:
/// a replica continued past a write it applied in its last session counts
/// for that write only once it acknowledges the offset it continued from,
/// which a replica whose acknowledgements wait for its AOF does once its
/// AOF holds it.
#[derive(Default)]
pub struct WaitTargets(std::collections::HashMap<u64, (Arc<ReplicaProgress>, u64)>);

impl WaitTargets {
    /// Bring the targets up to date with the replicas connected now, and
    /// count those that have reached theirs.
    pub fn count(&mut self, state: &ReplState) -> i64 {
        let live = state.replica_progress.lock();
        self.0.retain(|id, _| live.contains_key(id));
        for (id, p) in live.iter() {
            self.0
                .entry(*id)
                .or_insert_with(|| (Arc::clone(p), p.sent.load(Ordering::Relaxed)));
        }
        self.0
            .values()
            .filter(|(p, target)| p.state() == ReplicaState::Online && p.reached(*target))
            .count() as i64
    }
}

/// `WAIT` once its arguments are taken: the number of replicas that have
/// acknowledged everything written before it (see [`WaitTargets`]), once
/// `wanted` have, or at `timeout_ms` (0: no timeout), or when `CLIENT
/// UNBLOCK` ends it (with that number, counted then, or `-UNBLOCKED` if asked
/// for an error), as Redis answers. `wanted` of 0 or less answers at once,
/// with the number there is. Each connection loop runs this beside its own
/// watch on the client going.
///
/// The targets are made exact by a hub barrier: every write handed to the
/// hub before it has been fanned out. Between looks it sleeps until a
/// replica acknowledges, connects or goes, or this master becomes a replica
/// (which ends the wait as Redis ends it), or the time is up: nothing is
/// polled.
pub async fn wait_for_replicas(
    state: &ReplState,
    hub_tx: &HubTx,
    wanted: i64,
    timeout_ms: u64,
    mut unblocked: tokio::sync::oneshot::Receiver<crate::commands::blocking::Unblock>,
) -> WaitEnd {
    let reply = |n: i64| WaitEnd {
        reply: crate::resp::write::resp_integer(n).to_vec(),
        close: false,
    };
    // The barrier makes the targets of the replicas attached now exact. With
    // none attached there is nothing for it to make exact: a replica that
    // attaches while this waits has its target taken when it is first seen,
    // barrier or not. So no barrier then, as `EXEC` takes none for a queued
    // `WAIT` without replicas: with the backlog kept and no replica the hub
    // looks at its inbox about once a millisecond (#894), and `WAIT 0 0`
    // would wait for that.
    if !state.replica_progress.lock().is_empty() {
        let (barrier_tx, barrier_rx) = tokio::sync::oneshot::channel();
        if hub_tx.send(HubMsg::Barrier(barrier_tx)).is_ok() {
            let _ = barrier_rx.await;
        }
    }
    let mut targets = WaitTargets::default();
    let deadline = (timeout_ms > 0)
        .then(|| tokio::time::Instant::now() + std::time::Duration::from_millis(timeout_ms));
    let mut unblockable = true;
    loop {
        // Before looking, so that a change made while looking still wakes it.
        let changed = state.replicas_changed.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();

        if state.is_slave() {
            return WaitEnd {
                reply: UNBLOCKED_ROLE_CHANGE.to_vec(),
                close: true,
            };
        }
        let acked = targets.count(state);
        if acked >= wanted {
            return reply(acked);
        }
        let time_up = async {
            match deadline {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = &mut changed => {}
            () = time_up => return reply(targets.count(state)),
            how = &mut unblocked, if unblockable => match how {
                Ok(crate::commands::blocking::Unblock::Error) => {
                    return WaitEnd {
                        reply: crate::commands::blocking::UNBLOCKED.to_vec(),
                        close: false,
                    };
                }
                Ok(crate::commands::blocking::Unblock::Timeout) => {
                    return reply(targets.count(state));
                }
                // The sweep of a role change (#591), which may come before
                // the look at `is_slave` above: either ends the wait, once.
                Ok(crate::commands::blocking::Unblock::RoleChange) => {
                    return WaitEnd {
                        reply: UNBLOCKED_ROLE_CHANGE.to_vec(),
                        close: true,
                    };
                }
                Err(_) => unblockable = false,
            },
        }
    }
}

/// True if this command may not run on a read-only replica (READONLY reply).
#[inline]
pub fn is_denied_on_readonly_replica(name: &str, cmd: &[&[u8]]) -> bool {
    match name {
        // `SELECT` is in `is_write_command` so that it takes the write gate
        // like a write — the switch to writes that carry their own `SELECT`
        // is only race-free inside it (`note_database_selected`) — not
        // because it writes anything: it changes per-connection state only,
        // and is propagated to nobody (#705). Conflating "flagged a write"
        // with "a read-only replica must reject it" made every database except
        // 0 unreachable on a replica: any client configured with `db=N` sends
        // SELECT on connect and got
        // `READONLY You can't write against a read only replica.` back, so it
        // could not even read. Redis allows SELECT on a replica.
        "SELECT" => false,
        // As Redis: a script runs on a replica, and a write it makes is
        // refused there (`run_from_script`). One that declares it may write
        // (a shebang without `no-writes`, a function without it) is refused
        // before it runs. Every script was, the ones that only read too
        // (#145).
        "EVAL" | "EVALSHA" | "FCALL" => script_may_write(name, cmd),
        // Write commands in Redis, refused on a replica whether or not they
        // store: `GEORADIUS_RO` and `GEORADIUSBYMEMBER_RO` are the reads.
        "GEORADIUS" | "GEORADIUSBYMEMBER" => true,
        // Only TODENSE and RESET rewrite the value; GETREG, DECODE and
        // ENCODING are diagnostics, deliberately read-only here.
        "PFDEBUG" => pfdebug_mutates(cmd),
        // MIGRATE removes keys from this node.
        "MIGRATE" => true,
        // Only HIMPORT SET writes; PREPARE / DISCARD are session state.
        "HIMPORT" => crate::commands::hash_import::is_write(cmd),
        // `BLESS SET` and `CLEAR`; `GET` and `SCAN` read, on a replica too.
        "BLESS" => crate::commands::bless::is_write(cmd),
        // The script cache is not the dataset, and a replica's is its own:
        // clients load their scripts on a replica before they run them there
        // by their SHA. Redis runs `SCRIPT LOAD` and `SCRIPT FLUSH` on a
        // read-only replica (they are not flagged writes), and so does
        // KiviDB now (#527). `FUNCTION LOAD` and the rest are writes there.
        "SCRIPT" => false,
        "FUNCTION" if cmd.len() >= 2 => {
            matches!(
                std::str::from_utf8(cmd[1])
                    .ok()
                    .map(|s| s.to_ascii_uppercase())
                    .as_deref(),
                Some("LOAD") | Some("DELETE") | Some("FLUSH") | Some("RESTORE")
            )
        }
        _ => is_write_command(name),
    }
}

/// Whether `EVAL`, `EVALSHA` or `FCALL` runs something that has declared it
/// may write. See [`is_denied_on_readonly_replica`].
fn script_may_write(name: &str, cmd: &[&[u8]]) -> bool {
    #[cfg(feature = "lua")]
    {
        let Some(target) = cmd.get(1) else {
            return false;
        };
        match name {
            "EVAL" => crate::commands::script_declares_writes(target),
            "EVALSHA" => crate::commands::cached_script_declares_writes(target),
            _ => !crate::commands::function_declares_no_writes(target),
        }
    }
    #[cfg(not(feature = "lua"))]
    {
        let _ = (name, cmd);
        false
    }
}

/// `GEORADIUS` / `GEORADIUSBYMEMBER` are reads unless they carry `STORE` or
/// `STOREDIST`, which write the result set to another key.
fn georadius_stores(name: &str, cmd: &[&[u8]]) -> bool {
    // The STORE / STOREDIST options follow the fixed arguments
    // (`key lon lat radius unit`, or `key member radius unit` for
    // GEORADIUSBYMEMBER). Scanning from there, not from argument 1, keeps a
    // member or key literally named "store" from being taken for the option,
    // using the same fixed-argument count as `keyspec::geo_radius_keys`.
    let options = if name == "GEORADIUSBYMEMBER" { 5 } else { 6 };
    cmd.iter()
        .skip(options)
        .any(|a| a.eq_ignore_ascii_case(b"STORE") || a.eq_ignore_ascii_case(b"STOREDIST"))
}

/// `PFDEBUG` is a write only for the subcommands that rewrite the value.
/// `GETREG` used to be listed here: Redis converts a sparse value to dense
/// while printing the registers, but this implementation returns the registers
/// without changing the stored encoding.
fn pfdebug_mutates(cmd: &[&[u8]]) -> bool {
    cmd.get(1).is_some_and(|sub| {
        sub.eq_ignore_ascii_case(b"TODENSE") || sub.eq_ignore_ascii_case(b"RESET")
    })
}

/// True if the full command should be replicated to replicas / counted as a mutating write.
#[inline]
pub fn command_mutates_for_replication(name: &str, cmd: &[&[u8]]) -> bool {
    match name {
        "EVAL_RO" | "EVALSHA_RO" | "FCALL_RO" => false,
        // Writes replicate as inner `redis.call` commands, not as `EVAL` / `EVALSHA` / `FCALL`.
        "EVAL" | "EVALSHA" | "FCALL" => false,
        "GEORADIUS" | "GEORADIUSBYMEMBER" => georadius_stores(name, cmd),
        "PFDEBUG" => pfdebug_mutates(cmd),
        // Propagated as the `DEL` of whatever it moved away; see
        // `script_feed::commands_for_propagation`.
        "MIGRATE" => true,
        "HIMPORT" => crate::commands::hash_import::is_write(cmd),
        "BLESS" => crate::commands::bless::is_write(cmd),
        "SCRIPT" if cmd.len() >= 2 => {
            let sub = cmd[1];
            matches!(
                std::str::from_utf8(sub)
                    .ok()
                    .map(|s| s.to_ascii_uppercase())
                    .as_deref(),
                Some("LOAD") | Some("FLUSH") | Some("RESET")
            )
        }
        "FUNCTION" if cmd.len() >= 2 => {
            matches!(
                std::str::from_utf8(cmd[1])
                    .ok()
                    .map(|s| s.to_ascii_uppercase())
                    .as_deref(),
                Some("LOAD") | Some("DELETE") | Some("FLUSH") | Some("RESTORE")
            )
        }
        _ => is_write_command(name),
    }
}

/// Whether `min-replicas-to-write` refuses a command: one that changes the
/// dataset, judged by its arguments ([`command_mutates_for_replication`]),
/// as Redis judges it by its `write` flag. Not `SELECT` (#411) or `SCRIPT`:
/// both are propagated, but neither is flagged a write in Redis, which runs
/// them without good replicas.
#[inline]
pub fn refused_without_replicas(name: &str, cmd: &[&[u8]]) -> bool {
    writes_the_dataset(name, cmd)
}

/// Whether a command changes the dataset: one that is propagated
/// ([`command_mutates_for_replication`]) other than `SELECT`, which changes
/// the connection's database, and `SCRIPT`, which changes the script cache.
/// Neither is flagged a write in Redis. What a script has written, and
/// whether a node's dataset is still a position in its master's stream, go
/// by this (#424).
#[inline]
pub fn writes_the_dataset(name: &str, cmd: &[&[u8]]) -> bool {
    !matches!(name, "SELECT" | "SCRIPT") && command_mutates_for_replication(name, cmd)
}

/// Write commands blocked inside an `EVAL_RO` / `EVALSHA_RO` script (`redis.call`).
#[inline]
pub fn inner_command_blocked_in_readonly_script(name: &str, cmd: &[&[u8]]) -> bool {
    match name {
        "EVAL" | "EVALSHA" | "EVAL_RO" | "EVALSHA_RO" | "FCALL" | "FCALL_RO" => true,
        // Changes the script's database, not the dataset: a read-only script
        // may, as in Redis (#424).
        "SELECT" => false,
        // Not writes to the dataset, but to the replication stream — or,
        // `PFCOUNT`, possibly to its key: not what a script that has said it
        // writes nothing may do.
        "PUBLISH" | "SPUBLISH" | "PFCOUNT" => true,
        "GEORADIUS" | "GEORADIUSBYMEMBER" => georadius_stores(name, cmd),
        "PFDEBUG" => pfdebug_mutates(cmd),
        "MIGRATE" => true,
        "HIMPORT" => crate::commands::hash_import::is_write(cmd),
        "BLESS" => crate::commands::bless::is_write(cmd),
        "SCRIPT" if cmd.len() >= 2 => {
            let sub = cmd[1];
            matches!(
                std::str::from_utf8(sub)
                    .ok()
                    .map(|s| s.to_ascii_uppercase())
                    .as_deref(),
                Some("LOAD") | Some("FLUSH") | Some("RESET")
            )
        }
        "FUNCTION" if cmd.len() >= 2 => {
            matches!(
                std::str::from_utf8(cmd[1])
                    .ok()
                    .map(|s| s.to_ascii_uppercase())
                    .as_deref(),
                Some("LOAD") | Some("DELETE") | Some("FLUSH") | Some("RESTORE")
            )
        }
        _ => is_write_command(name),
    }
}

#[cfg(test)]
mod replication_invariants_tests {
    use super::{
        HubMsg, QueueRx, ReplPayload, ReplState, ReplicaQueue, ReplicaState, propagate,
        slave_command_allowed_during_loading, start_hub,
    };
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    async fn await_connected(state: &ReplState, want: i64) {
        for _ in 0..5000 {
            if state.connected_replicas.load(Ordering::Relaxed) == want {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!(
            "timed out waiting connected_replicas={want}, got {}",
            state.connected_replicas.load(Ordering::Relaxed)
        );
    }

    /// A hub on a thread of its own, as the server runs it, keeping the
    /// backlog and with no replica; returned once it has waited once.
    fn paced_hub(state: &Arc<ReplState>) -> super::HubTx {
        state.backlog_active.store(true, Ordering::Relaxed);
        let (give, take) = std::sync::mpsc::channel();
        let hub_state = Arc::clone(state);
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async move {
                    give.send(start_hub(hub_state)).unwrap();
                    std::future::pending::<()>().await;
                });
        });
        let hub = take.recv().unwrap();
        hub.send(HubMsg::Resume { offset: 0 }).unwrap();
        let settle = std::time::Instant::now();
        while state.hub_parks.load(Ordering::Relaxed) == 0 {
            assert!(
                settle.elapsed() < std::time::Duration::from_secs(30),
                "the hub never waited"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        hub
    }

    /// Until the hub has slept a pace (#894): one write at a time, a few
    /// milliseconds apart, until it does. Bounded, never a fixed sleep.
    fn until_paced(state: &ReplState, hub: &super::HubTx) {
        let before = state.hub_sleeps.load(Ordering::Relaxed);
        let since = std::time::Instant::now();
        while state.hub_sleeps.load(Ordering::Relaxed) == before {
            assert!(
                since.elapsed() < std::time::Duration::from_secs(30),
                "the hub never slept a pace with no replica attached"
            );
            hub.send(HubMsg::Propagate(Arc::from(super::REPL_PING)))
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// The next payload `rx` is sent that is `want`, waited for on a runtime
    /// of its own. The bound only turns a hang into a failure.
    fn next_payload(
        rx: &mut tokio::sync::mpsc::UnboundedReceiver<ReplPayload>,
        want: &ReplPayload,
    ) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(30), async {
                while let Some(got) = rx.recv().await {
                    if &got == want {
                        return;
                    }
                }
                panic!("the replica's stream ended");
            })
            .await
            .expect("a write after the attach was not streamed (it waited for another)");
        });
    }

    /// A replica that attaches while the hub is paced (#894) is sent each
    /// write after it on its own: no later write is needed for one to go,
    /// and the hub never sleeps a pace while the replica is attached. Once
    /// it has gone the hub is paced again. Nothing here depends on how the
    /// threads are scheduled.
    #[test]
    fn hub_paced_attach_is_streamed_at_once_and_detach_paces_it_again() {
        let state = Arc::new(ReplState::new_master());
        let hub = paced_hub(&state);
        until_paced(&state, &hub);

        // Attaches in the middle of the writes, maybe during a sleep.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();
        for _ in 0..5 {
            hub.send(HubMsg::Propagate(Arc::from(super::REPL_PING)))
                .unwrap();
        }
        hub.send(HubMsg::RegisterChannel {
            addr: "test-replica".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 9_010,
            tx,
            replica_id: 9010,
            pending_bytes: Arc::default(),
            base: 0,
            slot_imports: false,
        })
        .unwrap();
        let attached = std::time::Instant::now();
        while state.connected_replicas.load(Ordering::Relaxed) != 1 {
            assert!(attached.elapsed() < std::time::Duration::from_secs(30));
            std::thread::sleep(std::time::Duration::from_micros(20));
        }
        // A sleep under way when the replica attached ended before its
        // registration was handled, and was counted then.
        let sleeps = state.hub_sleeps.load(Ordering::Relaxed);
        // Attached: each write is streamed before the next one is sent.
        for i in 0..50u32 {
            let payload: ReplPayload = Arc::from(format!("*1\r\n$4\r\nW{i:03}\r\n").as_bytes());
            hub.send(HubMsg::Propagate(Arc::clone(&payload))).unwrap();
            next_payload(&mut rx, &payload);
        }
        assert_eq!(
            state.hub_sleeps.load(Ordering::Relaxed),
            sleeps,
            "the hub slept a pace with a replica attached"
        );

        hub.send(HubMsg::Deregister(9010)).unwrap();
        let gone = std::time::Instant::now();
        while state.connected_replicas.load(Ordering::Relaxed) != 0 {
            assert!(gone.elapsed() < std::time::Duration::from_secs(30));
            std::thread::sleep(std::time::Duration::from_micros(20));
        }
        until_paced(&state, &hub);
    }

    /// RegisterChannel must bump `connected_slaves` inside the hub task (pairs with Deregister).
    #[tokio::test]
    async fn hub_register_channel_increments_connected_replicas() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();

        hub.send(HubMsg::RegisterChannel {
            addr: "test-replica".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 9_001,
            tx,
            replica_id: 9001,
            pending_bytes: Arc::default(),
            base: 0,
            slot_imports: false,
        })
        .unwrap();

        await_connected(&state, 1).await;
        hub.send(HubMsg::Deregister(9001)).unwrap();
        await_connected(&state, 0).await;
    }

    /// `repl-backlog-ttl` starts again on a node demoted, and on one whose
    /// stream is resumed (promoted), between two of the hub's one-second
    /// looks: one that ran out just then leaves the backlog on.
    #[tokio::test(start_paused = true)]
    async fn hub_backlog_ttl_starts_again_at_a_role_change() {
        for (what, change) in [
            ("demoted", HubMsg::DropReplicas),
            ("promoted", HubMsg::Resume { offset: 0 }),
        ] {
            let state = Arc::new(ReplState::new_master());
            state.backlog_active.store(true, Ordering::Relaxed);
            state.backlog_ttl_secs.store(4, Ordering::Relaxed);
            let hub = start_hub(Arc::clone(&state));
            hub.send(HubMsg::Resume { offset: 0 }).unwrap();
            // The clock started at the first look, a second in at most.
            tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
            assert!(state.backlog_active.load(Ordering::Relaxed), "{what}");
            hub.send(change).unwrap();
            // Past the time to live from the first look, not from `change`.
            tokio::time::sleep(std::time::Duration::from_millis(3300)).await;
            assert!(state.backlog_active.load(Ordering::Relaxed), "{what}");
            assert_eq!(state.backlog_first_offset.load(Ordering::Relaxed), 1);
        }
    }

    /// A stream resumed after the hub gave the backlog up has writes the
    /// backlog does not: nothing is continued from it.
    #[tokio::test]
    async fn hub_does_not_resume_a_backlog_it_gave_up_meanwhile() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        for (active, first) in [(false, 0), (true, 11)] {
            state.backlog_active.store(active, Ordering::Relaxed);
            hub.send(HubMsg::Resume { offset: 10 }).unwrap();
            let (done, barrier) = tokio::sync::oneshot::channel();
            hub.send(HubMsg::Barrier(done)).unwrap();
            barrier.await.unwrap();
            assert_eq!(state.backlog_first_offset.load(Ordering::Relaxed), first);
        }
    }

    /// With no replica attached, the writes a kept backlog is sent do not
    /// wake the hub one by one (#894): it empties its inbox, sleeps a moment
    /// and looks again (`hub_sleeps`), and waits to be woken only once a look
    /// finds nothing. Every write still reaches the backlog, in order. How
    /// often it was woken depends on the scheduling, so it is only shown.
    #[test]
    fn hub_backlog_writes_without_replicas_do_not_wake_it_each() {
        let state = Arc::new(ReplState::new_master());
        let hub = paced_hub(&state);
        let parks_before = state.hub_parks.load(Ordering::Relaxed);
        let sleeps_before = state.hub_sleeps.load(Ordering::Relaxed);

        const WRITES: u64 = 400;
        for _ in 0..WRITES {
            hub.send(HubMsg::Propagate(Arc::from(super::REPL_PING)))
                .unwrap();
            std::thread::sleep(std::time::Duration::from_micros(50));
        }
        let (done, barrier) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Barrier(done)).unwrap();
        barrier.blocking_recv().unwrap();
        // The barrier set it pacing, so its next empty look is a sleep.
        let since = std::time::Instant::now();
        while state.hub_sleeps.load(Ordering::Relaxed) == sleeps_before {
            assert!(
                since.elapsed() < std::time::Duration::from_secs(30),
                "the hub never slept a pace with no replica attached"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        eprintln!(
            "{WRITES} writes: the hub waited to be woken {} times, slept a pace {} times",
            state.hub_parks.load(Ordering::Relaxed) - parks_before,
            state.hub_sleeps.load(Ordering::Relaxed) - sleeps_before
        );

        // All of them are in the backlog (reported each second).
        let want = WRITES * super::REPL_PING.len() as u64;
        let since = std::time::Instant::now();
        while state.backlog_histlen.load(Ordering::Relaxed) != want {
            assert!(
                since.elapsed() < std::time::Duration::from_secs(30),
                "backlog holds {} bytes, not {want}",
                state.backlog_histlen.load(Ordering::Relaxed)
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Second Deregister must not decrement again (would drive count negative otherwise).
    #[tokio::test]
    async fn hub_second_deregister_is_idempotent_for_counter() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();

        hub.send(HubMsg::RegisterChannel {
            addr: "test-replica".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 9_002,
            tx,
            replica_id: 9002,
            pending_bytes: Arc::default(),
            base: 0,
            slot_imports: false,
        })
        .unwrap();

        await_connected(&state, 1).await;
        hub.send(HubMsg::Deregister(9002)).unwrap();
        hub.send(HubMsg::Deregister(9002)).unwrap();
        await_connected(&state, 0).await;

        assert!(
            state.connected_replicas.load(Ordering::Relaxed) >= 0,
            "connected_replicas must not go negative after duplicate teardown"
        );
    }

    /// Dropping the replica receiver must make the next propagate evict accounting once.
    #[tokio::test]
    async fn hub_propagate_drops_replica_when_channel_closed() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();

        hub.send(HubMsg::RegisterChannel {
            addr: "test-replica".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 9_003,
            tx,
            replica_id: 9003,
            pending_bytes: Arc::default(),
            base: 0,
            slot_imports: false,
        })
        .unwrap();

        await_connected(&state, 1).await;
        drop(rx);

        propagate(&hub, vec![0xAB, 0xCD]); // bogus RESP bytes — delivery attempt still runs send()
        await_connected(&state, 0).await;
        assert!(
            state.replica_acks.lock().get(&9003).is_none(),
            "dead replica ACK row should be removed"
        );
    }

    /// A replica whose queue crosses the configured byte cap must be evicted —
    /// the hub drops its `tx`, closing the forwarder's channel — rather than the
    /// backlog growing without bound for a replica that never drains it.
    #[tokio::test]
    async fn hub_propagate_evicts_replica_exceeding_backlog_limit() {
        let state = Arc::new(ReplState::new_master());
        const TINY_LIMIT: u64 = 100; // bytes
        // Both limits: the replica is registered as in a full sync.
        state
            .replica_max_backlog_bytes
            .store(TINY_LIMIT, Ordering::Relaxed);
        state
            .replica_sync_max_backlog_bytes
            .store(TINY_LIMIT, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        // Receiver is never drained — simulates a replica that can't keep up.
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();

        hub.send(HubMsg::RegisterChannel {
            addr: "slow-replica".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 9_004,
            tx,
            replica_id: 9004,
            pending_bytes: Arc::default(),
            base: 0,
            slot_imports: false,
        })
        .unwrap();
        await_connected(&state, 1).await;

        // Each propagated payload is well under TINY_LIMIT alone, but the queue
        // is never drained, so the cumulative backlog crosses it within a few sends.
        for _ in 0..10 {
            propagate(&hub, vec![0u8; 50]);
        }

        await_connected(&state, 0).await;
        assert!(
            state.replica_acks.lock().get(&9004).is_none(),
            "evicted replica's ACK row should be removed"
        );

        // Its connection is still up for a moment: an ACK on the way, and
        // then its teardown, count it out once only.
        hub.send(HubMsg::AckOffset {
            replica_id: 9004,
            offset: 100,
        })
        .unwrap();
        hub.send(HubMsg::Deregister(9004)).unwrap();
        barrier(&hub).await;
        assert!(state.replica_acks.lock().get(&9004).is_none());
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 0);
    }

    /// A write as a payload of its own, as one alone in its run of writes
    /// is: for the tests that count what each payload holds in a replica's
    /// queue.
    fn write_alone(hub: &super::HubTx, write: Vec<u8>) {
        hub.send(HubMsg::Propagate(Arc::from(write))).unwrap();
    }

    async fn barrier(hub: &super::HubTx) {
        let (done, wait) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Barrier(done)).unwrap();
        wait.await.unwrap();
    }

    fn register_syncing(hub: &super::HubTx, id: u64, pending: &Arc<ReplicaQueue>) -> ReplRx {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();
        hub.send(HubMsg::RegisterChannel {
            addr: format!("replica-{id}"),
            peer_ip: "127.0.0.1".into(),
            peer_port: id as u16,
            tx,
            replica_id: id,
            pending_bytes: Arc::clone(pending),
            base: 0,
            slot_imports: false,
        })
        .unwrap();
        rx
    }

    type ReplRx = tokio::sync::mpsc::UnboundedReceiver<ReplPayload>;

    /// A replica in its full sync reads nothing of the stream until it has
    /// loaded the dataset, so what is written meanwhile waits in its queue:
    /// it is held to `repl-replica-sync-max-backlog-bytes`, not to the
    /// streaming limit (#305). Once it has acknowledged the dataset and
    /// drained its queue, the streaming limit holds.
    #[tokio::test]
    async fn a_full_sync_has_its_own_queue_limit_until_the_replica_streams() {
        let state = Arc::new(ReplState::new_master());
        state
            .replica_max_backlog_bytes
            .store(100, Ordering::Relaxed);
        state
            .replica_sync_max_backlog_bytes
            .store(1000, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let mut rx = register_syncing(&hub, 9005, &pending);
        await_connected(&state, 1).await;

        // 500 bytes while it loads: over the streaming limit, under the sync's.
        for _ in 0..10 {
            write_alone(&hub, vec![0u8; 50]);
        }
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
        assert_eq!(state.replica(9005).unwrap().queued(), 500);
        // And the memory they take, each payload's allocation and slot.
        assert_eq!(pending.held(), 10 * ReplicaQueue::held_for(50));
        assert!(pending.held() > 500 + 10 * 16);

        // Loaded and acknowledged; its connection takes what was queued.
        hub.send(HubMsg::AckOffset {
            replica_id: 9005,
            offset: 0,
        })
        .unwrap();
        while rx.try_recv().is_ok() {}
        pending.taken(500, 10 * ReplicaQueue::held_for(50));
        assert_eq!((pending.bytes(), pending.held()), (0, 0));
        // The next write finds it streaming (its queue is a quarter of the
        // streaming limit or less)...
        write_alone(&hub, vec![0u8; 20]);
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
        // ...and from then on the streaming limit holds.
        for _ in 0..3 {
            write_alone(&hub, vec![0u8; 50]);
        }
        await_connected(&state, 0).await;
    }

    /// Take everything queued for a replica, as its connection would.
    fn drain(rx: &mut ReplRx, pending: &ReplicaQueue) {
        let (mut bytes, mut held) = (0, 0);
        while let Ok(payload) = rx.try_recv() {
            bytes += payload.len();
            held += ReplicaQueue::held_for(payload.len());
        }
        pending.taken(bytes, held);
    }

    /// A replica streaming again after its full sync still has what queued
    /// up meanwhile to drain: up to a quarter of the hard limit, far over a
    /// soft limit when the hard one is raised. It is not dropped for that,
    /// which would start the sync again and again (#305); it is held to the
    /// soft limit once its queue has been under it (#774).
    #[tokio::test]
    async fn a_replica_draining_after_its_sync_is_held_to_the_soft_limit_only_after() {
        let state = Arc::new(ReplState::new_master());
        state
            .replica_max_backlog_bytes
            .store(1000, Ordering::Relaxed);
        state
            .replica_sync_max_backlog_bytes
            .store(10_000, Ordering::Relaxed);
        state.replica_soft_limit_bytes.store(100, Ordering::Relaxed);
        state.replica_soft_limit_secs.store(0, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let mut rx = register_syncing(&hub, 9010, &pending);
        await_connected(&state, 1).await;
        for _ in 0..20 {
            write_alone(&hub, vec![0u8; 50]);
        }
        barrier(&hub).await;
        // Loaded; 200 of the 1000 bytes left to drain.
        hub.send(HubMsg::AckOffset {
            replica_id: 9010,
            offset: 0,
        })
        .unwrap();
        for _ in 0..16 {
            rx.try_recv().unwrap();
        }
        pending.taken(800, 16 * ReplicaQueue::held_for(50));
        // Streaming again from this write (220 bytes, under a quarter of
        // 1000), over the soft limit from the next, and for longer than its
        // seconds: still there.
        write_alone(&hub, vec![0u8; 20]);
        write_alone(&hub, vec![0u8; 20]);
        barrier(&hub).await;
        tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
        write_alone(&hub, vec![0u8; 20]);
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);

        // Drained once: from now on, over the soft limit for longer than its
        // seconds and it is dropped.
        drain(&mut rx, &pending);
        write_alone(&hub, vec![0u8; 20]);
        for _ in 0..3 {
            write_alone(&hub, vec![0u8; 50]);
        }
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
        tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
        write_alone(&hub, vec![0u8; 50]);
        await_connected(&state, 0).await;
        assert!(pending.abandoned());
    }

    /// A replica that went over the soft limit and then drained, with nothing
    /// written meanwhile, is not over it any more: a large write after a
    /// quiet spell starts its clock again, and does not drop it at once.
    #[tokio::test]
    async fn the_soft_limit_clock_starts_again_after_a_drain() {
        let state = Arc::new(ReplState::new_master());
        state
            .replica_max_backlog_bytes
            .store(1000, Ordering::Relaxed);
        state.replica_soft_limit_bytes.store(100, Ordering::Relaxed);
        state.replica_soft_limit_secs.store(0, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let mut rx = register_syncing(&hub, 9011, &pending);
        await_connected(&state, 1).await;
        hub.send(HubMsg::AckOffset {
            replica_id: 9011,
            offset: 0,
        })
        .unwrap();
        // Streaming, under the soft limit, then over it.
        propagate(&hub, vec![0u8; 20]);
        for _ in 0..3 {
            propagate(&hub, vec![0u8; 50]);
        }
        barrier(&hub).await;
        // Drained, and quiet for longer than the soft limit's seconds.
        drain(&mut rx, &pending);
        tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
        propagate(&hub, vec![0u8; 150]);
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
    }

    /// 0 for the hard limit is no limit, as `client-output-buffer-limit
    /// replica 0 0 0` is in Redis; and no streaming limit lifts the sync's.
    #[tokio::test]
    async fn no_hard_limit_keeps_a_replica_however_far_behind() {
        let state = Arc::new(ReplState::new_master());
        state.replica_max_backlog_bytes.store(0, Ordering::Relaxed);
        state
            .replica_sync_max_backlog_bytes
            .store(100, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let mut rx = register_syncing(&hub, 9012, &pending);
        await_connected(&state, 1).await;
        for _ in 0..100 {
            propagate(&hub, vec![0u8; 1000]);
        }
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
        hub.send(HubMsg::AckOffset {
            replica_id: 9012,
            offset: 0,
        })
        .unwrap();
        drain(&mut rx, &pending);
        for _ in 0..100 {
            propagate(&hub, vec![0u8; 1000]);
        }
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
    }

    /// The sync's allowance is a bound too: the master's memory stays bounded
    /// for a replica that never finishes loading.
    #[tokio::test]
    async fn a_full_sync_past_its_queue_limit_is_dropped() {
        let state = Arc::new(ReplState::new_master());
        state
            .replica_max_backlog_bytes
            .store(100, Ordering::Relaxed);
        state
            .replica_sync_max_backlog_bytes
            .store(1000, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let _rx = register_syncing(&hub, 9006, &pending);
        await_connected(&state, 1).await;
        for _ in 0..19 {
            propagate(&hub, vec![0u8; 50]);
        }
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
        // `CONFIG SET` applies to a replica already attached.
        state
            .replica_sync_max_backlog_bytes
            .store(500, Ordering::Relaxed);
        propagate(&hub, vec![0u8; 50]);
        await_connected(&state, 0).await;
        // What is queued for it is to be let go of, not sent.
        assert!(pending.abandoned());
    }

    /// A queue let go of for its limit stays out of what is counted against
    /// `maxmemory` only while it holds anything. However its connection
    /// ends, dropping the forwarder's end of the queue says it is empty:
    /// here without a single `recv`, as when the forwarder is aborted at
    /// `repl-timeout` while stuck writing, or never started (#542).
    #[tokio::test]
    async fn a_queue_let_go_of_is_counted_again_once_its_receiver_is_dropped() {
        let state = Arc::new(ReplState::new_master());
        state
            .replica_max_backlog_bytes
            .store(100, Ordering::Relaxed);
        state
            .replica_sync_max_backlog_bytes
            .store(1000, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let rx = QueueRx::new(register_syncing(&hub, 9007, &pending), Arc::clone(&pending));
        await_connected(&state, 1).await;
        for _ in 0..21 {
            write_alone(&hub, vec![0u8; 50]);
        }
        await_connected(&state, 0).await;
        assert!(pending.abandoned());
        // Let go of, and still held: not counted.
        barrier(&hub).await;
        barrier(&hub).await;
        assert_eq!(
            state.replica_queued_memory.load(Ordering::Relaxed),
            21 * ReplicaQueue::held_for(50)
        );

        drop(rx);
        // The hub reads it again before each message it takes.
        barrier(&hub).await;
        barrier(&hub).await;
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), 0);
        assert_eq!(pending.memory(), 0);
    }

    /// The watch on a replica's connection ends once the hub has let go of
    /// it for its queue limit, not only once it is silent for
    /// `repl-timeout`: one let go of while it read nothing kept its
    /// connection, and its queue, for good (#542).
    #[tokio::test]
    async fn the_watch_on_a_replica_ends_once_it_is_let_go_of_for_its_queue_limit() {
        let state = Arc::new(ReplState::new_master());
        state
            .replica_max_backlog_bytes
            .store(100, Ordering::Relaxed);
        state
            .replica_sync_max_backlog_bytes
            .store(1000, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let _rx = register_syncing(&hub, 9008, &pending);
        await_connected(&state, 1).await;
        // Registered, in its full sync and reading nothing: the watch goes on.
        let watch = tokio::time::timeout(
            std::time::Duration::from_millis(2500),
            state.replica_timed_out(9008),
        );
        assert!(watch.await.is_err());
        // Its queue passes the full sync's limit.
        for _ in 0..21 {
            propagate(&hub, vec![0u8; 50]);
        }
        await_connected(&state, 0).await;
        assert!(pending.abandoned());
        // Let go of: it ends, and not as silent.
        let watch = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            state.replica_timed_out(9008),
        );
        assert_eq!(watch.await, Ok(false));
    }

    /// A queue's memory stops being counted out as soon as its receiver is
    /// gone, even if the hub queued one more payload for it meanwhile.
    #[test]
    fn a_dropped_receiver_holds_nothing() {
        let queue = Arc::new(ReplicaQueue::default());
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();
        let rx = QueueRx::new(rx, Arc::clone(&queue));
        queue.add(50);
        tx.send(Arc::from(&[0u8; 50][..])).unwrap();
        assert_eq!(queue.memory(), ReplicaQueue::held_for(50));
        drop(rx);
        assert_eq!(queue.memory(), 0);
        // A payload queued as the receiver went: not counted out.
        queue.add(50);
        assert!(tx.send(Arc::from(&[0u8; 50][..])).is_err());
        assert_eq!(queue.memory(), 0);
    }

    /// A forwarder copies what is queued into one buffer of exactly its
    /// size, which stays part of the queue until it is written; once it
    /// is, what is queued for the replicas is said at once, with no
    /// message to the hub in between.
    #[tokio::test]
    async fn a_written_batch_is_taken_out_of_what_is_queued_at_once() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let mut rx = QueueRx::new(register_syncing(&hub, 9012, &pending), Arc::clone(&pending))
            .publishing_to(&state);
        await_connected(&state, 1).await;
        for _ in 0..3 {
            propagate(&hub, vec![7u8; 50]);
            barrier(&hub).await;
        }
        write_alone(&hub, vec![8u8; 70_000]);
        barrier(&hub).await;
        let queued = pending.memory();
        assert!(queued >= 3 * ReplicaQueue::held_for(50) + ReplicaQueue::held_for(70_000));
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), queued);

        let first = rx.recv().await.unwrap();
        let batch = rx.batch(first, usize::MAX);
        assert!(!batch.closed);
        assert_eq!(batch.buf.len() as u64, pending.bytes());
        assert_eq!(batch.buf.capacity(), batch.buf.len());
        assert_eq!(batch.held, pending.held());
        assert_eq!(&batch.buf[..50], &[7u8; 50][..]);
        assert_eq!(&batch.buf[batch.buf.len() - 70_000..], &[8u8; 70_000][..]);
        // Until it is written, it is part of the queue.
        assert_eq!(pending.memory(), queued);
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), queued);

        let (len, held) = (batch.buf.len(), batch.held);
        drop(batch);
        rx.written(len, held);
        assert_eq!(pending.memory(), 0);
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), 0);
    }

    /// Dropping a forwarder's end of its queue (the forwarder ends, or is
    /// aborted at `repl-timeout`) says at once that the queue holds nothing.
    #[tokio::test]
    async fn a_dropped_queue_is_taken_out_of_what_is_queued_at_once() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let pending = Arc::new(ReplicaQueue::default());
        let rx = QueueRx::new(register_syncing(&hub, 9013, &pending), Arc::clone(&pending))
            .publishing_to(&state);
        await_connected(&state, 1).await;
        propagate(&hub, vec![7u8; 50]);
        barrier(&hub).await;
        assert_eq!(
            state.replica_queued_memory.load(Ordering::Relaxed),
            pending.memory()
        );
        assert!(pending.memory() > 0);
        drop(rx);
        assert_eq!(pending.memory(), 0);
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), 0);
    }

    /// A link of a replica that registers again takes the earlier link's
    /// place: the earlier one's queue (here a megabyte, as a full sync's
    /// can be) is let go of, not sent, and stays out of `maxmemory` until
    /// its forwarder has dropped it.
    #[tokio::test]
    async fn a_superseded_link_keeps_its_queue_out_of_maxmemory_until_it_is_freed() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let run_id = Some("ab".repeat(20));
        state.note_replica_run_id(9101, run_id.clone(), Some(7000));
        state.note_replica_run_id(9102, run_id, Some(7000));
        let old = Arc::new(ReplicaQueue::default());
        let old_rx = QueueRx::new(register_syncing(&hub, 9101, &old), Arc::clone(&old))
            .publishing_to(&state);
        await_connected(&state, 1).await;
        write_alone(&hub, vec![8u8; 1 << 20]);
        barrier(&hub).await;
        let queued = old.memory();
        assert!(queued >= 1 << 20);
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), queued);

        // Registered at the stream's end, as a full sync cut now would be.
        let new = Arc::new(ReplicaQueue::default());
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();
        hub.send(HubMsg::RegisterChannel {
            addr: "replica-9102".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 7000,
            tx,
            replica_id: 9102,
            pending_bytes: Arc::clone(&new),
            base: 1 << 20,
            slot_imports: false,
        })
        .unwrap();
        let _new_rx = QueueRx::new(rx, Arc::clone(&new)).publishing_to(&state);
        barrier(&hub).await;
        assert!(
            state.replica(9101).is_none(),
            "the earlier link is let go of"
        );
        assert!(state.replica(9102).is_some());
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
        assert!(old.abandoned(), "its queue is not to be sent");
        assert_eq!(
            state.replica_queued_memory.load(Ordering::Relaxed),
            queued,
            "its queue is still left out of maxmemory"
        );

        drop(old_rx);
        barrier(&hub).await;
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), 0);
    }

    /// A replica with a megabyte queued, registered with the hub: its
    /// queue, the receiving end and what the queue takes.
    async fn replica_with_a_queue(
        state: &Arc<ReplState>,
        hub: &super::HubTx,
        id: u64,
    ) -> (Arc<ReplicaQueue>, QueueRx, u64) {
        let queue = Arc::new(ReplicaQueue::default());
        let rx = QueueRx::new(register_syncing(hub, id, &queue), Arc::clone(&queue))
            .publishing_to(state);
        await_connected(state, 1).await;
        write_alone(hub, vec![8u8; 1 << 20]);
        barrier(hub).await;
        let queued = queue.memory();
        assert!(queued >= 1 << 20);
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), queued);
        (queue, rx, queued)
    }

    /// The hub lets go of its replicas as this node becomes a replica: each
    /// queue is let go of, not sent, and stays out of `maxmemory` until
    /// its forwarder has dropped it.
    #[tokio::test]
    async fn replicas_dropped_as_the_node_becomes_a_replica_keep_their_queues_out_of_maxmemory() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let (queue, rx, queued) = replica_with_a_queue(&state, &hub, 9401).await;
        hub.send(HubMsg::DropReplicas).unwrap();
        barrier(&hub).await;
        assert!(state.replica(9401).is_none());
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 0);
        assert!(queue.abandoned(), "its queue is not to be sent");
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), queued);
        // The link's own teardown afterwards changes nothing.
        hub.send(HubMsg::Deregister(9401)).unwrap();
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 0);
        drop(rx);
        barrier(&hub).await;
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), 0);
    }

    /// A registration at an offset that is not where the replicas attached
    /// were sent the stream to lets them go: each queue is let go of, not
    /// sent, and stays out of `maxmemory` until its forwarder has dropped
    /// it. The new replica stays.
    #[tokio::test]
    async fn replicas_let_go_for_a_moved_offset_keep_their_queues_out_of_maxmemory() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let (queue, rx, queued) = replica_with_a_queue(&state, &hub, 9501).await;
        // Registered at offset 0, where the backlog is a megabyte further.
        let new = Arc::new(ReplicaQueue::default());
        let _new_rx = QueueRx::new(register_syncing(&hub, 9502, &new), Arc::clone(&new))
            .publishing_to(&state);
        barrier(&hub).await;
        assert!(state.replica(9501).is_none());
        assert!(state.replica(9502).is_some());
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
        assert!(queue.abandoned(), "its queue is not to be sent");
        assert!(!new.abandoned());
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), queued);
        drop(rx);
        barrier(&hub).await;
        assert_eq!(state.replica_queued_memory.load(Ordering::Relaxed), 0);
    }

    /// Of two links of one replica, the one that started later stays,
    /// whichever registers last: an earlier link whose full sync was cut
    /// after the later one had registered is let go of.
    #[tokio::test]
    async fn a_link_that_started_earlier_does_not_take_a_later_ones_place() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let run_id = Some("cd".repeat(20));
        state.note_replica_run_id(9201, run_id.clone(), Some(7001));
        state.note_replica_run_id(9202, run_id, Some(7001));
        let later = Arc::new(ReplicaQueue::default());
        let _later_rx = QueueRx::new(register_syncing(&hub, 9202, &later), Arc::clone(&later));
        await_connected(&state, 1).await;
        let earlier = Arc::new(ReplicaQueue::default());
        let _earlier_rx =
            QueueRx::new(register_syncing(&hub, 9201, &earlier), Arc::clone(&earlier));
        barrier(&hub).await;
        assert!(state.replica(9202).is_some());
        assert!(state.replica(9201).is_none());
        assert!(earlier.abandoned());
        assert!(!later.abandoned());
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 1);
    }

    /// Links of replicas with different run ids, or the same run id and
    /// another port, are different replicas.
    #[tokio::test]
    async fn links_of_different_replicas_are_all_kept() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        state.note_replica_run_id(9301, Some("ef".repeat(20)), Some(7002));
        state.note_replica_run_id(9302, Some("ef".repeat(20)), Some(7003));
        state.note_replica_run_id(9303, Some("01".repeat(20)), Some(7002));
        let mut rxs = Vec::new();
        for id in [9301, 9302, 9303, 9304] {
            let queue = Arc::new(ReplicaQueue::default());
            rxs.push(QueueRx::new(register_syncing(&hub, id, &queue), queue));
        }
        await_connected(&state, 4).await;
        barrier(&hub).await;
        assert_eq!(state.connected_replicas.load(Ordering::Relaxed), 4);
    }

    /// `REPLCONF ACK <offset>`, and Redis 7's and Valkey's
    /// `REPLCONF ACK <offset> FACK <aof offset>`, carry the offset.
    #[test]
    fn an_ack_with_fack_carries_its_offset() {
        let ack = |args: &[&str]| {
            let cmd: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
            super::replica_client::ack_offset(&cmd)
        };
        assert_eq!(ack(&["REPLCONF", "ACK", "120"]), Some(120));
        assert_eq!(ack(&["replconf", "ack", "120"]), Some(120));
        assert_eq!(ack(&["REPLCONF", "ACK", "120", "FACK", "100"]), Some(120));
        assert_eq!(ack(&["REPLCONF", "ACK", "120", "fack", "0"]), Some(120));
        assert_eq!(ack(&["REPLCONF", "ACK", "x"]), None);
        assert_eq!(ack(&["REPLCONF", "ACK", "120", "OTHER", "1"]), None);
        assert_eq!(ack(&["REPLCONF", "ACK", "120", "FACK"]), None);
        assert_eq!(ack(&["REPLCONF", "GETACK", "*"]), None);
    }

    #[test]
    fn slave_loading_whitelist_allows_ping_not_get() {
        assert!(slave_command_allowed_during_loading("PING"));
        assert!(slave_command_allowed_during_loading("INFO"));
        assert!(!slave_command_allowed_during_loading("GET"));
        assert!(!slave_command_allowed_during_loading("SET"));
    }

    // ── Replication epoch ───────────────────────────────────────────────────

    /// Each spawn claims a strictly newer epoch, so an older task can always
    /// tell it has been superseded.
    #[test]
    fn begin_replication_epoch_supersedes_previous_claim() {
        let s = ReplState::new_master();
        let first = s.begin_replication_epoch();
        assert_eq!(s.generation(), first);

        let second = s.begin_replication_epoch();
        assert!(second > first, "epoch must advance: {first} → {second}");
        // The first task now observes a generation that isn't its own.
        assert_ne!(s.generation(), first);
        assert_eq!(s.generation(), second);
    }

    /// Promotion must supersede a running task too — this is the failover case
    /// where the replica's master is gone and there is no I/O error to fall out
    /// on.
    #[test]
    fn become_master_supersedes_running_replica_task() {
        let s = ReplState::new_master();
        let epoch = s.begin_replication_epoch();
        s.set_master_addr("10.0.0.1", 6379);
        s.become_slave();

        s.become_master();
        assert_ne!(
            s.generation(),
            epoch,
            "promotion must invalidate the in-flight replication epoch"
        );
        assert_eq!(
            s.master_addr(),
            None,
            "promotion must clear the recorded master"
        );
    }

    /// Re-pointing while staying "slave" throughout — the case the old
    /// role-only exit check could never detect.
    #[test]
    fn repoint_between_masters_supersedes_without_role_change() {
        let s = ReplState::new_master();
        let first_epoch = s.begin_replication_epoch();
        s.set_master_addr("10.0.0.1", 6379);
        s.become_slave();

        // A second start_replica for a different master.
        let second_epoch = s.begin_replication_epoch();
        s.set_master_addr("10.0.0.2", 6379);

        assert_eq!(s.role(), "slave", "role never left slave in this scenario");
        assert_ne!(s.generation(), first_epoch, "old task must see it is stale");
        assert_eq!(s.generation(), second_epoch);
        assert_eq!(s.master_addr(), Some(("10.0.0.2".to_string(), 6379)));
    }

    /// `is_already_following` gates the REPLICAOF no-op, so it must be exact
    /// about port and only true while actually a slave.
    #[test]
    fn is_already_following_matches_only_the_current_target() {
        let s = ReplState::new_master();
        s.set_master_addr("10.0.0.1", 6379);

        // Recorded address but still a master → not following anything.
        assert!(!s.is_already_following("10.0.0.1", 6379));

        s.become_slave();
        assert!(s.is_already_following("10.0.0.1", 6379));
        // Hostnames are case-insensitive; ports are not fuzzy.
        assert!(s.is_already_following("10.0.0.1", 6379));
        assert!(!s.is_already_following("10.0.0.1", 6380));
        assert!(!s.is_already_following("10.0.0.2", 6379));

        s.become_master();
        assert!(!s.is_already_following("10.0.0.1", 6379));
    }

    /// The length-bucketed `is_write_command` must be *exactly* equivalent to the
    /// flat list it was generated from.
    ///
    /// `SELECT` must stay flagged a write *and* stay allowed on a read-only
    /// replica.
    ///
    /// It is in `is_write_command` so it takes the write gate like a write:
    /// the switch to writes that carry their own `SELECT` is only race-free
    /// inside it (`note_database_selected`). But it mutates nothing and is
    /// propagated to nobody. Denying it made every database except 0
    /// unreachable on a replica — a client configured with `db=N` sends
    /// SELECT on connect and could not even read. The two predicates have
    /// to disagree about this one command, so pin both sides.
    #[test]
    fn select_is_a_write_but_allowed_on_a_replica() {
        assert!(
            super::is_write_command("SELECT"),
            "SELECT must stay flagged a write, or it stops taking the write gate"
        );
        assert!(
            !super::is_denied_on_readonly_replica("SELECT", &[b"SELECT", b"3"]),
            "SELECT must be allowed on a read-only replica"
        );
        // The commands it sits next to are genuine writes and must stay denied.
        for name in ["SET", "SWAPDB", "SETBIT", "FLUSHDB", "MOVE"] {
            assert!(
                super::is_denied_on_readonly_replica(name, &[name.as_bytes()]),
                "{name} must stay denied on a read-only replica"
            );
        }
    }

    /// This is the safety net for the bucketing optimisation: a command moved to
    /// the wrong length arm, or dropped while editing, would silently stop
    /// replicating — data loss on a replica, with no test failing anywhere else.
    #[test]
    fn is_write_command_matches_reference() {
        // Every name the reference list itself contains.
        for name in super::WRITE_COMMANDS_FOR_TEST {
            assert!(
                super::is_write_command(name),
                "{name} is in the reference list but bucketed lookup says not a write"
            );
            assert!(
                super::is_write_command_reference(name),
                "{name} extraction bug: not in reference"
            );
        }
        // Every command the server knows about, write or not.
        for name in crate::commands::server::all_commands_for_test() {
            assert_eq!(
                super::is_write_command(name),
                super::is_write_command_reference(name),
                "disagreement on {name}"
            );
        }
        // Edge cases: empty, wrong case, near-misses, over-long.
        for name in [
            "",
            "G",
            "GE",
            "GET",
            "SE",
            "SET",
            "SETX",
            "set",
            "Set",
            "DELE",
            "DE",
            "ARSETX",
            "ARSE",
            "INCREXX",
            "XNACKK",
            "ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ",
        ] {
            assert_eq!(
                super::is_write_command(name),
                super::is_write_command_reference(name),
                "disagreement on edge case {name:?}"
            );
        }
    }

    /// The most common read must not be misclassified — this is the case the
    /// bucketing exists to make cheap.
    #[test]
    fn common_reads_are_not_write_commands() {
        for name in [
            "GET", "MGET", "EXISTS", "TTL", "TYPE", "SCAN", "PING", "INFO",
        ] {
            assert!(!super::is_write_command(name), "{name} must not replicate");
        }
    }

    /// Commands that were implemented but missing from the write list ran on
    /// the master and went nowhere: not to replicas, not to the AOF. Found by
    /// diffing a replica against its master after `ZREMRANGEBYSCORE`, `MSETEX`
    /// and `BRPOPLPUSH`.
    #[test]
    fn previously_unpropagated_writes_are_now_writes() {
        for cmd in [
            "BRPOPLPUSH",
            "DELEX",
            "MSETEX",
            "GEOSEARCHSTORE",
            "JSON.MERGE",
            "JSON.FORGET",
            "FT.DICTADD",
            "FT.DICTDEL",
            "XACKDEL",
            "XCFGSET",
            "XIDMPRECORD",
            "XCLAIM",
            "XAUTOCLAIM",
            "XREADGROUP",
            "ZREMRANGEBYLEX",
            "ZREMRANGEBYRANK",
            "ZREMRANGEBYSCORE",
        ] {
            assert!(super::is_write_command(cmd), "{cmd} must replicate");
            assert!(
                super::is_denied_on_readonly_replica(cmd, &[cmd.as_bytes()]),
                "{cmd} must be refused on a read-only replica"
            );
        }
    }

    /// GEORADIUS replicates only when it stores its result, but is refused on
    /// a replica either way, as in Redis.
    #[test]
    fn georadius_is_a_write_only_with_store() {
        let read: Vec<&[u8]> = vec![b"GEORADIUS", b"k", b"0", b"0", b"1", b"km"];
        let store: Vec<&[u8]> = vec![b"GEORADIUS", b"k", b"0", b"0", b"1", b"km", b"store", b"d"];
        let storedist: Vec<&[u8]> = vec![
            b"GEORADIUSBYMEMBER",
            b"k",
            b"m",
            b"1",
            b"km",
            b"STOREDIST",
            b"d",
        ];
        assert!(!super::command_mutates_for_replication("GEORADIUS", &read));
        assert!(super::is_denied_on_readonly_replica("GEORADIUS", &read));
        assert!(super::command_mutates_for_replication("GEORADIUS", &store));
        assert!(super::is_denied_on_readonly_replica("GEORADIUS", &store));
        assert!(super::command_mutates_for_replication(
            "GEORADIUSBYMEMBER",
            &storedist
        ));
        // A member or key literally named "store" is not the STORE option:
        // the scan starts after the fixed arguments.
        let member_named_store: Vec<&[u8]> =
            vec![b"GEORADIUSBYMEMBER", b"k", b"store", b"1", b"km"];
        assert!(!super::command_mutates_for_replication(
            "GEORADIUSBYMEMBER",
            &member_named_store
        ));
        // A replica refuses it all the same, as Redis does: GEORADIUS and
        // GEORADIUSBYMEMBER are write commands, `_RO` are the reads.
        assert!(super::is_denied_on_readonly_replica(
            "GEORADIUSBYMEMBER",
            &member_named_store
        ));
    }

    /// `PFDEBUG` is a write command by name, but only `TODENSE` and `RESET`
    /// rewrite the stored HLL. The diagnostic subcommands must stay readable
    /// on a replica and inside a read-only script, and must not replicate.
    #[test]
    fn pfdebug_is_a_write_only_when_it_rewrites() {
        assert!(super::is_write_command("PFDEBUG"));
        for sub in ["GETREG", "DECODE", "ENCODING"] {
            let cmd: Vec<&[u8]> = vec![b"PFDEBUG", sub.as_bytes(), b"k"];
            assert!(
                !super::command_mutates_for_replication("PFDEBUG", &cmd),
                "PFDEBUG {sub} must not propagate"
            );
            assert!(
                !super::is_denied_on_readonly_replica("PFDEBUG", &cmd),
                "PFDEBUG {sub} must be allowed on a read-only replica"
            );
            assert!(
                !super::inner_command_blocked_in_readonly_script("PFDEBUG", &cmd),
                "PFDEBUG {sub} must be allowed in a read-only script"
            );
        }
        for sub in ["TODENSE", "RESET", "todense"] {
            let cmd: Vec<&[u8]> = vec![b"PFDEBUG", sub.as_bytes(), b"k"];
            assert!(
                super::command_mutates_for_replication("PFDEBUG", &cmd),
                "PFDEBUG {sub} must propagate"
            );
            assert!(
                super::is_denied_on_readonly_replica("PFDEBUG", &cmd),
                "PFDEBUG {sub} must be refused on a read-only replica"
            );
            assert!(
                super::inner_command_blocked_in_readonly_script("PFDEBUG", &cmd),
                "PFDEBUG {sub} must be refused in a read-only script"
            );
        }
    }

    /// The PING the master writes into an idle stream must be exactly one
    /// well-formed RESP command, or the replica's parser would stall on it.
    #[test]
    fn repl_ping_is_one_complete_resp_command() {
        let (consumed, cmd) =
            crate::resp::parse::parse_resp_command(super::REPL_PING).expect("parses");
        assert_eq!(consumed, super::REPL_PING.len());
        assert_eq!(cmd.len(), 1);
        assert!(cmd[0].eq_ignore_ascii_case(b"PING"));
    }

    /// A replica's ACK counts from the offset its FULLRESYNC announced, so
    /// "caught up" has to be judged against what *that replica* was sent, not
    /// the global offset.
    #[test]
    fn replica_progress_measures_delivery_from_its_own_base() {
        let p = super::ReplicaProgress::new(1_000);
        assert_eq!(p.delivered(), 0);
        assert_eq!(p.behind_bytes(), 0);

        p.sent.store(300, Ordering::Relaxed);
        assert_eq!(p.behind_bytes(), 300);

        p.acked.store(1_200, Ordering::Relaxed);
        assert_eq!(p.delivered(), 200);
        assert_eq!(p.behind_bytes(), 100);

        p.acked.store(1_300, Ordering::Relaxed);
        assert_eq!(p.behind_bytes(), 0);
    }

    /// A write that lands between a replica's FULLRESYNC reply and its hub
    /// registration advances the global offset without ever being sent to that
    /// replica. Judged against the global offset it could never catch up;
    /// judged against its own `sent` counter it is caught up immediately.
    #[tokio::test]
    async fn wait_targets_ignore_writes_the_replica_was_never_sent() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();

        // FULLRESYNC announced offset 0, then 500 bytes of writes happened
        // before the replica registered.
        state.repl_offset.store(500, Ordering::Relaxed);
        hub.send(HubMsg::RegisterChannel {
            addr: "late-replica".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 9_005,
            tx,
            replica_id: 9005,
            pending_bytes: Arc::default(),
            base: 0,
            slot_imports: false,
        })
        .unwrap();
        await_connected(&state, 1).await;
        // Online, as its first acknowledgement would make it: only an online
        // replica is counted.
        state
            .replica(9005)
            .unwrap()
            .set_state(crate::replication::ReplicaState::Online);

        // Nothing sent yet: the replica is already at its target.
        let targets = state.wait_targets();
        assert_eq!(ReplState::count_reached(&targets), 1);

        // One 10-byte write goes out; the barrier guarantees the hub has
        // fanned it out before we look.
        propagate(&hub, vec![0u8; 10]);
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Barrier(done_tx)).unwrap();
        done_rx.await.unwrap();
        assert_eq!(rx.recv().await.unwrap().len(), 10);

        let targets = state.wait_targets();
        assert_eq!(ReplState::count_reached(&targets), 0, "not acked yet");

        // The replica acks base + bytes received = 10, far below the global
        // offset of 500, and that is still fully caught up.
        hub.send(HubMsg::AckOffset {
            replica_id: 9005,
            offset: 10,
        })
        .unwrap();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Barrier(done_tx)).unwrap();
        done_rx.await.unwrap();
        assert_eq!(ReplState::count_reached(&targets), 1);
    }

    /// The hub has handled every message sent before this.
    async fn settle(hub: &super::HubTx) {
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Barrier(done_tx)).unwrap();
        done_rx.await.unwrap();
    }

    /// A replica's registration, and its connection's end of the queue.
    fn registration(id: u64, port: u16) -> (super::ReplicaRegistration, QueueRx) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<ReplPayload>();
        let queue = Arc::new(ReplicaQueue::default());
        (
            super::ReplicaRegistration {
                replica_id: id,
                addr: format!("replica-{id}"),
                peer_ip: "127.0.0.1".into(),
                peer_port: port,
                tx,
                pending_bytes: Arc::clone(&queue),
                slot_imports: false,
                kdb_blocks: false,
            },
            QueueRx::new(rx, queue),
        )
    }

    /// The claims of slots this master took over (`TAKEN` markers, kept with
    /// their place in the stream) reach a replica continued from the
    /// backlog in their places in what it missed, after the writes before
    /// each and before those after; the last one at or before its position
    /// comes first. A replica sent the dataset in full gets the last claim
    /// before the imports marker. A replica that takes no markers gets none.
    #[tokio::test]
    async fn kept_claims_reach_a_replica_in_their_places() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        state.backlog_active.store(true, Ordering::Relaxed);
        hub.send(HubMsg::Resume { offset: 100 }).unwrap();
        let w = |k: &str| format!("*3\r\n$3\r\nSET\r\n$1\r\n{k}\r\n$1\r\nv\r\n").into_bytes();
        let n = w("a").len() as u64;
        let m1: ReplPayload = Arc::from(&b"M1"[..]);
        let m2: ReplPayload = Arc::from(&b"M2"[..]);
        propagate(&hub, w("a"));
        hub.send(HubMsg::SlotClaims {
            marker: Arc::clone(&m1),
        })
        .unwrap();
        propagate(&hub, w("b"));
        hub.send(HubMsg::SlotClaims {
            marker: Arc::clone(&m2),
        })
        .unwrap();
        propagate(&hub, w("c"));
        settle(&hub).await;
        let imports = super::no_slot_imports();

        let continued = |id: u64, offset: u64, markers: bool| {
            let hub = hub.clone();
            let repl_id = state.repl_id();
            async move {
                let (mut r, mut rx) = registration(id, id as u16);
                r.slot_imports = markers;
                let (reply, answer) = tokio::sync::oneshot::channel();
                hub.send(HubMsg::Continue {
                    registration: r,
                    repl_id,
                    offset,
                    reply,
                })
                .unwrap();
                assert!(answer.await.unwrap().is_ok());
                settle(&hub).await;
                let mut got: Vec<Vec<u8>> = Vec::new();
                while let Ok(Some(p)) =
                    tokio::time::timeout(std::time::Duration::from_millis(50), rx.recv()).await
                {
                    got.push(p.to_vec());
                }
                got
            }
        };
        let v = |b: &ReplPayload| b.to_vec();
        assert_eq!(
            continued(7201, 100, true).await,
            vec![v(&imports), w("a"), v(&m1), w("b"), v(&m2), w("c")]
        );
        assert_eq!(
            continued(7202, 100 + n, true).await,
            vec![v(&imports), v(&m1), w("b"), v(&m2), w("c")]
        );
        assert_eq!(
            continued(7203, 100 + 2 * n, true).await,
            vec![v(&imports), v(&m2), w("c")]
        );
        let without: Vec<u8> = [w("a"), w("b"), w("c")].concat();
        assert_eq!(continued(7204, 100, false).await.concat(), without);

        let (r, mut rx) = registration(7205, 7205);
        hub.send(HubMsg::RegisterChannel {
            addr: r.addr,
            peer_ip: r.peer_ip,
            peer_port: r.peer_port,
            tx: r.tx,
            replica_id: 7205,
            pending_bytes: r.pending_bytes,
            base: 100 + 3 * n,
            slot_imports: true,
        })
        .unwrap();
        settle(&hub).await;
        assert_eq!(rx.recv().await.unwrap().to_vec(), v(&m2));
        assert_eq!(rx.recv().await.unwrap().to_vec(), v(&imports));

        // A full sync leaves the claims kept in their places for the
        // replicas that continue later.
        assert_eq!(
            continued(7206, 100 + n, true).await,
            vec![v(&imports), v(&m1), w("b"), v(&m2), w("c")]
        );

        // A marker that is not kept goes to the replicas attached, and to
        // none that continues later.
        let m3: ReplPayload = Arc::from(&b"M3"[..]);
        hub.send(HubMsg::SlotMarker {
            marker: Arc::clone(&m3),
        })
        .unwrap();
        settle(&hub).await;
        assert_eq!(rx.recv().await.unwrap().to_vec(), v(&m3));
        assert_eq!(
            continued(7207, 100 + 3 * n, true).await,
            vec![v(&imports), v(&m2)]
        );

        // Once this node follows another master, none is kept.
        hub.send(HubMsg::DropReplicas).unwrap();
        settle(&hub).await;
        let (mut r, _rx) = registration(7208, 7208);
        r.slot_imports = true;
        let (reply, answer) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Continue {
            registration: r,
            repl_id: state.repl_id(),
            offset: 100,
            reply,
        })
        .unwrap();
        assert!(
            answer.await.unwrap().is_err(),
            "a claim it would be sent is no longer kept: the dataset instead"
        );
    }

    /// The claims kept: the last at or before the backlog's start, and each
    /// after it, within the bounds; past them the oldest go, and the floor
    /// below which a replica is not continued rises to the oldest kept.
    #[test]
    fn kept_claims_are_pruned_to_what_can_be_sent() {
        let m = |b: &[u8]| -> ReplPayload { Arc::from(b) };
        let mut kept = vec![(m(b"a"), 10), (m(b"b"), 20), (m(b"c"), 30), (m(b"d"), 40)];
        let mut floor = 0;
        super::prune_kept_claims(&mut kept, &mut floor, 25);
        let ats: Vec<u64> = kept.iter().map(|(_, at)| *at).collect();
        assert_eq!(ats, vec![20, 30, 40]);
        assert_eq!(floor, 0);

        let mut kept: Vec<(ReplPayload, u64)> = (0..(super::KEPT_CLAIMS_MAX as u64 + 5))
            .map(|i| (m(b"x"), 100 + i))
            .collect();
        let mut floor = 0;
        super::prune_kept_claims(&mut kept, &mut floor, 0);
        assert_eq!(kept.len(), super::KEPT_CLAIMS_MAX);
        assert_eq!(floor, kept[0].1);
        assert_eq!(floor, 105);
    }

    fn wanted(id: &str, ips: &[&str], ports: &[u16]) -> super::ReplicaWanted {
        super::ReplicaWanted {
            node_id: id.to_string(),
            ips: ips.iter().map(|s| s.to_string()).collect(),
            ports: ports.to_vec(),
        }
    }

    fn link(id: u64, ip: &str, port: u16, node_id: Option<&str>) -> super::LinkSeen {
        super::LinkSeen {
            id,
            ip: ip.to_string(),
            port,
            node_id: node_id.map(str::to_string),
        }
    }

    /// IPs compare the same however written: brackets, an IPv4-mapped IPv6
    /// address, a zone, upper case.
    #[test]
    fn an_ip_reads_the_same_however_written() {
        use super::canonical_ip as c;
        assert_eq!(c("[::1]"), c("::1"));
        assert_eq!(c("::ffff:10.0.0.5"), "10.0.0.5");
        assert_eq!(c("[::ffff:10.0.0.5]"), "10.0.0.5");
        assert_eq!(c("[FE80::1%eth0]"), c("fe80::1"));
        assert_eq!(c("2001:DB8:0:0::1"), "2001:db8::1");
        assert_eq!(c("Replica-1.Example"), "replica-1.example");
    }

    /// A replica's links: by the node id it gave, else by its address
    /// (canonical IPs; its plaintext, TLS or announced port), else by its
    /// port alone when no other wanted replica is at that address.
    #[test]
    fn a_replica_is_matched_to_its_links() {
        let of = |w: &[super::ReplicaWanted], l: &[super::LinkSeen]| -> Vec<Vec<u64>> {
            super::links_of_replicas(w, l)
                .into_iter()
                .map(|f| f.ids)
                .collect()
        };
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        // By node id, wherever it comes from and whatever port it says.
        let w = [wanted(&a, &["10.0.0.1"], &[7001])];
        assert_eq!(
            of(&w, &[link(1, "192.168.9.9", 0, Some(&a))]),
            vec![vec![1]]
        );
        // A link that gave another node id is never this replica's, even
        // from its very address.
        assert_eq!(
            of(&w, &[link(1, "10.0.0.1", 7001, Some(&b))]),
            vec![Vec::<u64>::new()]
        );
        // Without a node id: by address, with brackets, mapped IPv4, the TLS
        // port or the announced one.
        let w = [wanted(&a, &["::1", "10.0.0.1"], &[7001, 17001, 9000])];
        assert_eq!(of(&w, &[link(1, "[::1]", 7001, None)]), vec![vec![1]]);
        assert_eq!(
            of(&w, &[link(2, "::ffff:10.0.0.1", 17001, None)]),
            vec![vec![2]]
        );
        assert_eq!(of(&w, &[link(3, "10.0.0.1", 9000, None)]), vec![vec![3]]);
        // NAT: from an address the cluster does not have, by the port.
        assert_eq!(of(&w, &[link(4, "172.16.0.7", 7001, None)]), vec![vec![4]]);
        // Listening port 0 (none announced): not by port alone.
        let w0 = [wanted(&a, &["10.0.0.1"], &[7001])];
        assert_eq!(
            of(&w0, &[link(5, "172.16.0.7", 0, None)]),
            vec![Vec::<u64>::new()]
        );
        // By port alone only when that link is no other wanted replica's
        // address, and an exact match wins over a port-only one.
        let w2 = [
            wanted(&a, &["10.0.0.1"], &[7001]),
            wanted(&b, &["10.0.0.2"], &[7001]),
        ];
        assert_eq!(
            of(&w2, &[link(6, "10.0.0.2", 7001, None)]),
            vec![Vec::<u64>::new(), vec![6]]
        );
        assert_eq!(
            of(
                &w2,
                &[
                    link(7, "10.0.0.1", 7001, None),
                    link(8, "172.16.0.7", 7001, None)
                ]
            ),
            vec![vec![7], vec![8]]
        );
        // Two replicas of an earlier release behind one NAT, on one port:
        // each link is either's by the port alone, and neither counts until
        // both links have caught up.
        let found = super::links_of_replicas(
            &w2,
            &[
                link(10, "172.16.0.7", 7001, None),
                link(11, "172.16.0.8", 7001, None),
            ],
        );
        assert!(found.iter().all(|f| f.all && f.ids == vec![10, 11]));
        assert!(!found[0].caught_up(|id| id == 10));
        assert!(found[0].caught_up(|_| true));
        // A link with a node id does not stand in for one without.
        assert_eq!(
            of(&w2, &[link(9, "172.16.0.7", 7001, Some(&"c".repeat(40)))]),
            vec![Vec::<u64>::new(), Vec::<u64>::new()]
        );
    }

    /// A replica back by partial resync with an N-byte backlog is counted by
    /// `WAIT` only once it has acknowledged the N bytes: not at the offset it
    /// continued from, and at that offset plus N.
    #[tokio::test]
    async fn a_partial_resync_counts_once_its_backlog_is_acknowledged() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        state.backlog_active.store(true, Ordering::Relaxed);
        hub.send(HubMsg::Resume { offset: 100 }).unwrap();
        let write = b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$1\r\nv\r\n".to_vec();
        let n = write.len() as u64;
        propagate(&hub, write);
        settle(&hub).await;

        let mut targets = super::WaitTargets::default();
        assert_eq!(targets.count(&state), 0);
        let (registration, mut rx) = registration(7001, 7001);
        // Not under an id this master has given up since it was asked.
        let (reply, answer) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Continue {
            registration,
            repl_id: super::generate_repl_id(),
            offset: 100,
            reply,
        })
        .unwrap();
        let registration = answer.await.unwrap().expect_err("another stream's id");
        let (reply, answer) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Continue {
            registration,
            repl_id: state.repl_id(),
            offset: 100,
            reply,
        })
        .unwrap();
        assert!(
            answer.await.unwrap().is_ok(),
            "the backlog holds offset 100"
        );
        assert_eq!(rx.recv().await.unwrap().len() as u64, n);

        let progress = state.replica(7001).unwrap();
        assert_eq!(progress.sent.load(Ordering::Relaxed), n);
        assert_eq!(targets.count(&state), 0, "acknowledged nothing yet");
        hub.send(HubMsg::AckOffset {
            replica_id: 7001,
            offset: 100,
        })
        .unwrap();
        settle(&hub).await;
        assert_eq!(targets.count(&state), 0, "acknowledged none of the backlog");
        hub.send(HubMsg::AckOffset {
            replica_id: 7001,
            offset: 100 + n - 1,
        })
        .unwrap();
        settle(&hub).await;
        assert_eq!(targets.count(&state), 0, "acknowledged part of the backlog");
        hub.send(HubMsg::AckOffset {
            replica_id: 7001,
            offset: 100 + n,
        })
        .unwrap();
        settle(&hub).await;
        assert_eq!(targets.count(&state), 1);
    }

    /// A replica that goes is dropped from a `WAIT`'s targets, and no longer
    /// counted.
    #[tokio::test]
    async fn a_replica_that_goes_leaves_the_wait_targets() {
        let state = Arc::new(ReplState::new_master());
        let hub = start_hub(Arc::clone(&state));
        let (r, _rx) = registration(7002, 7002);
        hub.send(HubMsg::RegisterChannel {
            addr: r.addr,
            peer_ip: r.peer_ip,
            peer_port: r.peer_port,
            tx: r.tx,
            replica_id: 7002,
            pending_bytes: r.pending_bytes,
            base: 0,
            slot_imports: false,
        })
        .unwrap();
        await_connected(&state, 1).await;
        hub.send(HubMsg::AckOffset {
            replica_id: 7002,
            offset: 0,
        })
        .unwrap();
        settle(&hub).await;

        let mut targets = super::WaitTargets::default();
        assert_eq!(targets.count(&state), 1);
        assert!(targets.0.contains_key(&7002));
        hub.send(HubMsg::Deregister(7002)).unwrap();
        await_connected(&state, 0).await;
        assert_eq!(targets.count(&state), 0);
        assert!(!targets.0.contains_key(&7002));
    }

    /// A replica still loading its full sync is not counted, however far it
    /// has acknowledged, until it is online.
    #[test]
    fn a_replica_not_online_is_not_counted() {
        let state = ReplState::new_master();
        let progress = state.register_replica(7003, "127.0.0.1".into(), 7003, 0);
        let mut targets = super::WaitTargets::default();
        for not_yet in [ReplicaState::WaitBgsave, ReplicaState::SendBulk] {
            progress.set_state(not_yet);
            progress.acked.store(1_000, Ordering::Relaxed);
            assert_eq!(targets.count(&state), 0, "{not_yet:?}");
            assert_eq!(
                ReplState::count_reached(&state.wait_targets()),
                0,
                "{not_yet:?}"
            );
        }
        progress.set_state(ReplicaState::Online);
        assert_eq!(targets.count(&state), 1);
        assert_eq!(ReplState::count_reached(&state.wait_targets()), 1);
    }

    /// A replica whose full-sync payload is being written is timed out on
    /// its taking part of it: not before `repl-timeout` has passed since the
    /// last part, and not once the payload is all written.
    #[test]
    fn a_replica_is_timed_out_on_its_full_sync_payload() {
        let state = ReplState::new_master();
        let progress = state.register_replica(7004, "127.0.0.1".into(), 7004, 0);
        state.repl_timeout_secs.store(1, Ordering::Relaxed);
        for sending in [ReplicaState::WaitBgsave, ReplicaState::SendBulk] {
            progress.set_state(sending);
            assert_eq!(state.replica_is_done(7004), None, "{sending:?}");
            progress.note_sync_progress();
            assert_eq!(state.replica_is_done(7004), None, "{sending:?}");
            std::thread::sleep(std::time::Duration::from_millis(1_200));
            assert_eq!(state.replica_is_done(7004), Some(true), "{sending:?}");
            progress.note_sync_progress();
            assert_eq!(state.replica_is_done(7004), None, "{sending:?}");
            std::thread::sleep(std::time::Duration::from_millis(1_200));
            progress.note_sync_written();
            assert_eq!(state.replica_is_done(7004), None, "{sending:?}");
        }
    }

    /// `register_replica_at` registers a replica with the `sent` and state
    /// it is given, and wakes the waiters: a `WAIT` counts it once it has
    /// acknowledged that much.
    #[tokio::test]
    async fn a_replica_registered_with_a_backlog_wakes_waiters_and_counts_after_it() {
        let state = Arc::new(ReplState::new_master());
        let woken = state.replicas_changed.notified();
        tokio::pin!(woken);
        woken.as_mut().enable();
        state.register_replica_at(7004, "127.0.0.1".into(), 7004, 50, 37, ReplicaState::Online);
        woken.await;
        let seen = state.replica(7004).unwrap();
        assert_eq!(seen.sent.load(Ordering::Relaxed), 37);
        assert_eq!(seen.state(), ReplicaState::Online);
        let mut targets = super::WaitTargets::default();
        assert_eq!(targets.count(&state), 0);
        seen.acked.store(50 + 37, Ordering::Relaxed);
        assert_eq!(targets.count(&state), 1);
    }

    /// A replica continued with nothing to send it (it has every write) is
    /// counted by `WAIT`, the shutdown's wait and the per-link wait only
    /// once it has itself acknowledged the offset it continued from: not on
    /// registering, not on an acknowledgement below it (what its AOF held),
    /// and at once on one that reaches it.
    #[test]
    fn a_replica_continued_with_no_backlog_counts_from_its_own_acknowledgement() {
        let state = ReplState::new_master();
        let progress =
            state.register_replica_at(7005, "127.0.0.1".into(), 7005, 500, 0, ReplicaState::Online);
        let mut targets = super::WaitTargets::default();
        assert_eq!(targets.count(&state), 0, "registered");
        assert_eq!(ReplState::count_reached(&state.wait_targets()), 0);
        assert!(!progress.reached(0));
        for below in [0, 120, 499] {
            progress.acked.store(below, Ordering::Relaxed);
            assert_eq!(targets.count(&state), 0, "acknowledged {below}");
        }
        progress.acked.store(500, Ordering::Relaxed);
        assert_eq!(targets.count(&state), 1);
        assert_eq!(ReplState::count_reached(&state.wait_targets()), 1);
        // What is sent after it is counted from there.
        progress.sent.store(30, Ordering::Relaxed);
        assert_eq!(ReplState::count_reached(&state.wait_targets()), 0);
        progress.acked.store(530, Ordering::Relaxed);
        assert_eq!(ReplState::count_reached(&state.wait_targets()), 1);
    }

    /// A master that becomes a replica keeps where its own stream stands as
    /// where its dataset stands: its replica, promoted, continues it from
    /// there. Not when the stream did not count every write.
    #[test]
    fn a_demoted_master_keeps_its_own_stream_position() {
        let s = ReplState::new_master();
        s.backlog_active.store(true, Ordering::Relaxed);
        s.repl_offset.store(1234, Ordering::Relaxed);
        let id = s.repl_id();
        s.become_slave();
        let point = s.resync_point.lock().clone().expect("a resync point");
        assert_eq!((point.repl_id.as_str(), point.offset), (id.as_str(), 1234));
        assert_ne!(s.repl_id(), id);
        // Already a replica: a re-point keeps what it has.
        s.become_slave();
        assert_eq!(s.resync_point.lock().as_ref().map(|p| p.offset), Some(1234));

        let quiet = ReplState::new_master();
        quiet.repl_offset.store(99, Ordering::Relaxed);
        quiet.become_slave();
        assert!(quiet.resync_point.lock().is_none());
    }

    /// A promotion left pending, its compaction links still to be made, is
    /// demoted as a master: made a replica, the node keeps where its own
    /// stream stands, and the promotion's thread then ends nothing. The
    /// thread of an earlier promotion ends no later one.
    #[test]
    fn a_pending_promotion_is_demoted_as_a_master() {
        let s = ReplState::new_master();
        s.become_slave();
        s.backlog_active.store(true, Ordering::Relaxed);
        s.repl_offset.store(1234, Ordering::Relaxed);
        // As `become_master` leaves a promotion made inside a write.
        let pending = |seq: u64| {
            let _promotion = s.promotion.lock();
            s.promotion_pending.store(true, Ordering::SeqCst);
            s.promotion_seq.store(seq, Ordering::SeqCst);
        };
        pending(1);
        let id = s.repl_id();
        s.become_slave();
        let point = s.resync_point.lock().clone().expect("a resync point");
        assert_eq!((point.repl_id.as_str(), point.offset), (id.as_str(), 1234));
        assert!(!s.end_pending_promotion(1));
        assert!(s.is_slave());

        pending(3);
        assert!(!s.end_pending_promotion(2));
        assert!(s.is_slave());
        assert!(s.end_pending_promotion(3));
        assert!(!s.is_slave());
    }

    /// Link state drives both `ROLE` and `master_link_status`; "up" must mean
    /// synced and streaming, not merely "a socket exists".
    #[test]
    fn link_is_up_only_when_connected() {
        use super::LinkState;
        let s = ReplState::new_master();
        assert_eq!(s.link_state(), LinkState::Connect);
        assert!(!s.slave_link_up.load(Ordering::Acquire));

        for not_up in [LinkState::Connecting, LinkState::Sync] {
            s.set_link_state(not_up);
            assert!(!s.slave_link_up.load(Ordering::Acquire), "{not_up:?}");
            assert_eq!(s.master_last_io_seconds_ago(), -1);
            assert!(s.master_link_down_since_seconds().is_some());
        }

        s.set_link_state(LinkState::Connected);
        s.note_master_io();
        assert!(s.slave_link_up.load(Ordering::Acquire));
        assert_eq!(s.master_last_io_seconds_ago(), 0);
        assert_eq!(s.master_link_down_since_seconds(), None);

        s.set_link_state(LinkState::Connect);
        assert!(!s.slave_link_up.load(Ordering::Acquire));
        assert_eq!(s.master_last_io_seconds_ago(), -1);
    }

    /// Array writes must propagate to replicas, reads must not.
    #[test]
    fn array_write_commands_are_replicated() {
        for cmd in [
            "ARSET",
            "ARMSET",
            "ARDEL",
            "ARDELRANGE",
            "ARINSERT",
            "ARRING",
            "ARSEEK",
        ] {
            assert!(super::is_write_command(cmd), "{cmd} must replicate");
        }
        for cmd in [
            "ARGET",
            "ARMGET",
            "ARGETRANGE",
            "ARLEN",
            "ARCOUNT",
            "ARNEXT",
            "ARSCAN",
            "ARGREP",
            "AROP",
            "ARLASTITEMS",
            "ARINFO",
        ] {
            assert!(!super::is_write_command(cmd), "{cmd} must not replicate");
        }
    }
}

#[cfg(test)]
mod backlog_tests {
    use super::*;

    /// A full sync counts as completed once it is loaded and streamed from,
    /// once: a cluster node that completes a promotion after one is not
    /// fenced for the dataset it loaded at startup.
    #[test]
    fn a_full_sync_counts_once_it_is_loaded_and_streamed() {
        let r = ReplState::new_master();
        r.note_in_step();
        assert_eq!(r.full_syncs_completed.load(Ordering::SeqCst), 0);
        r.note_full_sync_started();
        assert_eq!(r.full_syncs_completed.load(Ordering::SeqCst), 0);
        r.note_in_step();
        r.note_in_step();
        assert_eq!(r.full_syncs_completed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_backlog_serves_what_follows_an_offset_while_it_still_has_it() {
        let mut b = Backlog::new();
        assert_eq!(
            b.after(0),
            None,
            "nothing to continue from before a full sync"
        );
        b.push(b"ignored", 1 << 20);
        assert_eq!(b.end, 0);

        b.align(100);
        assert_eq!((b.start(), b.end), (100, 100));
        assert_eq!(b.after(100), Some(Vec::new()));
        b.push(b"abcde", 1 << 20);
        b.push(b"fgh", 1 << 20);
        assert_eq!((b.start(), b.end), (100, 108));
        assert_eq!(b.after(100).unwrap(), b"abcdefgh");
        assert_eq!(b.after(105).unwrap(), b"fgh");
        assert_eq!(b.after(108).unwrap(), b"");
        assert_eq!(b.after(99), None, "before the backlog starts");
        assert_eq!(b.after(109), None, "ahead of the stream");

        // A second full sync cut where the backlog ends leaves it whole…
        b.align(108);
        assert_eq!(b.after(100).unwrap(), b"abcdefgh");
        // …one cut anywhere else starts it again.
        b.align(500);
        assert_eq!((b.start(), b.end), (500, 500));
        assert_eq!(b.after(105), None);

        b.give_up();
        assert_eq!(b.after(500), None);
    }

    #[test]
    fn the_backlog_keeps_only_its_capacity() {
        let capacity = 16 * 1024;
        let mut b = Backlog::new();
        b.align(0);
        let chunk = vec![b'x'; 1000];
        for _ in 0..40 {
            b.push(&chunk, capacity);
        }
        assert_eq!(b.end, 40_000);
        assert_eq!(b.buf.len(), capacity);
        assert_eq!(b.start(), 40_000 - capacity as u64);
        assert!(b.after(b.start()).is_some());
        assert!(b.after(b.start() - 1).is_none());
        // One payload larger than the whole backlog: its tail is kept.
        let big: Vec<u8> = (0..capacity * 2).map(|i| (i % 251) as u8).collect();
        b.push(&big, capacity);
        assert_eq!(b.buf.len(), capacity);
        assert_eq!(b.after(b.start()).unwrap(), &big[capacity..]);
    }

    #[test]
    fn psync_arguments() {
        let id = "a".repeat(40);
        let req = PsyncRequest::parse(&[b"PSYNC", id.as_bytes(), b"101"]).unwrap();
        assert_eq!((req.repl_id.as_str(), req.offset), (id.as_str(), 101));
        assert!(PsyncRequest::parse(&[b"PSYNC", b"?", b"-1"]).is_none());
        assert!(PsyncRequest::parse(&[b"PSYNC", id.as_bytes(), b"-1"]).is_none());
        assert!(PsyncRequest::parse(&[b"PSYNC", id.as_bytes(), b"0"]).is_none());
        assert!(PsyncRequest::parse(&[b"SYNC"]).is_none());
    }

    #[test]
    fn diskless_load_spellings() {
        assert_eq!(flush_before_load("disabled"), Some(true));
        assert_eq!(flush_before_load("flushdb"), Some(true));
        assert_eq!(flush_before_load("on-empty-db"), Some(true));
        assert_eq!(flush_before_load("swapdb"), Some(false));
        assert_eq!(flush_before_load("sometimes"), None);
    }
}

#[cfg(test)]
mod slot_imports_tests {
    use super::*;

    fn link(promotions: Arc<AtomicU64>) -> ClusterLink {
        ClusterLink {
            master_node: Box::new(|| None),
            take_over: Box::new(|_, _| false),
            standing: Box::new(|| false),
            slot_imports: Box::new(move |event| {
                if matches!(event, SlotImportsEvent::Promoted) {
                    promotions.fetch_add(1, Ordering::SeqCst);
                }
            }),
        }
    }

    /// The cluster layer is told of every promotion, with a resync point or
    /// not: it re-sends its markers then (#741 review).
    #[test]
    fn every_promotion_tells_the_cluster_layer() {
        let promotions = Arc::new(AtomicU64::new(0));
        let state = ReplState::new_master();
        state.install_cluster_link(link(Arc::clone(&promotions)));
        state.become_master();
        assert_eq!(promotions.load(Ordering::SeqCst), 1);
        state.become_master();
        assert_eq!(promotions.load(Ordering::SeqCst), 2);
    }

    async fn barrier(hub: &HubTx) {
        let (done, wait) = tokio::sync::oneshot::channel();
        hub.send(HubMsg::Barrier(done)).unwrap();
        wait.await.unwrap();
    }

    fn drained(rx: &mut mpsc::UnboundedReceiver<ReplPayload>) -> Vec<Vec<u8>> {
        let mut got = Vec::new();
        while let Ok(payload) = rx.try_recv() {
            got.push(payload.to_vec());
        }
        got
    }

    /// Markers go to the replicas that asked for them only, the `SYNC` form
    /// first, and are not part of the stream: no backlog keeps them, and
    /// what a replica has been sent of the stream does not count them. A
    /// replica that did not ask (one of an earlier release) is sent the
    /// stream alone, byte for byte.
    #[tokio::test]
    async fn markers_go_only_to_replicas_that_asked_and_outside_the_stream() {
        let state = Arc::new(ReplState::new_master());
        state.sends_slot_imports.store(true, Ordering::Relaxed);
        let hub = start_hub(Arc::clone(&state));
        state.send_slot_imports(b"LIVE-1".to_vec(), b"SYNC-1".to_vec());
        let mut rxs = Vec::new();
        for (id, takes) in [(31_u64, true), (32, false)] {
            let (tx, rx) = mpsc::unbounded_channel();
            hub.send(HubMsg::RegisterChannel {
                addr: format!("replica-{id}"),
                peer_ip: "127.0.0.1".into(),
                peer_port: id as u16,
                tx,
                replica_id: id,
                pending_bytes: Arc::default(),
                base: 0,
                slot_imports: takes,
            })
            .unwrap();
            rxs.push(rx);
        }
        let write = b"*1\r\n$4\r\nPING\r\n".to_vec();
        propagate(&hub, write.clone());
        state.send_slot_imports(b"LIVE-2".to_vec(), b"SYNC-2".to_vec());
        propagate(&hub, write.clone());
        barrier(&hub).await;
        assert_eq!(
            drained(&mut rxs[0]),
            vec![
                b"SYNC-1".to_vec(),
                write.clone(),
                b"LIVE-2".to_vec(),
                write.clone()
            ]
        );
        assert_eq!(drained(&mut rxs[1]), vec![write.clone(), write.clone()]);
        for id in [31, 32] {
            let sent = state.replica(id).unwrap().sent.load(Ordering::Relaxed);
            assert_eq!(sent, 2 * write.len() as u64, "replica {id}");
        }
        // A replica attached later is sent the last `SYNC` form first.
        let (tx, mut rx) = mpsc::unbounded_channel();
        hub.send(HubMsg::RegisterChannel {
            addr: "replica-33".into(),
            peer_ip: "127.0.0.1".into(),
            peer_port: 33,
            tx,
            replica_id: 33,
            pending_bytes: Arc::default(),
            base: 0,
            slot_imports: true,
        })
        .unwrap();
        barrier(&hub).await;
        assert_eq!(drained(&mut rx), vec![b"SYNC-2".to_vec()]);
    }

    /// A master that does not send markers (outside cluster mode, or acting
    /// as an earlier release) sends none, whatever a replica asked.
    #[test]
    fn a_master_that_does_not_send_markers_adds_no_word() {
        let state = ReplState::new_master();
        assert!(!state.sends_slot_imports_to(true));
        assert_eq!(state.psync_words(false, true), "");
        state.sends_slot_imports.store(true, Ordering::Relaxed);
        assert!(!state.sends_slot_imports_to(false));
        assert!(state.psync_words(false, true).ends_with(" slot-imports"));
        assert!(psync_reply_has_slot_imports(
            "+CONTINUE 0123456789012345678901234567890123456789 slot-imports"
        ));
    }
}

#[cfg(test)]
mod promotion_tests {
    use super::*;

    fn link(
        master: Arc<parking_lot::Mutex<Option<String>>>,
        standing: Arc<AtomicBool>,
    ) -> ClusterLink {
        ClusterLink {
            master_node: Box::new(move || master.lock().clone()),
            take_over: Box::new(|_, _| false),
            standing: Box::new(move || standing.load(Ordering::SeqCst)),
            slot_imports: Box::new(|_| {}),
        }
    }

    /// A cluster replica takes no full sync while it stands in an election
    /// to replace its master, nor once the cluster view has it a master (a
    /// promotion being saved); otherwise it does. Outside a cluster, always.
    #[test]
    fn a_replica_being_promoted_takes_no_full_sync() {
        let rs = ReplState::new_master();
        assert_eq!(rs.cluster_promoting(), None, "no cluster");
        let master = Arc::new(parking_lot::Mutex::new(Some("m".repeat(40))));
        let standing = Arc::new(AtomicBool::new(false));
        rs.install_cluster_link(link(Arc::clone(&master), Arc::clone(&standing)));
        assert_eq!(rs.cluster_promoting(), None);
        standing.store(true, Ordering::SeqCst);
        assert!(
            rs.cluster_promoting()
                .is_some_and(|w| w.contains("stands in an election"))
        );
        standing.store(false, Ordering::SeqCst);
        *master.lock() = None;
        assert!(
            rs.cluster_promoting()
                .is_some_and(|w| w.contains("the cluster has it a master"))
        );
    }
}
