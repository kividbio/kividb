use clap::Parser;

/// The values `tls-auth-clients` accepts.
pub const TLS_AUTH_CLIENTS: [&str; 3] = ["yes", "no", "optional"];

/// `tls-auth-clients-allowed-names` as a list of names, lower case: words
/// separated by spaces or commas, each a DNS name, or `*.` and one, where
/// `*` stands for exactly one label, as it does in a certificate. Empty:
/// any name. `Err` says which word is neither.
pub fn allowed_names(value: &str) -> Result<Vec<String>, String> {
    value
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|name| !name.is_empty())
        .map(|name| {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            let label = |label: &str| {
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            };
            if name
                .strip_prefix("*.")
                .unwrap_or(&name)
                .split('.')
                .all(label)
            {
                Ok(name)
            } else {
                Err(format!(
                    "'{name}' is not a DNS name, nor '*.' and one: '*' may only be the whole \
                     first label"
                ))
            }
        })
        .collect()
}

/// Whether `name`, as a certificate gives it, matches `pattern`, one of
/// [`allowed_names`]: the same name, in any case, or for `*.parent` one label
/// more than `parent`.
#[cfg_attr(not(feature = "tls"), allow(dead_code))]
pub fn allowed_name_matches(pattern: &str, name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    match pattern.strip_prefix("*.") {
        Some(parent) => name
            .strip_suffix(parent)
            .and_then(|head| head.strip_suffix('.'))
            .is_some_and(|label| !label.is_empty() && !label.contains('.')),
        None => name == pattern,
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Default, PartialEq)]
pub enum IoModel {
    #[default]
    Auto, // io_uring if available, tokio fallback
    Uring, // force io_uring, fail if unavailable
    Tokio, // always use tokio
}

/// `lua-parallel-scripts`: which scripts may run beside others (see
/// docs/SCRIPTS.md). `yes` and `no` also as `true` and `false`, as the
/// setting was once a flag.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ParallelScripts {
    /// Every script runs alone.
    No,
    /// A script whose keys share hash tags runs beside others, under their
    /// locks; any other runs alone.
    Tags,
    /// Those, and a script that keeps to its keys and has none with a tag,
    /// under its keys' locks.
    #[default]
    Yes,
}

impl ParallelScripts {
    pub fn name(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Tags => "tags",
            Self::Yes => "yes",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "no" | "false" => Some(Self::No),
            "tags" => Some(Self::Tags),
            "yes" | "true" => Some(Self::Yes),
            _ => None,
        }
    }
}

fn parse_parallel_scripts(value: &str) -> Result<ParallelScripts, String> {
    ParallelScripts::parse(value).ok_or_else(|| format!("expected yes, tags or no, got '{value}'"))
}

/// `enable-debug-command`: who may run `DEBUG`, as in Redis.
#[derive(clap::ValueEnum, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DebugCommand {
    /// Nobody.
    #[default]
    No,
    /// Any client its ACL user allows.
    Yes,
    /// Only clients on loopback.
    Local,
}

impl DebugCommand {
    pub fn name(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Yes => "yes",
            Self::Local => "local",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "no" => Some(Self::No),
            "yes" => Some(Self::Yes),
            "local" => Some(Self::Local),
            _ => None,
        }
    }

    /// Whether a client at `peer_addr` may run `DEBUG`.
    pub fn allows(self, peer_addr: &str) -> bool {
        match self {
            Self::No => false,
            Self::Yes => true,
            Self::Local => crate::protected_mode::is_local(peer_addr),
        }
    }
}

/// What `kividb --version` prints after the name: the version, and which of
/// the release's builds this is (`update_check::variant`), since the
/// `kividb` and `kividb-full` packages install the same `/usr/bin/kividb`
/// (#732).
#[cfg(all(feature = "lua", feature = "tls"))]
const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (full build: Lua, TLS)");
#[cfg(all(feature = "lua", not(feature = "tls")))]
const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (lua build: Lua, no TLS)");
#[cfg(all(not(feature = "lua"), feature = "tls"))]
const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (tls build: TLS, no Lua)");
#[cfg(all(not(feature = "lua"), not(feature = "tls")))]
const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (default build: no Lua, no TLS)"
);

#[derive(Parser, Debug, Clone)]
#[command(
    name = "kividb",
    about = "Fast Redis-compatible store",
    after_help = "Any other configuration directive (see CONFIG GET *) is accepted as `--<directive> <value>`, as redis-server takes it: --appendonly yes --save \"900 1\". A flag above wins over the same directive; a directive wins over the config file.",
    version = VERSION,
    author = env!("CARGO_PKG_AUTHORS")
)]
pub struct Config {
    /// Port to listen
    #[arg(long, default_value_t = 6380)]
    pub port: u16,

    /// Addresses to listen on, separated by spaces, as in Redis: `*` is
    /// every IPv4 address, `::*` every IPv6 address, and a `-` in front
    /// passes an address over where the host does not have it (`--bind
    /// "127.0.0.1 -::1"`)
    #[arg(long, default_value = crate::listen::DEFAULT_BIND)]
    pub bind: String,

    /// While the default user has no password, accept clients from this
    /// machine only (Redis `protected-mode`). See `src/protected_mode.rs`.
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub protected_mode: bool,

    /// Whether `bind` was set (on the command line or in the configuration
    /// file). Protected mode applies only while it was not, as in Redis
    /// before 7: listening on every address by choice is a choice.
    #[arg(skip)]
    pub bind_explicit: bool,

    /// Who may run DEBUG: no (nobody), yes, or local (loopback clients
    /// only). Startup only.
    #[arg(long, default_value = "no", value_enum, ignore_case = true)]
    pub enable_debug_command: DebugCommand,

    /// Number of worker threads (0 = auto)
    #[arg(long, default_value_t = 0)]
    pub threads: usize,

    /// Bind each io_uring worker to a CPU of its own: off, or auto (worker
    /// N on the N-th CPU the process may use, when the workers are as many
    /// as those CPUs). See docs/CONFIGURATION.md.
    #[arg(long, default_value = "off", value_enum)]
    pub worker_cpu_affinity: crate::cpus::WorkerCpuAffinity,

    /// Helper threads that link the vectors written to HNSW indexes into
    /// their graphs: a number (0: each write links its own vector, as 1.2
    /// did) or auto (none under a CPU quota or below 8 CPUs, otherwise
    /// (CPUs - 2) / 2). Startup only. See docs/SEARCH.md.
    #[arg(long, default_value = "auto", value_parser = parse_index_threads)]
    pub search_index_threads: crate::vector::backlog::IndexThreads,

    /// Enable append-only file persistence
    #[arg(long, default_value_t = false)]
    pub aof: bool,

    /// When the append-only file is synced to disk: `always`, before the
    /// reply to each write, as in Redis; `everysec`, once a second. `no` is
    /// taken as `everysec`.
    #[arg(long, default_value = "everysec")]
    pub appendfsync: String,

    /// Start a rewritten AOF with a KDB image of the dataset, so recovery loads
    /// the bulk at snapshot speed and replays only what came after it.
    /// Disable to emit the plain command log older builds produce.
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub aof_preamble: bool,

    /// Which scripts run beside each other instead of one at a time for the
    /// whole server: `yes` (the default) runs a script whose KEYS share a
    /// hash tag under its tag's lock, and a script that keeps to KEYS none
    /// of which has a tag under its keys' locks; `tags` only the first
    /// kind; `no` none. A script run that way may not touch a key outside
    /// its KEYS' tags or keys. It means something only in a build with Lua.
    /// See docs/SCRIPTS.md.
    #[arg(long, default_value = "yes", value_parser = parse_parallel_scripts, num_args = 1)]
    pub lua_parallel_scripts: ParallelScripts,

    /// Serve the connections that keep one hash tag busy with scripts sent
    /// several together (pipelined) from one io_uring worker, and spread the
    /// busy tags over the workers. It means something only in a build with
    /// Lua, on io_uring. See docs/SCRIPTS.md.
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub lua_connection_affinity: bool,

    /// An int8 first pass in FLAT KNN scans over many candidates, re-scored
    /// exactly: the same replies. See docs/CONFIGURATION.md.
    #[arg(long, default_value = "no", value_parser = parse_yes_no, num_args = 1)]
    pub search_flat_int8: bool,

    /// Rewrite the AOF once it has grown this much past its post-rewrite size,
    /// as a percentage (0 = never rewrite automatically).
    #[arg(long, default_value_t = 100)]
    pub aof_rewrite_percentage: u64,

    /// Never rewrite automatically below this size, in bytes. Keeps a small
    /// log from rewriting constantly just because it doubled.
    #[arg(long, default_value_t = 64 * 1024 * 1024)]
    pub aof_rewrite_min_size: u64,

    /// Number of databases
    #[arg(long, default_value_t = 16)]
    pub databases: usize,

    /// Max memory (0 = unlimited): bytes, or with a unit as in Redis (`3gb`,
    /// `512mb`). Once the process uses more, writes are refused with an OOM
    /// error.
    #[arg(long, default_value_t = 0, value_parser = parse_memory_flag)]
    pub maxmemory: usize,

    /// Idle time before a private client query buffer is released. Hidden so
    /// integration tests can shorten the maintenance interval deterministically.
    #[arg(long, default_value_t = 2000, hide = true)]
    pub query_buffer_idle_resize_after_ms: u64,

    /// What to do when `maxmemory` is reached (Redis `maxmemory-policy`):
    ///   noeviction — refuse the write
    ///   allkeys-lru | allkeys-lfu | allkeys-lrm | allkeys-random — delete
    ///            keys to make room: the least recently used, least
    ///            frequently used, least recently modified, or any
    ///   volatile-lru | volatile-lfu | volatile-lrm | volatile-random |
    ///   volatile-ttl — the same, among keys with a TTL only; or the one
    ///            nearest to expiring
    #[arg(long, default_value = "noeviction")]
    pub maxmemory_policy: String,

    /// How many keys are looked at to choose the one to evict (Redis
    /// `maxmemory-samples`).
    #[arg(long, default_value_t = 5)]
    pub maxmemory_samples: usize,

    /// How slowly a key's use count grows, for the LFU policies (Redis
    /// `lfu-log-factor`).
    #[arg(long, default_value_t = 10)]
    pub lfu_log_factor: u32,

    /// Record every key's use whatever the eviction policy, so that `OBJECT
    /// IDLETIME` and `OBJECT FREQ` report it under `noeviction` too, as
    /// Redis's do. Off by default: it costs every command about 50
    /// instructions, see `eviction::key_access_tracking`.
    #[arg(long, default_value = "no", value_parser = parse_yes_no, num_args = 1)]
    pub key_access_tracking: bool,

    /// Minutes for a key's use count to fall by one, for the LFU policies
    /// (Redis `lfu-decay-time`). 0 = it never falls.
    #[arg(long, default_value_t = 1)]
    pub lfu_decay_time: u32,

    /// Move string values off the slabs deletes have left sparse, so that
    /// their memory goes back to the system (Redis `activedefrag`; see
    /// `src/compaction.rs`). On unless switched off.
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub activedefrag: bool,

    /// Give the system allocator's free pages back to the system once what
    /// is allocated has fallen far and the server is idle (#753; see
    /// `src/give_back.rs`). On unless switched off.
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub allocator_give_back: bool,

    /// Turn transparent huge pages off at startup for all of the process's
    /// memory but what asks for them, the blocks of vector indexes (Redis
    /// `disable-thp`; see `memory_use::disable_thp`). On unless switched
    /// off; startup only.
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub disable_thp: bool,

    /// Waste in the slabs under which active defrag does not start (Redis
    /// `active-defrag-ignore-bytes`).
    #[arg(long, default_value_t = 64 << 20)]
    pub active_defrag_ignore_bytes: u64,

    /// Waste, as a percentage of what is in the slabs, over which active
    /// defrag starts (Redis `active-defrag-threshold-lower`).
    #[arg(long, default_value_t = 20)]
    pub active_defrag_threshold_lower: u32,

    /// The most of one core an active defrag pass uses, a percentage (Redis
    /// `active-defrag-cycle-max`); the pass started right after a delete on
    /// a quiet server runs without rests until a command arrives.
    #[arg(long, default_value_t = 10)]
    pub active_defrag_cycle_max: u32,

    /// The free room inside the slabs, as a percentage of them, over which
    /// active defrag starts as well (and more than
    /// `active-defrag-slab-waste-bytes`). 0: only the two settings above
    /// start it.
    #[arg(long, default_value_t = 10)]
    pub active_defrag_slab_waste_percent: u32,

    /// The free room inside the slabs, in bytes, over which active defrag
    /// starts as well (and over `active-defrag-slab-waste-percent`).
    #[arg(long, default_value_t = 16 << 20)]
    pub active_defrag_slab_waste_bytes: u64,

    /// The share of a full slab's blocks, as a percentage, that must be free
    /// for active defrag to empty it. 0: full slabs are left alone.
    #[arg(long, default_value_t = 12)]
    pub active_defrag_full_slab_free_percent: u32,

    /// Working directory: where `dump.kdb`, `appendonly.aof`, backups and
    /// `nodes.conf` live (Redis `dir`). Empty = the directory the server was
    /// started in.
    #[arg(long, default_value = "")]
    pub dir: String,

    /// Log level: debug, verbose, notice (or info), warning, nothing.
    /// docs/LOGGING.md says what each shows.
    #[arg(long, default_value = "info")]
    pub loglevel: String,

    /// Write the log to this file, appending, instead of standard error.
    #[arg(long, default_value = "")]
    pub logfile: String,

    /// Log line format: `text`, or `json` — one object per line, for log
    /// pipelines.
    #[arg(long, default_value = "text", value_parser = ["text", "json"])]
    pub log_format: String,

    /// I/O model: auto, uring, tokio
    #[arg(long, default_value = "auto", value_enum)]
    pub io_model: IoModel,

    /// Replicate from master: "host port" (e.g. "127.0.0.1 6379")
    /// Pass as two args: --replicaof 127.0.0.1 6379
    #[arg(long, num_args = 2, value_names = ["HOST", "PORT"])]
    pub replicaof: Option<Vec<String>>,

    /// This replica's announced port (for REPLCONF listening-port)
    /// Defaults to the server's own port.
    #[arg(long, default_value_t = 0)]
    pub replica_announced_port: u16,

    /// This replica's announced address (for REPLCONF ip-address), listed by
    /// the master in `INFO replication` and `ROLE`. Empty = the address it
    /// connects from.
    #[arg(long, alias = "slave-announce-ip", default_value = "")]
    pub replica_announce_ip: String,

    /// Where this replica stands when Sentinel picks one to promote (Redis
    /// `replica-priority`, reported as `slave_priority` by `INFO
    /// replication`): a lower one goes first, and 0 is never promoted.
    #[arg(long, alias = "slave-priority", default_value_t = 100,
          value_parser = clap::value_parser!(u32).range(0..=i32::MAX as i64))]
    pub replica_priority: u32,

    /// Whether Sentinel lists this replica (Redis `replica-announced`,
    /// reported as `replica_announced` by `INFO replication`).
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub replica_announced: bool,

    /// Password required for AUTH (empty = no authentication required)
    #[arg(long, default_value = "")]
    pub requirepass: String,

    /// Path to ACL file (empty = no ACL file, use inline SETUSER rules only)
    #[arg(long, default_value = "")]
    pub aclfile: String,

    /// Slowlog threshold in microseconds (0 = log everything)
    #[arg(long, default_value_t = u64::MAX)]
    pub slowlog_log_slower_than: u64,

    /// Maximum number of slowlog entries to keep
    #[arg(long, default_value_t = 128)]
    pub slowlog_max_len: usize,

    /// Maximum number of ACL LOG entries to keep (`acllog-max-len`); 0
    /// keeps none
    #[arg(long, default_value_t = 128)]
    pub acllog_max_len: usize,

    /// True iff the server should run as a cluster node.
    /// Activated by `--cluster-enabled yes`. Defaults to false (standalone).
    #[arg(long, default_value = "no", value_parser = parse_yes_no, num_args=1)]
    pub cluster_enabled: bool,

    /// Milliseconds without a PONG before a peer is marked PFAIL.
    /// Default 15000 matches Redis. Lower values detect failures faster
    /// but increase false positives under network jitter.
    #[arg(long, default_value_t = 15000)]
    pub cluster_node_timeout: u64,

    /// Path to a config file to load settings from.
    /// Equivalent to passing redis-server /etc/redis.conf.
    #[arg(long, default_value = "/etc/kividb/kividb.conf")]
    pub configfile: String,

    /// Whether the server was started from `configfile`: it was there, and
    /// was read. Only then may `CONFIG REWRITE` write it, as in Redis. A
    /// server started without one used to create the file, and the next
    /// server started with the same path (the default one, shared by every
    /// server on the host) loaded it, `replicaof` and all (#442).
    #[arg(skip)]
    pub configfile_loaded: bool,
    /// The config file's `user <name> <rule>...` lines, each whole, read as
    /// a line of an ACL file is: the users the server starts with, when no
    /// `aclfile` is set. `CONFIG REWRITE` writes the users in effect here.
    #[arg(skip)]
    pub users: Vec<String>,

    /// Whether `--configfile` was given on the command line. A server that
    /// read `/etc/kividb/kividb.conf` only because it is the default path
    /// refuses `CONFIG REWRITE`: on a host with the package installed, every
    /// server started without `--configfile` reads that file, and any one of
    /// them would overwrite it with its own port and `replicaof` (#475).
    #[arg(skip)]
    pub configfile_named: bool,

    /// `client-output-buffer-limit`, from the configuration file (#774):
    /// see [`crate::output_limits`]. The replica class's hard limit is
    /// `repl_replica_max_backlog_bytes`; the one here is not read.
    #[arg(skip)]
    pub client_output_buffer_limit: crate::output_limits::Limits,

    /// What happens when a subscribed client hits `client-output-buffer-limit pubsub`:
    /// `disconnect` (Redis default) or `drop` (discard whole published messages).
    #[arg(long, default_value = "disconnect", value_enum, ignore_case = true)]
    pub pubsub_backpressure: crate::pubsub::BackpressurePolicy,

    /// Port to accept TLS connections on. 0 = TLS disabled.
    /// Separate from `port` so the uring hot-path on `port` is untouched.
    #[arg(long, default_value_t = 0)]
    pub tls_port: u16,

    /// Path to the TLS certificate file (PEM format).
    #[arg(long, default_value_t = String::new())]
    pub tls_cert_file: String,

    /// Path to the TLS private key file (PEM format).
    #[arg(long, default_value_t = String::new())]
    pub tls_key_file: String,

    /// Path to the CA certificate file (PEM) that client certificates are
    /// verified against; see `tls-auth-clients`. Leave empty to not ask
    /// clients for a certificate.
    #[arg(long, default_value_t = String::new())]
    pub tls_ca_cert_file: String,

    /// Whether TLS clients must present a certificate signed by
    /// `tls-ca-cert-file` (Redis `tls-auth-clients`):
    ///   yes      — required; a client without a valid one is refused
    ///   optional — not required, but one that is presented must be valid
    ///   no       — not asked for
    /// Has no effect while `tls-ca-cert-file` is empty.
    #[arg(long, default_value = "yes")]
    pub tls_auth_clients: String,

    /// The names a client certificate must carry to be accepted, separated
    /// by spaces or commas: a client (or replica, or node on the cluster
    /// bus) that presents a certificate is refused unless its subject CN or
    /// one of its DNS names matches one of them. A name is exact, or starts
    /// with `*.`, where `*` stands for exactly one label: `*.db.example`
    /// takes `node-0.db.example`, not `a.b.db.example`. Case does not
    /// matter. Empty (the default): any certificate the CA signed.
    #[arg(long, default_value = "")]
    pub tls_auth_clients_allowed_names: String,

    /// The cluster bus over TLS, and the TLS port announced as this node's
    /// port, so that what nodes open to each other is TLS (Redis
    /// `tls-cluster`). Needs `tls-port`, the certificate, key and CA files.
    #[arg(long, default_value = "no", value_parser = parse_yes_no, num_args = 1)]
    pub tls_cluster: bool,

    /// A replica connects to its master over TLS (Redis `tls-replication`).
    /// Implied by `tls-cluster` in a cluster.
    #[arg(long, default_value = "no", value_parser = parse_yes_no, num_args = 1)]
    pub tls_replication: bool,

    /// Certificate this node presents when it connects to another node
    /// (Redis `tls-client-cert-file`); `tls-cert-file` when empty.
    #[arg(long, default_value = "")]
    pub tls_client_cert_file: String,

    /// Key for `tls-client-cert-file`.
    #[arg(long, default_value = "")]
    pub tls_client_key_file: String,

    /// Whether to ask GitHub at startup for the latest release, and say so
    /// when it is newer than this build (see docs/UPDATE_CHECK.md).
    /// `--update-check no` turns it off, as does KIVIDB_NO_UPDATE_CHECK=1.
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub update_check: bool,

    /// Where the update check asks: a releases/latest page that redirects to
    /// the newest release's tag (https:// only).
    #[arg(long, default_value = crate::update_check::DEFAULT_URL)]
    pub update_check_url: String,

    /// Health check: send PING to the server this configuration describes,
    /// then exit 0 on PONG and 1 otherwise, within about a second. Starts no
    /// server. Reads the port, TLS and `requirepass` from the other options
    /// and the config file; the password in KIVIDB_PASSWORD comes first. For
    /// images with no shell: `["CMD", "kividb", "--ping"]`. See
    /// docs/CONFIGURATION.md.
    #[arg(long)]
    pub ping: bool,

    /// The address `--ping` connects to.
    #[arg(long, default_value = "127.0.0.1")]
    pub ping_host: String,

    /// The port `--ping` connects to; 0 (the default) is `port`, or
    /// `tls-port` over TLS when `port` is 0. The TLS port is spoken to over
    /// TLS.
    #[arg(long, default_value_t = 0)]
    pub ping_port: u16,

    /// Keyspace notification events to publish (empty = disabled).
    #[arg(long, default_value = "")]
    pub notify_keyspace_events: String,

    /// Max bytes a master will queue for a single replica that isn't keeping up
    /// (Redis's `client-output-buffer-limit slave <hard-limit>`, which sets
    /// it too). Once exceeded the replica is disconnected — it must
    /// full-resync to catch back up — rather than letting the queue grow
    /// without bound. 0 is no limit, and lifts
    /// `repl-replica-sync-max-backlog-bytes` too. Settable at runtime.
    #[arg(long, default_value_t = 268_435_456)]
    pub repl_replica_max_backlog_bytes: u64,

    /// Max bytes a master will queue for a replica during its full sync, from
    /// the cut until the replica has loaded the dataset and drained its queue
    /// to a quarter of `repl-replica-max-backlog-bytes`. The replica reads nothing of the
    /// stream while it loads, so everything written meanwhile waits in the
    /// queue (#305). The larger of the two applies. Settable at runtime.
    #[arg(long, default_value_t = 1_073_741_824)]
    pub repl_replica_sync_max_backlog_bytes: u64,

    /// Bytes of the write stream a master keeps for replicas that reconnect
    /// (Redis `repl-backlog-size`). A replica that was away for less than
    /// this much writing is brought up to date without a full resync.
    ///
    /// 64 MB, a few seconds of heavy writing; Redis's default is 1 MB, a
    /// fraction of a second at 100,000 writes a second, less than a replica
    /// takes to reconnect after its master restarts. Kept only from a
    /// replica's first sync (or a promotion) until `repl-backlog-ttl` after
    /// the last replica has gone: a server that never had one keeps none.
    #[arg(long, default_value_t = 64 * 1024 * 1024)]
    pub repl_backlog_size: u64,

    /// Seconds a master with no replicas keeps that backlog before releasing
    /// it (Redis `repl-backlog-ttl`). 0 = never release it.
    #[arg(long, default_value_t = 3600)]
    pub repl_backlog_ttl: u64,

    /// How a replica loads a full resync (Redis `repl-diskless-load`):
    ///   disabled | flushdb | on-empty-db — drop the local dataset first, then
    ///            load: memory for one dataset
    ///   swapdb — keep serving the local dataset until the new one is loaded,
    ///            then swap: memory for two
    #[arg(long, default_value = "disabled")]
    pub repl_diskless_load: String,

    /// Password this node presents when connecting to its master as a
    /// replica (Redis `masterauth`). Required when the master has
    /// `requirepass` or ACLs; without it the handshake is refused.
    #[arg(long, default_value = "")]
    pub masterauth: String,

    /// ACL user to authenticate as on the master (Redis `masteruser`).
    /// Empty = the `default` user.
    #[arg(long, default_value = "")]
    pub masteruser: String,

    /// Seconds without a byte from the master before a replica declares the
    /// link dead and reconnects (Redis `repl-timeout`). Also bounds each step
    /// of the handshake. This is what notices a master that was powered off or
    /// partitioned away: such a peer never refuses or resets the connection,
    /// so without a deadline the replica waits on the kernel's own TCP
    /// retransmission limit (~15 minutes) while reporting a healthy link.
    #[arg(long, default_value_t = 60)]
    pub repl_timeout: u64,

    /// Seconds a master that is shutting down waits for its replicas to
    /// acknowledge the end of its write stream before it saves and exits
    /// (Redis `shutdown-timeout`). A replica that has it all is continued
    /// after the restart instead of being sent the whole dataset. 0 does not
    /// wait; nor does `SHUTDOWN NOW` or `NOSAVE`.
    #[arg(long, default_value_t = 10)]
    pub shutdown_timeout: u64,

    /// Refuse writes while fewer than this many replicas are good: online,
    /// and heard from within `min-replicas-max-lag` seconds (Redis
    /// `min-replicas-to-write`). 0 is off. A master cut off from its
    /// replicas then refuses writes with NOREPLICAS instead of accepting
    /// ones that are lost when the partition heals.
    #[arg(long, default_value_t = 0)]
    pub min_replicas_to_write: u32,

    /// How recently, in seconds, a replica must have acknowledged to count
    /// as good for `min-replicas-to-write` (Redis `min-replicas-max-lag`).
    /// 0 turns `min-replicas-to-write` off.
    #[arg(long, default_value_t = 10)]
    pub min_replicas_max_lag: u64,

    /// Seconds between the PINGs a master writes into the replication stream
    /// (Redis `repl-ping-replica-period`). They give an idle link traffic, so
    /// a replica can tell "nothing to replicate" apart from "master is gone".
    #[arg(long, default_value_t = 10)]
    pub repl_ping_replica_period: u64,

    /// What a replica does when a full resync would replace its dataset with a
    /// smaller one:
    ///   off    — always accept (Redis behaviour)
    ///   empty  — refuse a master that has no keys while we hold some
    ///   shrink — additionally refuse a master holding fewer than
    ///            `replica-full-sync-guard-ratio` percent of our key count
    /// A refused sync keeps the local dataset, leaves the link down, and is
    /// retried; the operator overrides with `CONFIG SET replica-full-sync-guard off`.
    #[arg(long, default_value = "empty")]
    pub replica_full_sync_guard: String,

    /// Percentage used by `replica-full-sync-guard shrink`.
    #[arg(long, default_value_t = 50)]
    pub replica_full_sync_guard_ratio: u64,

    /// Address this node tells the rest of the cluster to reach it on (Redis
    /// `cluster-announce-ip`). Empty = let peers use the address they observe.
    #[arg(long, default_value = "")]
    pub cluster_announce_ip: String,

    /// Hostname this node announces to the cluster (Redis
    /// `cluster-announce-hostname`): letters, digits, `-` and `.`. Shown in
    /// CLUSTER NODES, SLOTS and SHARDS, and given to clients in place of the
    /// address when `cluster-preferred-endpoint-type` is `hostname`.
    #[arg(long, default_value = "")]
    pub cluster_announce_hostname: String,

    /// What clients are told to connect to, in MOVED, ASK and the topology
    /// replies: `ip`, `hostname` or `unknown-endpoint` (Redis
    /// `cluster-preferred-endpoint-type`).
    #[arg(long, default_value = "ip")]
    pub cluster_preferred_endpoint_type: String,

    /// Client port announced to the cluster. 0 = `port`.
    #[arg(long, default_value_t = 0)]
    pub cluster_announce_port: u16,

    /// The port clients are told to reach this node on (redirects, `CLUSTER
    /// SLOTS`, `SHARDS`, `NODES`), where it is not the client port nodes use
    /// between themselves: a NodePort, a load balancer that maps ports. 0 =
    /// the client port. Settable at runtime.
    #[arg(long, default_value_t = 0)]
    pub cluster_announce_client_port: u16,

    /// The address clients connected over IPv4 are told to reach this node
    /// at (redirects, `CLUSTER SLOTS`, `SHARDS`, `NODES`), where it is not
    /// the one nodes use between themselves (Valkey 8's
    /// `cluster-announce-client-ipv4`). Empty = the node's address.
    /// Settable at runtime.
    #[arg(long, default_value = "")]
    pub cluster_announce_client_ipv4: String,

    /// The same for clients connected over IPv6 (`cluster-announce-client-ipv6`).
    #[arg(long, default_value = "")]
    pub cluster_announce_client_ipv6: String,

    /// Bus port announced to the cluster. 0 = `port` + 10000.
    #[arg(long, default_value_t = 0)]
    pub cluster_announce_bus_port: u16,

    /// The port the cluster bus listens on (Redis 7's `cluster-port`).
    /// 0 = `port` + 10000. Fixed at startup.
    #[arg(long, default_value_t = 0)]
    pub cluster_port: u16,

    /// A secret every node of the cluster shares. A node connecting to
    /// another's bus port must prove it knows it (a challenge and an
    /// HMAC-SHA256 answer; the secret itself is never sent) before anything
    /// it says is read. Empty: the bus is open to anything that can reach
    /// it. Set it on every node or none.
    #[arg(long, default_value = "")]
    pub cluster_bus_secret: String,

    /// Refuse to run as a cluster node while the bus port is unauthenticated
    /// (Redis `cluster-bus-port-protected-mode`): with this `yes`, a cluster
    /// node needs `cluster-bus-secret`. The default `no` starts without one
    /// and logs a warning.
    #[arg(long, default_value = "no", value_parser = parse_yes_no, num_args = 1)]
    pub cluster_bus_port_protected_mode: bool,

    /// Where cluster topology is persisted (Redis `cluster-config-file`).
    #[arg(long, default_value = "nodes.conf")]
    pub cluster_config_file: String,

    /// Stop serving keyed commands while any hash slot is unassigned or owned
    /// by a failed node (Redis `cluster-require-full-coverage`).
    #[arg(long, default_value = "yes", value_parser = parse_yes_no, num_args = 1)]
    pub cluster_require_full_coverage: bool,

    /// A replica whose link to its master has been down longer than this
    /// many node timeouts (plus `repl-ping-replica-period`) does not stand
    /// for election when the master fails; 0 = always stand (Redis
    /// `cluster-replica-validity-factor`).
    #[arg(long, default_value_t = 10)]
    pub cluster_replica_validity_factor: u64,

    /// Arguments kept per slowlog entry (Redis 8.8 `slowlog-entry-max-argc`).
    #[arg(long, default_value_t = 32)]
    pub slowlog_entry_max_argc: usize,

    /// Bytes kept per argument in a slowlog entry (Redis 8.8
    /// `slowlog-entry-max-string-len`).
    #[arg(long, default_value_t = 128)]
    pub slowlog_entry_max_string_len: usize,

    /// Default seconds an `XADD ... IDMP` producer/id pair is remembered
    /// (Redis 8.6 `stream-idmp-duration`).
    #[arg(long, default_value_t = 100)]
    pub stream_idmp_duration: u64,

    /// Default idempotency ids remembered per producer (Redis 8.6
    /// `stream-idmp-maxsize`).
    #[arg(long, default_value_t = 100)]
    pub stream_idmp_maxsize: u64,

    /// The folder Redis 7 and later (and Valkey) keep the append-only file
    /// in (`appenddirname`). KiviDB writes nothing there: a start with no
    /// `dump.kdb` is refused when it holds data (see
    /// `aof::check_unread_redis_files`).
    #[arg(long, default_value = "appendonlydir")]
    pub appenddirname: String,

    /// Directory `BACKUP START` writes a backup into, under the working
    /// directory (Redis 8.10 `backupdirname`). Startup-only.
    #[arg(long, default_value = "backupdir")]
    pub backupdirname: String,

    /// Seconds a sealed backup is kept before it is cleaned up automatically;
    /// `0` keeps it until `BACKUP CLEANUP` (Redis 8.10 `backup-sealed-ttl`).
    #[arg(long, default_value_t = 0)]
    pub backup_sealed_ttl: u64,

    /// Load this file at startup instead of the usual `dump.kdb` and
    /// `appendonly.aof`: `aof:<manifest>` restores a sealed backup,
    /// `rdb:<file>` a single snapshot (Redis 8.10 `preload-file`).
    /// Startup-only; startup fails if the target cannot be loaded.
    #[arg(long, default_value = "")]
    pub preload_file: String,

    /// Atomic slot migration: once the source has less than this many bytes
    /// of the write stream left to send, it pauses writes and hands the slots
    /// over (Redis 8.4 `cluster-slot-migration-handoff-max-lag-bytes`).
    #[arg(long, default_value_t = 1024 * 1024)]
    pub cluster_slot_migration_handoff_max_lag_bytes: u64,

    /// Atomic slot migration: how long the source waits, writes paused, for
    /// the destination's answer to the takeover, in milliseconds, before it
    /// asks the destination whether it took the slots; writes stay paused
    /// until it knows (Redis 8.4 `cluster-slot-migration-write-pause-timeout`).
    #[arg(long, default_value_t = 10_000)]
    pub cluster_slot_migration_write_pause_timeout: u64,
    /// HLL write format: "legacy", "redis" (dense), or "redis-sparse"
    /// (sparse until hll-sparse-max-bytes, as Redis writes them).
    #[arg(long, default_value = "legacy")]
    pub hll_write_format: String,
    /// The size in bytes, units allowed, past which a sparse HyperLogLog is
    /// written dense, as Redis's hll-sparse-max-bytes.
    #[arg(long, default_value_t = 3000, value_parser = parse_hll_sparse_max_bytes_flag)]
    pub hll_sparse_max_bytes: u64,
    /// The shape of the search commands' RESP3 replies: "auto" (Redis's, but
    /// valkey-search's for a valkey-glide client), "redis" or "valkey".
    #[arg(long, default_value = "auto")]
    pub search_resp3_reply: String,
}

impl Default for Config {
    /// Mirrors `#[arg(default_values)]` — `derive(Default)` would zero numeric fields
    /// (`databases = 0`), breaking integration tests and emptying DB/expiry stores.
    fn default() -> Self {
        Self {
            port: 6380,
            bind: crate::listen::DEFAULT_BIND.into(),
            threads: 0,
            worker_cpu_affinity: crate::cpus::WorkerCpuAffinity::Off,
            search_index_threads: crate::vector::backlog::IndexThreads::Auto,
            aof: false,
            aof_preamble: true,
            lua_parallel_scripts: ParallelScripts::Yes,
            lua_connection_affinity: true,
            search_flat_int8: false,
            aof_rewrite_percentage: 100,
            aof_rewrite_min_size: 64 * 1024 * 1024,
            databases: 16,
            maxmemory: 0,
            query_buffer_idle_resize_after_ms: 2000,
            maxmemory_policy: "noeviction".into(),
            maxmemory_samples: 5,
            lfu_log_factor: 10,
            key_access_tracking: false,
            lfu_decay_time: 1,
            activedefrag: true,
            allocator_give_back: true,
            disable_thp: true,
            active_defrag_ignore_bytes: 64 << 20,
            active_defrag_threshold_lower: 20,
            active_defrag_cycle_max: 10,
            active_defrag_slab_waste_percent: 10,
            active_defrag_slab_waste_bytes: 16 << 20,
            active_defrag_full_slab_free_percent: 12,
            dir: String::new(),
            loglevel: "info".into(),
            logfile: String::new(),
            log_format: "text".into(),
            io_model: IoModel::default(),
            replicaof: None,
            replica_announced_port: 0,
            replica_announce_ip: String::new(),
            replica_priority: 100,
            replica_announced: true,
            requirepass: "".into(),
            aclfile: "".into(),
            slowlog_log_slower_than: u64::MAX,
            slowlog_max_len: 128,
            acllog_max_len: 128,
            cluster_enabled: false,
            cluster_node_timeout: 15000,
            configfile: "/etc/kividb/kividb.conf".into(),
            tls_port: 0,
            tls_cert_file: "".into(),
            tls_key_file: "".into(),
            tls_ca_cert_file: "".into(),
            tls_auth_clients: "yes".into(),
            tls_auth_clients_allowed_names: String::new(),
            tls_cluster: false,
            tls_replication: false,
            tls_client_cert_file: String::new(),
            tls_client_key_file: String::new(),
            update_check: true,
            update_check_url: crate::update_check::DEFAULT_URL.into(),
            ping: false,
            ping_host: "127.0.0.1".into(),
            ping_port: 0,
            notify_keyspace_events: String::new(),
            repl_replica_max_backlog_bytes: 268_435_456,
            repl_replica_sync_max_backlog_bytes: 1_073_741_824,
            client_output_buffer_limit: crate::output_limits::Limits::default(),
            pubsub_backpressure: crate::pubsub::BackpressurePolicy::Disconnect,
            repl_backlog_size: 64 * 1024 * 1024,
            repl_backlog_ttl: 3600,
            repl_diskless_load: "disabled".into(),
            masterauth: String::new(),
            masteruser: String::new(),
            repl_timeout: 60,
            shutdown_timeout: 10,
            min_replicas_to_write: 0,
            min_replicas_max_lag: 10,
            repl_ping_replica_period: 10,
            replica_full_sync_guard: "empty".into(),
            replica_full_sync_guard_ratio: 50,
            cluster_announce_ip: String::new(),
            cluster_announce_hostname: String::new(),
            cluster_preferred_endpoint_type: "ip".into(),
            cluster_announce_port: 0,
            cluster_announce_client_port: 0,
            cluster_announce_client_ipv4: String::new(),
            cluster_announce_client_ipv6: String::new(),
            cluster_announce_bus_port: 0,
            cluster_port: 0,
            cluster_bus_port_protected_mode: false,
            protected_mode: true,
            bind_explicit: false,
            enable_debug_command: DebugCommand::No,
            configfile_loaded: false,
            users: Vec::new(),
            configfile_named: false,
            cluster_bus_secret: String::new(),
            cluster_config_file: "nodes.conf".into(),
            cluster_require_full_coverage: true,
            cluster_replica_validity_factor: 10,
            slowlog_entry_max_argc: 32,
            slowlog_entry_max_string_len: 128,
            stream_idmp_duration: 100,
            stream_idmp_maxsize: 100,
            backupdirname: "backupdir".into(),
            appenddirname: "appendonlydir".into(),
            backup_sealed_ttl: 0,
            preload_file: String::new(),
            cluster_slot_migration_handoff_max_lag_bytes: 1024 * 1024,
            cluster_slot_migration_write_pause_timeout: 10_000,
            hll_write_format: "legacy".into(),
            hll_sparse_max_bytes: 3000,
            search_resp3_reply: "auto".into(),
            appendfsync: "everysec".into(),
        }
    }
}

impl Config {
    /// The worker threads to start: `--threads`, or with `0` (auto) the
    /// CPUs the process may run on minus two (all of them below four), its
    /// affinity mask and cgroup CPU quota counted (src/cpus.rs).
    pub fn resolve_threads(&self) -> usize {
        if self.threads > 0 {
            return self.threads;
        }
        crate::cpus::default_workers(crate::cpus::available(&crate::cpus::detect()).cpus)
    }

    /// How [`Config::resolve_threads`] came to its number, for the banner,
    /// whose CPUs line says what limited the CPUs available.
    pub fn threads_reason(&self) -> &'static str {
        if self.threads > 0 {
            "--threads"
        } else {
            "auto: the available CPUs minus 2, all of them below 4"
        }
    }

    /// The addresses of `bind` ([`crate::listen::parse_bind`]); checked by
    /// [`Config::validate`] at startup.
    pub fn bind_addrs(&self) -> Result<Vec<crate::listen::BindAddr>, String> {
        crate::listen::parse_bind(&self.bind)
    }

    /// The first address of `bind`, as an IP address is written (`0.0.0.0`
    /// for `*`, `::` for `::*`); empty when `bind` is not one.
    pub fn first_bind_ip(&self) -> String {
        self.bind_addrs()
            .ok()
            .and_then(|addrs| addrs.first().map(|a| a.ip.to_string()))
            .unwrap_or_default()
    }

    /// Returns (host, port) if this instance should run as a replica.
    pub fn replicaof_addr(&self) -> Option<(String, u16)> {
        self.replicaof.as_ref().and_then(|parts| {
            if parts.len() == 2 {
                parts[1]
                    .parse::<u16>()
                    .ok()
                    .map(|port| (parts[0].clone(), port))
            } else {
                None
            }
        })
    }

    /// Returns a minimal Config suitable for use inside the replica
    /// command applier — only the fields that execute_command reads.
    pub fn default_replica() -> Self {
        Self {
            port: 0,
            bind: String::new(),
            threads: 1,
            worker_cpu_affinity: crate::cpus::WorkerCpuAffinity::Off,
            search_index_threads: crate::vector::backlog::IndexThreads::Auto,
            aof: false,
            aof_preamble: true,
            lua_parallel_scripts: ParallelScripts::Yes,
            lua_connection_affinity: true,
            search_flat_int8: false,
            aof_rewrite_percentage: 100,
            aof_rewrite_min_size: 64 * 1024 * 1024,
            databases: 16,
            maxmemory: 0,
            query_buffer_idle_resize_after_ms: 2000,
            maxmemory_policy: "noeviction".into(),
            maxmemory_samples: 5,
            lfu_log_factor: 10,
            key_access_tracking: false,
            lfu_decay_time: 1,
            activedefrag: true,
            allocator_give_back: true,
            disable_thp: true,
            active_defrag_ignore_bytes: 64 << 20,
            active_defrag_threshold_lower: 20,
            active_defrag_cycle_max: 10,
            active_defrag_slab_waste_percent: 10,
            active_defrag_slab_waste_bytes: 16 << 20,
            active_defrag_full_slab_free_percent: 12,
            dir: String::new(),
            loglevel: "warn".into(),
            logfile: String::new(),
            log_format: "text".into(),
            io_model: IoModel::Tokio,
            replicaof: None,
            replica_announced_port: 0,
            replica_announce_ip: String::new(),
            replica_priority: 100,
            replica_announced: true,
            requirepass: "".to_string(),
            aclfile: "".to_string(),
            slowlog_log_slower_than: 10_000,
            slowlog_max_len: 128,
            acllog_max_len: 128,
            cluster_enabled: false,
            cluster_node_timeout: 15000,
            configfile: "./kividb.conf".to_string(),
            tls_port: 0,
            tls_cert_file: String::new(),
            tls_key_file: String::new(),
            tls_ca_cert_file: String::new(),
            tls_auth_clients: "yes".into(),
            tls_auth_clients_allowed_names: String::new(),
            tls_cluster: false,
            tls_replication: false,
            tls_client_cert_file: String::new(),
            tls_client_key_file: String::new(),
            update_check: false,
            update_check_url: crate::update_check::DEFAULT_URL.into(),
            ping: false,
            ping_host: "127.0.0.1".into(),
            ping_port: 0,
            notify_keyspace_events: String::new(),
            repl_replica_max_backlog_bytes: 268_435_456,
            repl_replica_sync_max_backlog_bytes: 1_073_741_824,
            client_output_buffer_limit: crate::output_limits::Limits::default(),
            pubsub_backpressure: crate::pubsub::BackpressurePolicy::Disconnect,
            repl_backlog_size: 64 * 1024 * 1024,
            repl_backlog_ttl: 3600,
            repl_diskless_load: "disabled".into(),
            masterauth: String::new(),
            masteruser: String::new(),
            repl_timeout: 60,
            shutdown_timeout: 10,
            min_replicas_to_write: 0,
            min_replicas_max_lag: 10,
            repl_ping_replica_period: 10,
            replica_full_sync_guard: "empty".into(),
            replica_full_sync_guard_ratio: 50,
            cluster_announce_ip: String::new(),
            cluster_announce_hostname: String::new(),
            cluster_preferred_endpoint_type: "ip".into(),
            cluster_announce_port: 0,
            cluster_announce_client_port: 0,
            cluster_announce_client_ipv4: String::new(),
            cluster_announce_client_ipv6: String::new(),
            cluster_announce_bus_port: 0,
            cluster_port: 0,
            cluster_bus_port_protected_mode: false,
            protected_mode: true,
            bind_explicit: false,
            enable_debug_command: DebugCommand::No,
            configfile_loaded: false,
            users: Vec::new(),
            configfile_named: false,
            cluster_bus_secret: String::new(),
            cluster_config_file: "nodes.conf".into(),
            cluster_require_full_coverage: true,
            cluster_replica_validity_factor: 10,
            slowlog_entry_max_argc: 32,
            slowlog_entry_max_string_len: 128,
            stream_idmp_duration: 100,
            stream_idmp_maxsize: 100,
            backupdirname: "backupdir".into(),
            appenddirname: "appendonlydir".into(),
            backup_sealed_ttl: 0,
            preload_file: String::new(),
            cluster_slot_migration_handoff_max_lag_bytes: 1024 * 1024,
            cluster_slot_migration_write_pause_timeout: 10_000,
            hll_write_format: "legacy".into(),
            hll_sparse_max_bytes: 3000,
            search_resp3_reply: "auto".into(),
            appendfsync: "everysec".into(),
        }
    }

    /// Reject configurations that would start a server doing something other
    /// than what was asked for. `Err` is the message to print before exiting;
    /// `Ok` carries warnings to log.
    ///
    /// `tls_compiled` is whether this binary was built with the `tls` feature;
    /// it is a parameter so both outcomes are testable from one build.
    pub fn validate(&self, tls_compiled: bool) -> Result<Vec<String>, String> {
        let mut warnings = Vec::new();

        // `--bind` on the command line is read as the config file's `bind`
        // is, and checked there; this is for a `Config` made in code.
        self.bind_addrs()?;

        // As Redis refuses it: one place for the users, not two.
        if !self.users.is_empty() && !self.aclfile.is_empty() {
            return Err(
                "the config file has 'user' lines and 'aclfile' is set too: define the \
                 users either in the ACL file or with 'user' lines in the config file, \
                 not both"
                    .into(),
            );
        }

        // Checked here too for `--databases 0`: the config file's directive
        // is checked as it is read, the command line's was not.
        if self.databases == 0 {
            return Err("'databases' must be at least 1".into());
        }

        if !self.update_check_url.starts_with("https://") {
            return Err(format!(
                "--update-check-url must be an https:// URL, not '{}'",
                self.update_check_url
            ));
        }

        // A build without the `tls` feature has no TLS listener at all. It used
        // to accept these flags and ignore them, so a node configured for TLS
        // came up serving plaintext with nothing in its log. `--tls-port` is
        // the flag that asks for a listener, so that one is fatal; a cert or
        // key on its own configures nothing and only earns a warning.
        if !tls_compiled {
            if self.tls_port > 0 {
                return Err(format!(
                    "--tls-port {} was given, but this binary was built without TLS support \
                     (the `tls` feature). It would serve plaintext only. Use a `-tls` build, \
                     or remove --tls-port to run without TLS.",
                    self.tls_port
                ));
            }
            if !self.tls_cert_file.is_empty()
                || !self.tls_key_file.is_empty()
                || !self.tls_ca_cert_file.is_empty()
            {
                warnings.push(
                    "TLS certificate/key options were given, but this binary was built \
                     without TLS support (the `tls` feature) — they are ignored"
                        .to_string(),
                );
            }
        } else if self.tls_port > 0 && !self.tls_enabled() {
            return Err(format!(
                "--tls-port {} requires both --tls-cert-file and --tls-key-file",
                self.tls_port
            ));
        }

        if !TLS_AUTH_CLIENTS.contains(&self.tls_auth_clients.as_str()) {
            return Err(format!(
                "invalid tls-auth-clients '{}' (expected yes, no or optional)",
                self.tls_auth_clients
            ));
        }

        if let Err(e) = allowed_names(&self.tls_auth_clients_allowed_names) {
            return Err(format!("invalid tls-auth-clients-allowed-names: {e}"));
        }
        if !self.tls_auth_clients_allowed_names.trim().is_empty()
            && (self.tls_ca_cert_file.is_empty() || self.tls_auth_clients == "no")
        {
            warnings.push(
                "tls-auth-clients-allowed-names has no effect: clients are asked for a \
                 certificate only with tls-ca-cert-file and tls-auth-clients yes or optional"
                    .to_string(),
            );
        }

        if self.tls_cluster || self.tls_replication {
            if !tls_compiled {
                return Err(
                    "tls-cluster and tls-replication need a build with TLS (the \
                            `tls` feature)"
                        .into(),
                );
            }
            if self.tls_cert_file.is_empty()
                || self.tls_key_file.is_empty()
                || self.tls_ca_cert_file.is_empty()
            {
                return Err("tls-cluster and tls-replication need tls-cert-file, \
                            tls-key-file and tls-ca-cert-file: nodes present their \
                            certificates to each other and check them against the CA"
                    .into());
            }
            if self.tls_client_cert_file.is_empty() != self.tls_client_key_file.is_empty() {
                return Err("tls-client-cert-file and tls-client-key-file go together".into());
            }
        }
        if self.tls_cluster && (!self.cluster_enabled || self.tls_port == 0) {
            return Err("tls-cluster needs cluster-enabled yes and a tls-port".into());
        }
        // Port 0 is no plaintext port, as in Redis; with no Unix socket here,
        // the TLS port is then the only one to reach the server on.
        if self.port == 0 {
            if self.tls_port == 0 {
                return Err(
                    "port 0 turns the plaintext port off, which leaves no port to \
                            reach this server on: set tls-port (with tls-cert-file and \
                            tls-key-file) to serve TLS only, or give port a number"
                        .into(),
                );
            }
            if self.cluster_enabled && !self.tls_cluster {
                return Err(
                    "port 0 on a cluster node needs tls-cluster yes: the node is \
                            then known to the cluster and its clients by its TLS port"
                        .into(),
                );
            }
        }

        match self.replica_full_sync_guard.as_str() {
            "off" | "empty" | "shrink" => {}
            other => {
                return Err(format!(
                    "invalid replica-full-sync-guard '{other}' (expected off, empty or shrink)"
                ));
            }
        }
        if self.replica_full_sync_guard_ratio > 100 {
            return Err("replica-full-sync-guard-ratio must be between 0 and 100".into());
        }
        if self.repl_timeout == 0 {
            return Err("repl-timeout must be at least 1 second".into());
        }
        if crate::eviction::Policy::parse(&self.maxmemory_policy).is_none() {
            return Err(format!(
                "invalid maxmemory-policy '{}' (expected one of: {})",
                self.maxmemory_policy,
                crate::eviction::POLICY_NAMES
            ));
        }
        if !(1..=64).contains(&self.maxmemory_samples) {
            return Err("maxmemory-samples must be between 1 and 64".into());
        }
        if crate::replication::flush_before_load(&self.repl_diskless_load).is_none() {
            return Err(format!(
                "invalid repl-diskless-load '{}' (expected disabled, on-empty-db, swapdb or \
                 flushdb)",
                self.repl_diskless_load
            ));
        }
        for (ip, v6) in [
            (&self.cluster_announce_client_ipv4, false),
            (&self.cluster_announce_client_ipv6, true),
        ] {
            if let Some(err) = client_ip_error(ip, v6) {
                return Err(err.into());
            }
        }
        if crate::replication::HllWriteFormat::parse(&self.hll_write_format).is_none() {
            return Err(format!(
                "invalid hll-write-format '{}' (expected legacy, redis or redis-sparse)",
                self.hll_write_format
            ));
        }
        if !matches!(
            self.search_resp3_reply.to_ascii_lowercase().as_str(),
            "auto" | "redis" | "valkey"
        ) {
            return Err(format!(
                "invalid search-resp3-reply '{}' (expected auto, redis or valkey)",
                self.search_resp3_reply
            ));
        }
        if !matches!(
            self.appendfsync.to_ascii_lowercase().as_str(),
            "always" | "everysec" | "no"
        ) {
            return Err(format!(
                "invalid appendfsync '{}' (expected always, everysec or no)",
                self.appendfsync
            ));
        }

        if self.cluster_enabled {
            if self.replicaof.is_some() {
                return Err(
                    "replicaof directive not allowed in cluster mode — use CLUSTER REPLICATE"
                        .into(),
                );
            }
            if self.cluster_port == 0 && self.client_port() > u16::MAX - 10000 {
                return Err(format!(
                    "port {} leaves no room for the cluster bus port (port + 10000)",
                    self.client_port()
                ));
            }
            if self.cluster_bus_secret.is_empty() {
                if self.cluster_bus_port_protected_mode {
                    return Err(
                        "cluster-bus-port-protected-mode is yes, but the cluster bus is not \
                         authenticated: set cluster-bus-secret, the same on every node. \
                         Refusing to start a cluster node with an open bus port."
                            .into(),
                    );
                }
                warnings.push(format!(
                    "cluster bus port {} is not authenticated: any host that can reach it can \
                     join this cluster. Set cluster-bus-secret, or restrict the port to cluster \
                     members at the network layer.",
                    self.cluster_bus_port()
                ));
            }
        }
        Ok(warnings)
    }

    /// The port the cluster bus listens on: `cluster-port`, or 10000 above
    /// the client port (#430).
    pub fn cluster_bus_port(&self) -> u16 {
        if self.cluster_port != 0 {
            return self.cluster_port;
        }
        self.client_port().saturating_add(10000)
    }

    /// The port the server started with for clients: `port`, or with port 0
    /// (no plaintext port) `tls-port`. Redis derives the bus port from the
    /// TLS port the same way when the node is reached over TLS.
    pub fn client_port(&self) -> u16 {
        if self.port == 0 {
            self.tls_port
        } else {
            self.port
        }
    }

    /// `client-output-buffer-limit` as configured, the replica class's hard
    /// limit being `repl-replica-max-backlog-bytes`.
    pub fn output_buffer_limits(&self) -> crate::output_limits::Limits {
        use crate::output_limits::Class;
        let mut limits = self.client_output_buffer_limit;
        let mut replica = limits.get(Class::Replica);
        replica.hard = self.repl_replica_max_backlog_bytes;
        limits.set(Class::Replica, replica);
        limits
    }

    /// Returns true if TLS should be enabled.
    /// Requires tls_port > 0 AND both cert + key files configured.
    pub fn tls_enabled(&self) -> bool {
        self.tls_port > 0 && !self.tls_cert_file.is_empty() && !self.tls_key_file.is_empty()
    }

    /// This configuration with `values` applied over it: CONFIG GET's names
    /// and values, which are what is in effect now. CONFIG REWRITE writes
    /// that. A value that does not read back as a directive leaves its
    /// setting as it was. A secret is taken as given: the caller passes the
    /// values in effect, not `CONFIG GET`'s `**redacted**`.
    pub fn with_values(&self, values: &[(String, String)]) -> Config {
        let mut config = self.clone();
        for (name, value) in values {
            // A password, a user name or an announced replica address is
            // taken whole, spaces, quotes and all; empty unsets it.
            let secret = match name.to_ascii_lowercase().as_str() {
                "requirepass" => Some(&mut config.requirepass),
                "masterauth" | "primaryauth" => Some(&mut config.masterauth),
                "masteruser" | "primaryuser" => Some(&mut config.masteruser),
                "cluster-bus-secret" => Some(&mut config.cluster_bus_secret),
                "replica-announce-ip" | "slave-announce-ip" => {
                    Some(&mut config.replica_announce_ip)
                }
                _ => None,
            };
            if let Some(field) = secret {
                field.clone_from(value);
                continue;
            }
            if value == "**redacted**" {
                continue;
            }
            let args: Vec<String> = value.split_whitespace().map(String::from).collect();
            if args.is_empty() {
                // Set to empty at runtime: unset, not left at what the
                // server started with.
                match name.to_ascii_lowercase().as_str() {
                    // `REPLICAOF NO ONE`: a master now, and the file says so,
                    // so that a promoted replica restarted from it is a
                    // master.
                    "replicaof" | "slaveof" => config.replicaof = None,
                    "cluster-announce-ip" => config.cluster_announce_ip.clear(),
                    "cluster-announce-hostname" => config.cluster_announce_hostname.clear(),
                    "cluster-announce-client-ipv4" => config.cluster_announce_client_ipv4.clear(),
                    "cluster-announce-client-ipv6" => config.cluster_announce_client_ipv6.clear(),
                    _ => {}
                }
                continue;
            }
            let _ = config.apply_directive(&name.to_ascii_lowercase(), &args, &|_| false);
        }
        // The values in effect include `bind` whether or not one was set:
        // whether one was set stays as it was.
        config.bind_explicit = self.bind_explicit;
        config
    }

    /// Write the current runtime config to `config_path`.
    ///
    /// Emits one `key value` pair per line in a format KiviDB can parse
    /// with `--key value` on restart. Comments are not preserved (that
    /// is a known limitation documented in COMMANDS.md).
    ///
    /// Refused, with nothing written, when the server was not started from
    /// a config file (see [`Config::configfile_loaded`]); an io::Error if
    /// the write fails.
    pub fn rewrite_to_disk(&self) -> Result<(), RewriteError> {
        self.rewrite_with(&[])
    }

    /// [`Config::rewrite_to_disk`], with `values` (`CONFIG GET *`'s rows)
    /// written after this configuration's own lines: each setting not
    /// written already, under its own name ([`setting_name`]), unless
    /// [`NOT_REWRITTEN`] says why not. A
    /// setting KiviDB keeps without acting on it
    /// ([`crate::redis_settings::remembered_defaults`]) is written only when
    /// it is not at its default, since the file then warns of it at every
    /// start. Empty values are left out, since one reads back as a missing
    /// argument. Secrets (`requirepass`, `masterauth`, `cluster-bus-secret`)
    /// are written as `values` gives them, so the caller passes them as they
    /// are set, not as `CONFIG GET` shows them.
    ///
    /// The file is written beside the old one, synced, renamed over it, and
    /// the directory synced: a crash leaves the old file or the new one.
    pub fn rewrite_with(&self, values: &[(String, String)]) -> Result<(), RewriteError> {
        if !self.configfile_loaded {
            return Err(RewriteError::NoConfigFile);
        }
        if !self.configfile_named {
            return Err(RewriteError::DefaultConfigFile(self.configfile.clone()));
        }
        let path = std::path::Path::new(&self.configfile);

        let mut out = String::new();
        out.push_str(&format!("port {}\n", self.port));
        // `bind` when one was set (the config file, the command line), as
        // Redis leaves the default out.
        if self.bind_explicit {
            out.push_str("bind");
            for word in self.bind.split_whitespace() {
                out.push(' ');
                out.push_str(&quote(word));
            }
            out.push('\n');
        }
        // Where the data is, so that a restart from this file opens the
        // directory in use now: Sentinel's REPLICAOF is followed by
        // CONFIG REWRITE.
        if !self.dir.is_empty() {
            out.push_str(&format!("dir {}\n", quote(&self.dir)));
        }
        out.push_str(&format!(
            "io-model {}\n",
            match self.io_model {
                IoModel::Auto => "auto",
                IoModel::Uring => "uring",
                IoModel::Tokio => "tokio",
            }
        ));
        out.push_str(&format!(
            "protected-mode {}\n",
            if self.protected_mode { "yes" } else { "no" }
        ));
        out.push_str(&format!(
            "enable-debug-command {}\n",
            self.enable_debug_command.name()
        ));
        out.push_str(&format!(
            "pubsub-backpressure {}\n",
            self.pubsub_backpressure.as_str()
        ));
        out.push_str(&format!("threads {}\n", self.threads));
        out.push_str(&format!(
            "worker-cpu-affinity {}\n",
            self.worker_cpu_affinity.name()
        ));
        out.push_str(&format!(
            "search-index-threads {}
",
            self.search_index_threads.name()
        ));
        out.push_str(&format!("aof {}\n", if self.aof { "yes" } else { "no" }));
        out.push_str(&format!(
            "aof-preamble {}\n",
            if self.aof_preamble { "yes" } else { "no" }
        ));
        out.push_str(&format!(
            "aof-rewrite-percentage {}\n",
            self.aof_rewrite_percentage
        ));
        out.push_str(&format!(
            "search-flat-int8 {}\n",
            if self.search_flat_int8 { "yes" } else { "no" }
        ));
        // `lua-parallel-scripts` as it is now, which `CONFIG SET` may have
        // changed: from `values`, `CONFIG GET`'s rows.
        out.push_str(&format!(
            "aof-rewrite-min-size {}\n",
            self.aof_rewrite_min_size
        ));
        out.push_str(&format!("databases {}\n", self.databases));
        out.push_str(&format!("maxmemory {}\n", self.maxmemory));
        out.push_str(&format!(
            "maxmemory-policy {}\n",
            quote(&self.maxmemory_policy)
        ));
        out.push_str(&format!("maxmemory-samples {}\n", self.maxmemory_samples));
        out.push_str(&format!("lfu-log-factor {}\n", self.lfu_log_factor));
        out.push_str(&format!("lfu-decay-time {}\n", self.lfu_decay_time));
        out.push_str(&format!(
            "activedefrag {}\n",
            if self.activedefrag { "yes" } else { "no" }
        ));
        out.push_str(&format!(
            "allocator-give-back {}\n",
            if self.allocator_give_back {
                "yes"
            } else {
                "no"
            }
        ));
        out.push_str(&format!(
            "disable-thp {}\n",
            if self.disable_thp { "yes" } else { "no" }
        ));
        out.push_str(&format!(
            "active-defrag-ignore-bytes {}\n",
            self.active_defrag_ignore_bytes
        ));
        out.push_str(&format!(
            "active-defrag-threshold-lower {}\n",
            self.active_defrag_threshold_lower
        ));
        out.push_str(&format!(
            "active-defrag-cycle-max {}\n",
            self.active_defrag_cycle_max
        ));
        out.push_str(&format!(
            "active-defrag-slab-waste-percent {}\n",
            self.active_defrag_slab_waste_percent
        ));
        out.push_str(&format!(
            "active-defrag-slab-waste-bytes {}\n",
            self.active_defrag_slab_waste_bytes
        ));
        out.push_str(&format!(
            "active-defrag-full-slab-free-percent {}\n",
            self.active_defrag_full_slab_free_percent
        ));
        out.push_str(&format!(
            "key-access-tracking {}\n",
            if self.key_access_tracking {
                "yes"
            } else {
                "no"
            }
        ));
        out.push_str(&format!("loglevel {}\n", quote(&self.loglevel)));
        if !self.logfile.is_empty() {
            out.push_str(&format!("logfile {}\n", quote(&self.logfile)));
        }
        if self.log_format != "text" {
            out.push_str(&format!("log-format {}\n", quote(&self.log_format)));
        }
        // A directive with nothing after it is an error when the file is
        // read back, so an unset option is left out.
        if !self.requirepass.is_empty() {
            out.push_str(&format!("requirepass {}\n", quote(&self.requirepass)));
        }
        if !self.aclfile.is_empty() {
            out.push_str(&format!("aclfile {}\n", quote(&self.aclfile)));
        }
        // The ACL users, when no ACL file holds them (`ACL SAVE` writes
        // that one), as Redis writes them: a `user` line each, which a
        // start reads after `requirepass`, so `user default` wins.
        if self.aclfile.is_empty() {
            for line in &self.users {
                out.push_str(line);
                out.push('\n');
            }
        }
        // Off is written -1, as it is set.
        match self.slowlog_log_slower_than {
            u64::MAX => out.push_str("slowlog-log-slower-than -1\n"),
            us => out.push_str(&format!("slowlog-log-slower-than {us}\n")),
        }
        out.push_str(&format!("slowlog-max-len {}\n", self.slowlog_max_len));
        out.push_str(&format!("acllog-max-len {}\n", self.acllog_max_len));
        out.push_str(&format!(
            "cluster-enabled {}\n",
            if self.cluster_enabled { "yes" } else { "no" }
        ));
        out.push_str(&format!(
            "cluster-node-timeout {}\n",
            self.cluster_node_timeout
        ));
        out.push_str(&format!(
            "repl-replica-max-backlog-bytes {}\n",
            self.repl_replica_max_backlog_bytes
        ));
        out.push_str(&format!(
            "repl-replica-sync-max-backlog-bytes {}\n",
            self.repl_replica_sync_max_backlog_bytes
        ));
        // A line for each class not at Redis's default, as Redis writes them.
        out.push_str(&self.output_buffer_limits().rewrite_lines());
        if !self.masterauth.is_empty() {
            out.push_str(&format!("masterauth {}\n", quote(&self.masterauth)));
        }
        if !self.masteruser.is_empty() {
            out.push_str(&format!("masteruser {}\n", quote(&self.masteruser)));
        }
        if !self.update_check {
            out.push_str("update-check no\n");
        }
        if self.update_check_url != crate::update_check::DEFAULT_URL {
            out.push_str(&format!(
                "update-check-url {}\n",
                quote(&self.update_check_url)
            ));
        }
        out.push_str(&format!("repl-backlog-size {}\n", self.repl_backlog_size));
        out.push_str(&format!("repl-backlog-ttl {}\n", self.repl_backlog_ttl));
        out.push_str(&format!(
            "repl-diskless-load {}\n",
            quote(&self.repl_diskless_load)
        ));
        out.push_str(&format!(
            "hll-write-format {}\n",
            quote(&self.hll_write_format)
        ));
        out.push_str(&format!(
            "hll-sparse-max-bytes {}\n",
            self.hll_sparse_max_bytes
        ));
        out.push_str(&format!(
            "search-resp3-reply {}\n",
            quote(&self.search_resp3_reply.to_ascii_lowercase())
        ));
        out.push_str(&format!("appendfsync {}\n", quote(&self.appendfsync)));
        out.push_str(&format!("repl-timeout {}\n", self.repl_timeout));
        out.push_str(&format!("shutdown-timeout {}\n", self.shutdown_timeout));
        out.push_str(&format!("replica-priority {}\n", self.replica_priority));
        out.push_str(&format!(
            "replica-announced {}\n",
            if self.replica_announced { "yes" } else { "no" }
        ));
        out.push_str(&format!(
            "min-replicas-to-write {}\n",
            self.min_replicas_to_write
        ));
        out.push_str(&format!(
            "min-replicas-max-lag {}\n",
            self.min_replicas_max_lag
        ));
        out.push_str(&format!(
            "repl-ping-replica-period {}\n",
            self.repl_ping_replica_period
        ));
        out.push_str(&format!(
            "replica-full-sync-guard {}\n",
            self.replica_full_sync_guard
        ));
        out.push_str(&format!(
            "replica-full-sync-guard-ratio {}\n",
            self.replica_full_sync_guard_ratio
        ));
        if !self.cluster_announce_ip.is_empty() {
            out.push_str(&format!(
                "cluster-announce-ip {}\n",
                quote(&self.cluster_announce_ip)
            ));
        }
        if !self.cluster_announce_hostname.is_empty() {
            out.push_str(&format!(
                "cluster-announce-hostname {}\n",
                quote(&self.cluster_announce_hostname)
            ));
        }
        out.push_str(&format!(
            "cluster-preferred-endpoint-type {}\n",
            quote(&self.cluster_preferred_endpoint_type)
        ));
        if self.cluster_announce_port != 0 {
            out.push_str(&format!(
                "cluster-announce-port {}\n",
                self.cluster_announce_port
            ));
        }
        if self.cluster_announce_client_port != 0 {
            out.push_str(&format!(
                "cluster-announce-client-port {}\n",
                self.cluster_announce_client_port
            ));
        }
        if !self.cluster_announce_client_ipv4.is_empty() {
            out.push_str(&format!(
                "cluster-announce-client-ipv4 {}\n",
                quote(&self.cluster_announce_client_ipv4)
            ));
        }
        if !self.cluster_announce_client_ipv6.is_empty() {
            out.push_str(&format!(
                "cluster-announce-client-ipv6 {}\n",
                quote(&self.cluster_announce_client_ipv6)
            ));
        }
        if self.cluster_announce_bus_port != 0 {
            out.push_str(&format!(
                "cluster-announce-bus-port {}\n",
                self.cluster_announce_bus_port
            ));
        }
        if self.cluster_port != 0 {
            out.push_str(&format!("cluster-port {}\n", self.cluster_port));
        }
        if !self.cluster_bus_secret.is_empty() {
            out.push_str(&format!(
                "cluster-bus-secret {}\n",
                quote(&self.cluster_bus_secret)
            ));
        }
        out.push_str(&format!(
            "cluster-bus-port-protected-mode {}\n",
            if self.cluster_bus_port_protected_mode {
                "yes"
            } else {
                "no"
            }
        ));
        out.push_str(&format!(
            "cluster-config-file {}\n",
            quote(&self.cluster_config_file)
        ));
        out.push_str(&format!(
            "cluster-replica-validity-factor {}\n",
            self.cluster_replica_validity_factor
        ));
        out.push_str(&format!(
            "cluster-require-full-coverage {}\n",
            if self.cluster_require_full_coverage {
                "yes"
            } else {
                "no"
            }
        ));
        out.push_str(&format!(
            "slowlog-entry-max-argc {}\n",
            self.slowlog_entry_max_argc
        ));
        out.push_str(&format!(
            "slowlog-entry-max-string-len {}\n",
            self.slowlog_entry_max_string_len
        ));
        out.push_str(&format!(
            "stream-idmp-duration {}\n",
            self.stream_idmp_duration
        ));
        out.push_str(&format!(
            "stream-idmp-maxsize {}\n",
            self.stream_idmp_maxsize
        ));
        out.push_str(&format!("backupdirname {}\n", quote(&self.backupdirname)));
        out.push_str(&format!("backup-sealed-ttl {}\n", self.backup_sealed_ttl));
        out.push_str(&format!(
            "cluster-slot-migration-handoff-max-lag-bytes {}\n",
            self.cluster_slot_migration_handoff_max_lag_bytes
        ));
        out.push_str(&format!(
            "cluster-slot-migration-write-pause-timeout {}\n",
            self.cluster_slot_migration_write_pause_timeout
        ));
        out.push_str(&format!(
            "notify-keyspace-events {}\n",
            quote(&crate::keyspace_events::flags_to_string(
                crate::keyspace_events::KS_FLAGS.load(std::sync::atomic::Ordering::Relaxed)
            ))
        ));
        if let Some(parts) = &self.replicaof
            && parts.len() == 2
        {
            out.push_str(&format!(
                "replicaof {} {}\n",
                quote(&parts[0]),
                quote(&parts[1])
            ));
        }
        if self.replica_announced_port != 0 {
            out.push_str(&format!(
                "replica-announced-port {}\n",
                self.replica_announced_port
            ));
        }
        if !self.replica_announce_ip.is_empty() {
            out.push_str(&format!(
                "replica-announce-ip {}\n",
                quote(&self.replica_announce_ip)
            ));
        }
        if self.appenddirname != "appendonlydir" {
            out.push_str(&format!("appenddirname {}\n", quote(&self.appenddirname)));
        }
        // Read on every start, so kept as the file had it.
        if !self.preload_file.is_empty() {
            out.push_str(&format!("preload-file {}\n", quote(&self.preload_file)));
        }
        // TLS, where it is set. Each line is written only when it is not
        // the default, so a build without TLS reads back a file it wrote.
        if self.tls_port != 0 {
            out.push_str(&format!("tls-port {}\n", self.tls_port));
        }
        for (name, value) in [
            ("tls-cert-file", &self.tls_cert_file),
            ("tls-key-file", &self.tls_key_file),
            ("tls-ca-cert-file", &self.tls_ca_cert_file),
            ("tls-client-cert-file", &self.tls_client_cert_file),
            ("tls-client-key-file", &self.tls_client_key_file),
        ] {
            if !value.is_empty() {
                out.push_str(&format!("{name} {}\n", quote(value)));
            }
        }
        // Names checked when set, each a word of its own.
        if !self.tls_auth_clients_allowed_names.is_empty() {
            let names: Vec<String> = self
                .tls_auth_clients_allowed_names
                .split_whitespace()
                .map(quote)
                .collect();
            out.push_str(&format!(
                "tls-auth-clients-allowed-names {}\n",
                names.join(" ")
            ));
        }
        if self.tls_auth_clients != "yes" {
            out.push_str(&format!(
                "tls-auth-clients {}\n",
                quote(&self.tls_auth_clients)
            ));
        }
        if self.tls_cluster {
            out.push_str("tls-cluster yes\n");
        }
        if self.tls_replication {
            out.push_str("tls-replication yes\n");
        }

        let written: std::collections::HashSet<String> = out
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .map(str::to_string)
            .collect();
        for (name, value) in values {
            let name = name.to_ascii_lowercase();
            // `bind` is written above, when one was set.
            if written.contains(&name)
                || name == "bind"
                || setting_name(&name) != name
                || NOT_REWRITTEN.iter().any(|(n, _)| *n == name)
                || value.is_empty()
                || value == "**redacted**"
                || crate::redis_settings::remembered_default(&name).as_deref() == Some(value)
            {
                continue;
            }
            // A list (`latency-tracking-info-percentiles 50 99 99.9`) is
            // written as its words, as Redis writes it, each quoted where it
            // needs it; a secret (`tls-key-file-pass`) as one quoted value.
            if value.contains(char::is_whitespace) && !is_secret(&name) {
                let words: Vec<String> = value.split_whitespace().map(quote).collect();
                out.push_str(&format!("{name} {}\n", words.join(" ")));
            } else {
                out.push_str(&format!("{name} {}\n", quote(value)));
            }
        }

        // The new file keeps the old one's mode, and its owner where the
        // process may set it: a config kept private because it holds
        // `requirepass` must not become readable by every user (#51). With
        // no old file it is 0600. KiviDB differs from Redis on purpose here:
        // Redis 7.4 to 8.10 set every rewritten file to 0644 less the umask.
        let tmp = path.with_extension("tmp");
        // Whatever is at the temporary path already, a file left by a
        // rewrite that failed or a symlink another user put there, is
        // removed, not written through. Created anew (O_EXCL), the file
        // cannot be one that is already there: if another appears in
        // between, the rewrite fails rather than write into it.
        match std::fs::remove_file(&tmp) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(RewriteError::Io(e));
            }
            _ => {}
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        // Private from the start, so the contents are never readable by
        // others while they are written.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&tmp).map_err(RewriteError::Io)?;
        // From here on, a failure leaves the old file as it is, and the
        // temporary one is removed.
        match Self::fill_and_replace(file, &tmp, path, out.as_bytes()) {
            Ok(()) => Ok(()),
            Err((true, e)) => Err(RewriteError::DirectorySync(e)),
            Err((false, e)) => {
                let _ = std::fs::remove_file(&tmp);
                Err(RewriteError::Io(e))
            }
        }
    }

    /// The rest of [`Config::rewrite_with`]: `out` written to `file`, which
    /// was just created at `tmp`, in the old file's mode and owner; synced;
    /// renamed to `path`; and `path`'s directory synced, so that the rename
    /// is kept too. The error says whether the file was replaced by then.
    fn fill_and_replace(
        file: std::fs::File,
        tmp: &std::path::Path,
        path: &std::path::Path,
        out: &[u8],
    ) -> Result<(), (bool, std::io::Error)> {
        Self::fill_and_rename(file, tmp, path, out).map_err(|e| (false, e))?;
        // The rename is an entry in the directory: synced, so that after a
        // crash the directory names the new file.
        #[cfg(unix)]
        {
            let dir = match path.parent() {
                Some(dir) if !dir.as_os_str().is_empty() => dir,
                _ => std::path::Path::new("."),
            };
            std::fs::File::open(dir)
                .and_then(|d| d.sync_all())
                .map_err(|e| (true, e))?;
        }
        Ok(())
    }

    /// `out` written to `file` at `tmp`, synced, and renamed to `path`.
    fn fill_and_rename(
        mut file: std::fs::File,
        tmp: &std::path::Path,
        path: &std::path::Path,
        out: &[u8],
    ) -> std::io::Result<()> {
        // Set, not just created with: the umask narrows the mode a file is
        // created with.
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            match std::fs::metadata(path) {
                Ok(old) => {
                    file.set_permissions(old.permissions())?;
                    // Only root may give a file away; for anyone else this
                    // fails, and the file stays the process's.
                    let _ = std::os::unix::fs::fchown(&file, Some(old.uid()), Some(old.gid()));
                }
                Err(_) => file.set_permissions(std::fs::Permissions::from_mode(0o600))?,
            }
        }
        std::io::Write::write_all(&mut file, out)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(tmp, path)
    }

    /// Load the config file and apply its directives.
    ///
    /// The precedence chain is: defaults < config file < CLI args.
    /// `from_cli` says whether an option (named as its field is) was given on
    /// the command line; a directive for such an option is still checked, and
    /// then left alone.
    ///
    /// `Ok` carries warnings to log. `Err` is the message to print before
    /// exiting: the file is read strictly. A directive that is not known, or a
    /// value that cannot be understood, used to be dropped without a word —
    /// `appendonly yes` did nothing, and the server ran without the
    /// durability its config file asked for.
    pub fn apply_config_file(
        &mut self,
        from_cli: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, String> {
        if self.configfile.is_empty() {
            return Ok(Vec::new());
        }
        let contents = match std::fs::read_to_string(&self.configfile) {
            Ok(s) => s,
            // No file: the server runs on its defaults and the command line,
            // and `CONFIG REWRITE` is refused.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                return Err(format!("can't open config file '{}': {e}", self.configfile));
            }
        };
        self.configfile_loaded = true;
        self.configfile_named = from_cli("configfile");
        let file = self.configfile.clone();
        let mut warnings: Vec<String> = self
            .apply_config_text(&contents, from_cli)
            .map_err(|e| format!("{file}: {e}"))?
            .into_iter()
            .map(|w| format!("{file}: {w}"))
            .collect();
        if !self.configfile_named {
            warnings.push(format!(
                "Read the config file '{file}' only because it is the default path. \
                 A future release will read a config file only when one is named: \
                 start the server with '--configfile {file}' to keep using it. \
                 Until then CONFIG REWRITE is refused"
            ));
        }
        Ok(warnings)
    }

    /// [`Config::apply_config_file`], given the text of the file.
    pub fn apply_config_text(
        &mut self,
        contents: &str,
        from_cli: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, String> {
        let mut warnings = Vec::new();
        for (index, line) in contents.lines().enumerate() {
            let number = index + 1;
            // `user <name> <rule>...`: read as a line of an ACL file is, and
            // checked now; the users are made at startup.
            let trimmed = line.trim();
            let first = trimmed.split_whitespace().next().unwrap_or_default();
            if first.eq_ignore_ascii_case("user") {
                let user_line = format!("user{}", &trimmed[first.len()..]);
                crate::acl::parse_acl_file(&user_line, "")
                    .map_err(|e| format!("line {number}: {}", e.trim_start_matches("line 1: ")))?;
                self.users.push(user_line);
                continue;
            }
            let words = split_config_line(line).map_err(|e| format!("line {number}: {e}"))?;
            let Some((key, args)) = words.split_first() else {
                continue;
            };
            let key = key.to_ascii_lowercase();
            match self.apply_directive(&key, args, from_cli) {
                Ok(Some(warning)) => warnings.push(format!("line {number}: {warning}")),
                Ok(None) => {}
                Err(e) => {
                    let e = redact(&key, args, e);
                    // The line is echoed unless it may hold a secret.
                    return Err(if is_secret(&key) {
                        format!("line {number}: {e}")
                    } else {
                        format!("line {number}: {e} (in: {})", line.trim())
                    });
                }
            }
        }
        Ok(warnings)
    }

    /// Apply one directive. `Ok(Some(_))` is a warning about it.
    pub(crate) fn apply_directive(
        &mut self,
        key: &str,
        args: &[String],
        from_cli: &dyn Fn(&str) -> bool,
    ) -> Result<Option<String>, String> {
        // The single value of a directive that takes one.
        let one = || -> Result<&str, String> {
            match args {
                [value] => Ok(value.as_str()),
                [] => Err(format!("'{key}' needs a value")),
                _ => Err(format!(
                    "'{key}' takes one value, {} were given",
                    args.len()
                )),
            }
        };
        fn number<T: std::str::FromStr>(key: &str, value: &str) -> Result<T, String> {
            value
                .parse()
                .map_err(|_| format!("invalid value '{value}' for '{key}': not a number in range"))
        }
        fn yes_no(key: &str, value: &str) -> Result<bool, String> {
            parse_yes_no(value).map_err(|_| {
                format!("invalid value '{value}' for '{key}': argument must be 'yes' or 'no'")
            })
        }
        // Checked and, unless the command line already said otherwise, stored.
        macro_rules! set {
            ($field:ident, $value:expr) => {{
                let value = $value;
                if !from_cli(stringify!($field)) {
                    self.$field = value;
                }
            }};
        }
        let no_effect = |why: &str| {
            Ok(Some(format!(
                "'{key}' is accepted but has no effect: {why}"
            )))
        };

        match key {
            "port" => set!(port, number(key, one()?)?),
            "bind" => {
                // `bind 127.0.0.1 -::1`, or the list in one quoted word.
                let words: Vec<&str> = args.iter().flat_map(|arg| arg.split_whitespace()).collect();
                let list = words.join(" ");
                crate::listen::parse_bind(&list)?;
                self.bind_explicit = true;
                set!(bind, list);
            }
            "threads" => set!(threads, number(key, one()?)?),
            "worker-cpu-affinity" => {
                let value = one()?;
                let Some(mode) = crate::cpus::WorkerCpuAffinity::parse(value) else {
                    return Err(format!(
                        "invalid value '{value}' for 'worker-cpu-affinity': expected off or auto"
                    ));
                };
                set!(worker_cpu_affinity, mode)
            }
            "search-index-threads" => {
                let value = one()?;
                set!(search_index_threads, parse_index_threads(value)?)
            }
            "dir" => set!(dir, one()?.to_string()),
            "aof" | "appendonly" => set!(aof, yes_no(key, one()?)?),
            "aof-preamble" | "aof-use-rdb-preamble" => set!(aof_preamble, yes_no(key, one()?)?),
            "hll-write-format" => {
                let value = one()?;
                let Some(format) = crate::replication::HllWriteFormat::parse(value) else {
                    return Err(format!(
                        "invalid value '{value}' for 'hll-write-format': expected legacy, redis or redis-sparse"
                    ));
                };
                set!(hll_write_format, format.as_str().to_string())
            }
            "hll-sparse-max-bytes" => {
                set!(
                    hll_sparse_max_bytes,
                    parse_hll_sparse_max_bytes(key, one()?)?
                )
            }
            "search-resp3-reply" => {
                let value = match one()?.to_ascii_lowercase().as_str() {
                    value @ ("auto" | "redis" | "valkey") => value.to_string(),
                    other => {
                        return Err(format!(
                            "invalid value '{other}' for 'search-resp3-reply': expected auto, redis or valkey"
                        ));
                    }
                };
                set!(search_resp3_reply, value)
            }
            "lua-parallel-scripts" => {
                let value = one()?;
                let Some(mode) = ParallelScripts::parse(value) else {
                    return Err(format!(
                        "invalid value '{value}' for 'lua-parallel-scripts': expected yes, tags \
                         or no"
                    ));
                };
                set!(lua_parallel_scripts, mode)
            }
            "lua-connection-affinity" => set!(lua_connection_affinity, yes_no(key, one()?)?),
            "search-flat-int8" => set!(search_flat_int8, yes_no(key, one()?)?),
            "aof-rewrite-percentage" | "auto-aof-rewrite-percentage" => {
                set!(aof_rewrite_percentage, number(key, one()?)?)
            }
            "aof-rewrite-min-size" | "auto-aof-rewrite-min-size" => {
                set!(aof_rewrite_min_size, parse_memory(key, one()?)?)
            }
            "databases" => {
                let n: usize = number(key, one()?)?;
                if n == 0 {
                    return Err("'databases' must be at least 1".into());
                }
                set!(databases, n)
            }
            "maxmemory" => set!(maxmemory, parse_memory(key, one()?)? as usize),
            "loglevel" => {
                let level = match one()?.to_ascii_lowercase().as_str() {
                    level @ ("debug" | "verbose" | "notice" | "info" | "warn" | "warning"
                    | "nothing" | "error") => level.to_string(),
                    other => {
                        return Err(format!(
                            "invalid value '{other}' for 'loglevel': expected debug, verbose, \
                             notice, warning or nothing"
                        ));
                    }
                };
                set!(loglevel, level)
            }
            "io-model" => {
                let model = match one()?.to_ascii_lowercase().as_str() {
                    "auto" => IoModel::Auto,
                    "uring" => IoModel::Uring,
                    "tokio" => IoModel::Tokio,
                    other => {
                        return Err(format!(
                            "invalid value '{other}' for 'io-model': expected auto, uring or tokio"
                        ));
                    }
                };
                set!(io_model, model)
            }
            "requirepass" => set!(requirepass, one()?.to_string()),
            "aclfile" => set!(aclfile, one()?.to_string()),
            "slowlog-log-slower-than" => {
                // A negative value turns the slow log off.
                let us: i64 = number(key, one()?)?;
                set!(
                    slowlog_log_slower_than,
                    u64::try_from(us).unwrap_or(u64::MAX)
                )
            }
            "slowlog-max-len" => set!(slowlog_max_len, number(key, one()?)?),
            "acllog-max-len" => set!(acllog_max_len, number(key, one()?)?),
            "slowlog-entry-max-argc" => set!(slowlog_entry_max_argc, number(key, one()?)?),
            "slowlog-entry-max-string-len" => {
                set!(slowlog_entry_max_string_len, number(key, one()?)?)
            }
            "cluster-enabled" => set!(cluster_enabled, yes_no(key, one()?)?),
            "update-check" => set!(update_check, yes_no(key, one()?)?),
            "update-check-url" => {
                let url = one()?;
                if !url.starts_with("https://") {
                    return Err(format!(
                        "'update-check-url' must be an https:// URL, not '{url}'"
                    ));
                }
                set!(update_check_url, url.to_string())
            }
            "cluster-node-timeout" => set!(cluster_node_timeout, number(key, one()?)?),
            "cluster-announce-ip" => set!(cluster_announce_ip, one()?.to_string()),
            "cluster-announce-hostname" => {
                let name = one()?;
                if !crate::cluster::valid_hostname(name) {
                    return Err(format!(
                        "'cluster-announce-hostname' may only have letters, digits, '-' and \
                         '.', not '{name}'"
                    ));
                }
                set!(cluster_announce_hostname, name.to_string())
            }
            "cluster-preferred-endpoint-type" => {
                let kind = one()?;
                if crate::cluster::Endpoint::parse(kind).is_none() {
                    return Err(format!(
                        "'cluster-preferred-endpoint-type' must be ip, hostname or \
                         unknown-endpoint, not '{kind}'"
                    ));
                }
                set!(cluster_preferred_endpoint_type, kind.to_ascii_lowercase())
            }
            "cluster-announce-port" => set!(cluster_announce_port, number(key, one()?)?),
            "cluster-announce-client-port" => {
                set!(cluster_announce_client_port, number(key, one()?)?)
            }
            "cluster-announce-client-ipv4" => {
                let ip = one()?;
                if let Some(err) = client_ip_error(ip, false) {
                    return Err(err.into());
                }
                set!(cluster_announce_client_ipv4, ip.to_string())
            }
            "cluster-announce-client-ipv6" => {
                let ip = one()?;
                if let Some(err) = client_ip_error(ip, true) {
                    return Err(err.into());
                }
                set!(cluster_announce_client_ipv6, ip.to_string())
            }
            "cluster-announce-bus-port" => set!(cluster_announce_bus_port, number(key, one()?)?),
            "cluster-port" => set!(cluster_port, number(key, one()?)?),
            "cluster-bus-secret" => set!(cluster_bus_secret, one()?.to_string()),
            "cluster-bus-port-protected-mode" => {
                set!(cluster_bus_port_protected_mode, yes_no(key, one()?)?)
            }
            "cluster-config-file" => set!(cluster_config_file, one()?.to_string()),
            "cluster-require-full-coverage" => {
                set!(cluster_require_full_coverage, yes_no(key, one()?)?)
            }
            "cluster-replica-validity-factor" => {
                set!(cluster_replica_validity_factor, number(key, one()?)?)
            }
            "cluster-slot-migration-handoff-max-lag-bytes" => set!(
                cluster_slot_migration_handoff_max_lag_bytes,
                parse_memory(key, one()?)?
            ),
            "cluster-slot-migration-write-pause-timeout" => set!(
                cluster_slot_migration_write_pause_timeout,
                number(key, one()?)?
            ),
            "repl-replica-max-backlog-bytes" => {
                set!(repl_replica_max_backlog_bytes, parse_memory(key, one()?)?)
            }
            // `<class> <hard> <soft> <seconds>`, for one class or more; a
            // line for each class, as Redis writes them, or all on one. A
            // replica's hard limit is `repl-replica-max-backlog-bytes` (#774).
            "client-output-buffer-limit" => {
                if args.is_empty() {
                    return Err(format!("'{key}' needs a value"));
                }
                let value = args.join(" ");
                let classes = crate::output_limits::parse(&value)
                    .map_err(|why| format!("invalid value '{value}' for '{key}': {why}"))?;
                for (class, limit) in classes {
                    if class == crate::output_limits::Class::Replica {
                        set!(repl_replica_max_backlog_bytes, limit.hard);
                    }
                    self.client_output_buffer_limit.set(class, limit);
                }
            }
            "pubsub-backpressure" => {
                let value = one()?;
                let Some(policy) = crate::pubsub::BackpressurePolicy::parse(value) else {
                    return Err(format!(
                        "invalid value '{value}' for 'pubsub-backpressure': expected disconnect or drop"
                    ));
                };
                set!(pubsub_backpressure, policy);
            }
            "repl-replica-sync-max-backlog-bytes" => {
                set!(
                    repl_replica_sync_max_backlog_bytes,
                    parse_memory(key, one()?)?
                )
            }
            "repl-backlog-size" => set!(repl_backlog_size, parse_memory(key, one()?)?),
            "repl-backlog-ttl" => set!(repl_backlog_ttl, number(key, one()?)?),
            "repl-diskless-load" => {
                let value = one()?.to_ascii_lowercase();
                if crate::replication::flush_before_load(&value).is_none() {
                    return Err(format!(
                        "invalid value '{value}' for 'repl-diskless-load': expected disabled, \
                         on-empty-db, swapdb or flushdb"
                    ));
                }
                set!(repl_diskless_load, value)
            }
            "masterauth" | "primaryauth" => set!(masterauth, one()?.to_string()),
            "masteruser" | "primaryuser" => set!(masteruser, one()?.to_string()),
            "repl-timeout" => set!(repl_timeout, number(key, one()?)?),
            "shutdown-timeout" => set!(shutdown_timeout, number(key, one()?)?),
            "min-replicas-to-write" | "min-slaves-to-write" => {
                set!(min_replicas_to_write, number(key, one()?)?)
            }
            "min-replicas-max-lag" | "min-slaves-max-lag" => {
                set!(min_replicas_max_lag, number(key, one()?)?)
            }
            "repl-ping-replica-period" | "repl-ping-slave-period" => {
                set!(repl_ping_replica_period, number(key, one()?)?)
            }
            "replica-full-sync-guard" => {
                set!(replica_full_sync_guard, one()?.to_ascii_lowercase())
            }
            "replica-full-sync-guard-ratio" => {
                set!(replica_full_sync_guard_ratio, number(key, one()?)?)
            }
            "replica-announced-port" | "replica-announce-port" | "slave-announce-port" => {
                set!(replica_announced_port, number(key, one()?)?)
            }
            "replica-announce-ip" | "slave-announce-ip" => {
                set!(replica_announce_ip, one()?.to_string())
            }
            "replica-priority" | "slave-priority" => {
                let priority: u32 = number(key, one()?)?;
                if priority > i32::MAX as u32 {
                    return Err(format!(
                        "invalid value '{priority}' for '{key}': argument must be between 0 \
                         and 2147483647 inclusive"
                    ));
                }
                set!(replica_priority, priority)
            }
            "replica-announced" => set!(replica_announced, yes_no(key, one()?)?),
            "replicaof" | "slaveof" => match args {
                [host, port] => {
                    let _: u16 = number(key, port)?;
                    set!(replicaof, Some(vec![host.clone(), port.clone()]))
                }
                _ => return Err(format!("'{key}' takes a host and a port")),
            },
            "stream-idmp-duration" => set!(stream_idmp_duration, number(key, one()?)?),
            "stream-idmp-maxsize" => set!(stream_idmp_maxsize, number(key, one()?)?),
            "backupdirname" => {
                let name = one()?;
                if name.is_empty() {
                    return Err("'backupdirname' cannot be empty".into());
                }
                set!(backupdirname, name.to_string())
            }
            "appenddirname" => {
                let name = one()?;
                if name.is_empty() {
                    return Err("'appenddirname' cannot be empty".into());
                }
                set!(appenddirname, name.to_string())
            }
            "backup-sealed-ttl" => set!(backup_sealed_ttl, number(key, one()?)?),
            "preload-file" => set!(preload_file, one()?.to_string()),
            "tls-port" => set!(tls_port, number(key, one()?)?),
            "tls-cert-file" => set!(tls_cert_file, one()?.to_string()),
            "tls-key-file" => set!(tls_key_file, one()?.to_string()),
            "tls-ca-cert-file" => set!(tls_ca_cert_file, one()?.to_string()),
            "protected-mode" => set!(protected_mode, yes_no(key, one()?)?),
            "enable-debug-command" => {
                let value = one()?;
                let Some(mode) = DebugCommand::parse(value) else {
                    return Err(format!(
                        "invalid value '{value}' for 'enable-debug-command': expected no, yes \
                         or local"
                    ));
                };
                set!(enable_debug_command, mode)
            }
            "tls-cluster" => set!(tls_cluster, yes_no(key, one()?)?),
            "tls-replication" => set!(tls_replication, yes_no(key, one()?)?),
            "tls-client-cert-file" => set!(tls_client_cert_file, one()?.to_string()),
            "tls-client-key-file" => set!(tls_client_key_file, one()?.to_string()),
            // A list: one word or several, as `bind`.
            "tls-auth-clients-allowed-names" => {
                let names = allowed_names(&args.join(" "))
                    .map_err(|e| format!("invalid value for '{key}': {e}"))?;
                set!(tls_auth_clients_allowed_names, names.join(" "))
            }
            "tls-auth-clients" => {
                let value = one()?.to_ascii_lowercase();
                if !TLS_AUTH_CLIENTS.contains(&value.as_str()) {
                    return Err(format!(
                        "invalid value '{value}' for 'tls-auth-clients': expected yes, no or \
                         optional"
                    ));
                }
                set!(tls_auth_clients, value)
            }
            "notify-keyspace-events" => {
                let flags = one()?;
                if crate::keyspace_events::parse_ks_flags_strict(flags).is_none() {
                    return Err(format!(
                        "invalid value '{flags}' for 'notify-keyspace-events': {}",
                        crate::keyspace_events::BAD_FLAGS
                    ));
                }
                set!(notify_keyspace_events, flags.to_string())
            }

            // ── Redis directives that name something KiviDB has one way of
            // doing. The value KiviDB already behaves as is accepted quietly;
            // any other would be a promise it does not keep.
            "appendfilename" => {
                if one()? != crate::aof::AOF_PATH {
                    return Err(format!(
                        "'appendfilename' cannot be changed: the append-only file is always \
                         '{}'",
                        crate::aof::AOF_PATH
                    ));
                }
            }
            "dbfilename" => {
                if !matches!(one()?, "dump.kdb" | "dump.rdb") {
                    return Err(format!(
                        "'dbfilename' cannot be changed: the snapshot is always '{}'",
                        crate::aof::SNAPSHOT_PATH
                    ));
                }
            }
            "daemonize" => {
                if yes_no(key, one()?)? {
                    return no_effect("KiviDB runs in the foreground");
                }
            }
            // When the AOF is synced (#513). It used to be read and warned
            // about, and the file synced once a second whatever it said.
            "appendfsync" => {
                let value = one()?.to_ascii_lowercase();
                if !matches!(value.as_str(), "always" | "everysec" | "no") {
                    return Err(format!(
                        "invalid value '{value}' for 'appendfsync': expected always, everysec \
                         or no"
                    ));
                }
                let no = value == "no";
                set!(appendfsync, value);
                if no {
                    return Ok(Some(
                        "'appendfsync no' syncs the append-only file once a second, as \
                         'everysec' does"
                            .into(),
                    ));
                }
            }
            "save" => {
                if args.iter().any(|a| !a.is_empty()) {
                    return no_effect(
                        "KiviDB does not snapshot on a schedule — use `appendonly yes`, or \
                         BGSAVE",
                    );
                }
            }
            "replica-read-only" | "slave-read-only" => {
                if !yes_no(key, one()?)? {
                    return no_effect("a replica is always read-only");
                }
            }
            "aof-load-truncated" => {
                if !yes_no(key, one()?)? {
                    return no_effect("a truncated append-only file is always loaded");
                }
            }
            "logfile" => set!(logfile, one()?.to_string()),
            "log-format" => {
                let format = one()?.to_ascii_lowercase();
                if format != "text" && format != "json" {
                    return Err(format!(
                        "invalid value '{format}' for 'log-format': expected text or json"
                    ));
                }
                set!(log_format, format)
            }
            "pidfile" | "unixsocket" => {
                if !one()?.is_empty() {
                    return no_effect("not supported");
                }
            }
            "maxmemory-policy" => {
                let value = one()?.to_ascii_lowercase();
                if crate::eviction::Policy::parse(&value).is_none() {
                    return Err(format!(
                        "invalid value '{value}' for 'maxmemory-policy': expected one of {}",
                        crate::eviction::POLICY_NAMES
                    ));
                }
                set!(maxmemory_policy, value)
            }
            "maxmemory-samples" => {
                let n: usize = number(key, one()?)?;
                if !(1..=64).contains(&n) {
                    return Err("'maxmemory-samples' must be between 1 and 64".into());
                }
                set!(maxmemory_samples, n)
            }
            "lfu-log-factor" => set!(lfu_log_factor, number(key, one()?)?),
            "lfu-decay-time" => set!(lfu_decay_time, number(key, one()?)?),
            "activedefrag" => set!(activedefrag, yes_no(key, one()?)?),
            "allocator-give-back" => set!(allocator_give_back, yes_no(key, one()?)?),
            "disable-thp" => set!(disable_thp, yes_no(key, one()?)?),
            "active-defrag-ignore-bytes" => {
                set!(active_defrag_ignore_bytes, parse_memory(key, one()?)?)
            }
            "active-defrag-threshold-lower" => {
                set!(active_defrag_threshold_lower, number(key, one()?)?)
            }
            "active-defrag-cycle-max" => set!(active_defrag_cycle_max, number(key, one()?)?),
            "active-defrag-slab-waste-percent" => {
                let n: u32 = number(key, one()?)?;
                if n > 100 {
                    return Err(
                        "'active-defrag-slab-waste-percent' must be between 0 and 100".into(),
                    );
                }
                set!(active_defrag_slab_waste_percent, n)
            }
            "active-defrag-slab-waste-bytes" => {
                set!(active_defrag_slab_waste_bytes, parse_memory(key, one()?)?)
            }
            "active-defrag-full-slab-free-percent" => {
                let n: u32 = number(key, one()?)?;
                if n > 100 {
                    return Err(
                        "'active-defrag-full-slab-free-percent' must be between 0 and 100".into(),
                    );
                }
                set!(active_defrag_full_slab_free_percent, n)
            }
            "key-access-tracking" => set!(key_access_tracking, yes_no(key, one()?)?),
            "tracking-table-max-keys" => crate::tracking::DEFAULT_MAX_KEYS
                .store(number(key, one()?)?, std::sync::atomic::Ordering::Relaxed),
            // Tuning knobs for machinery KiviDB does not have, or does not
            // expose. They change nothing a client could observe.
            "activerehashing"
            | "always-show-logo"
            | "dynamic-hz"
            | "hz"
            | "io-threads"
            | "io-threads-do-reads"
            | "lazyfree-lazy-eviction"
            | "lazyfree-lazy-server-del"
            | "no-appendfsync-on-rewrite"
            | "proc-title-template"
            | "repl-disable-tcp-nodelay"
            | "repl-diskless-sync"
            | "repl-diskless-sync-delay"
            | "set-proc-title"
            | "stop-writes-on-bgsave-error"
            | "supervised"
            | "tcp-backlog" => {
                if args.is_empty() {
                    return Err(format!("'{key}' needs a value"));
                }
                // For `CONFIG GET`, as `CONFIG SET` remembers it, and
                // checked as it checks it.
                let value = args.join(" ");
                if let Some(reply) = crate::commands::server::config_set_global(key, &value)
                    && reply.starts_with(b"-")
                {
                    return Err(refused(key, &value, &reply));
                }
                return no_effect("KiviDB has no such setting");
            }

            // A setting `CONFIG SET` takes that is the server's as a whole
            // (`array-slice-size`, `busy-reply-threshold`, ...): set, and
            // checked, as `CONFIG SET` sets it. One of Redis's that KiviDB has
            // no use for (`hash-max-listpack-entries`, ...) is remembered, as
            // `CONFIG SET` remembers it, so that a redis.conf carried over
            // starts (#142).
            _ => {
                if args.is_empty() {
                    return Err(format!("'{key}' needs a value"));
                }
                let value = args.join(" ");
                match crate::commands::server::config_set_global(key, &value) {
                    Some(reply) if reply.starts_with(b"-") => {
                        return Err(refused(key, &value, &reply));
                    }
                    // Remembered for `CONFIG GET`, and in effect too. These
                    // were in effect from a config file, but it warned that
                    // they had no effect (#232).
                    Some(_)
                        if matches!(
                            key,
                            "latency-monitor-threshold"
                                | "timeout"
                                | "tcp-keepalive"
                                | "replica-serve-stale-data"
                                | "slave-serve-stale-data"
                                | "ts-duplicate-policy"
                                | "aof-ack-after-write"
                                | "maxclients"
                                | "lazyfree-lazy-expire"
                                | "lazyfree-lazy-user-del"
                                | "latency-tracking"
                                | "latency-tracking-info-percentiles"
                                | "set-max-intset-entries"
                                | "set-max-listpack-entries"
                                | "set-max-listpack-value"
                                | "hash-max-listpack-entries"
                                | "hash-max-ziplist-entries"
                                | "hash-max-listpack-value"
                                | "hash-max-ziplist-value"
                                | "zset-max-listpack-entries"
                                | "zset-max-ziplist-entries"
                                | "zset-max-listpack-value"
                                | "zset-max-ziplist-value"
                                | "rdbchecksum"
                                | "rdbcompression"
                        ) || (cfg!(feature = "lua")
                            && matches!(key, "busy-reply-threshold" | "lua-time-limit"))
                            || crate::commands::server::remembered_config(key).is_none() => {}
                    Some(_) => return no_effect("KiviDB has no such setting"),
                    None if key.starts_with("cluster-")
                        || !crate::redis_settings::is_redis_setting(key) =>
                    {
                        return Err(format!("unknown directive '{key}'"));
                    }
                    None => {
                        crate::commands::server::remember_config(key, &value);
                        return no_effect("KiviDB has no such setting");
                    }
                }
            }
        }
        Ok(None)
    }
}

/// Split a config line into words. A word may be quoted — `"…"`, with `\"`,
/// `\\`, `\n`, `\r` and `\t` — or `'…'`; a `#` where a word would start
/// begins a comment.
/// What a config file is told of a value `CONFIG SET` refused with `reply`.
fn refused(key: &str, value: &str, reply: &[u8]) -> String {
    let why = String::from_utf8_lossy(&reply[1..]);
    let why = why.trim_end();
    let why = why.strip_prefix("ERR ").unwrap_or(why);
    format!("invalid value '{value}' for '{key}': {why}")
}

/// Whether a directive's value may be a secret, which no message may print.
pub(crate) fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["pass", "auth", "secret", "token", "masteruser"]
        .iter()
        .any(|part| name.contains(part))
}

/// `error`, the refusal of directive `name` given `args`, with the values
/// left out when `name` may hold a secret.
pub(crate) fn redact(name: &str, args: &[String], error: String) -> String {
    if is_secret(name)
        && args
            .iter()
            .any(|a| !a.is_empty() && error.contains(a.as_str()))
    {
        format!("invalid value for '{name}' (not shown: it may be a secret)")
    } else {
        error
    }
}

pub(crate) fn split_config_line(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let Some(&first) = chars.peek() else { break };
        if first == '#' {
            break;
        }
        let mut word = String::new();
        if first == '"' || first == '\'' {
            chars.next();
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == first {
                    closed = true;
                    break;
                }
                if c == '\\' && first == '"' {
                    match chars.next() {
                        Some('n') => word.push('\n'),
                        Some('r') => word.push('\r'),
                        Some('t') => word.push('\t'),
                        Some(other) => word.push(other),
                        None => break,
                    }
                } else {
                    word.push(c);
                }
            }
            if !closed {
                return Err("unbalanced quotes".into());
            }
            if chars.peek().is_some_and(|c| !c.is_whitespace()) {
                return Err("a closing quote must be followed by a space".into());
            }
        } else {
            while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                word.push(c);
            }
        }
        words.push(word);
    }
    Ok(words)
}

/// A value as [`split_config_line`] reads it back: quoted if it has to be.
fn quote(value: &str) -> String {
    if !value.is_empty()
        && !value.starts_with(['#', '"', '\''])
        && !value.contains(|c: char| c.is_whitespace() || c == '\\')
    {
        return value.to_string();
    }
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A size as Redis config files write them: `1048576`, `1mb`, `512k`, `2GB`.
/// `k`, `m` and `g` are powers of 1000; `kb`, `mb` and `gb` powers of 1024.
pub(crate) fn parse_memory(key: &str, value: &str) -> Result<u64, String> {
    let lower = value.to_ascii_lowercase();
    let digits = lower.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit: u64 = match &lower[digits.len()..] {
        "" | "b" => 1,
        "k" => 1000,
        "kb" => 1024,
        "m" => 1000 * 1000,
        "mb" => 1024 * 1024,
        "g" => 1000 * 1000 * 1000,
        "gb" => 1024 * 1024 * 1024,
        _ => {
            return Err(format!(
                "invalid value '{value}' for '{key}': not a memory size"
            ));
        }
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(unit))
        .ok_or_else(|| format!("invalid value '{value}' for '{key}': not a memory size"))
}

// Redis takes up to LONG_MAX for hll-sparse-max-bytes, and refuses a leading '+'.
fn parse_hll_sparse_max_bytes(key: &str, value: &str) -> Result<u64, String> {
    if value.starts_with('+') {
        return Err(format!(
            "invalid value '{value}' for '{key}': not a memory size"
        ));
    }
    parse_memory(key, value).and_then(|n| {
        if n <= i64::MAX as u64 {
            Ok(n)
        } else {
            Err(format!(
                "invalid value '{value}' for '{key}': must be between 0 and {}",
                i64::MAX
            ))
        }
    })
}

fn parse_hll_sparse_max_bytes_flag(value: &str) -> Result<u64, String> {
    parse_hll_sparse_max_bytes("--hll-sparse-max-bytes", value)
}

/// [`parse_memory`] for a command-line flag, which Redis takes with units too
/// (`--maxmemory 3gb`).
fn parse_memory_flag(value: &str) -> Result<usize, String> {
    parse_memory("--maxmemory", value)
        .and_then(|n| usize::try_from(n).map_err(|_| format!("invalid value '{value}': too large")))
}

/// Parse Redis-style `yes` / `no` into a bool. Used by `--cluster-enabled`
/// and any future flags that want to mirror redis.conf phrasing rather than
/// clap's default `true` / `false`.
fn parse_index_threads(s: &str) -> Result<crate::vector::backlog::IndexThreads, String> {
    crate::vector::backlog::IndexThreads::parse(s).ok_or_else(|| {
        format!(
            "invalid value '{s}' for 'search-index-threads': expected auto or a number from 0 to {}",
            crate::vector::backlog::MAX_INDEX_THREADS
        )
    })
}

fn parse_yes_no(s: &str) -> Result<bool, String> {
    match s.to_ascii_lowercase().as_str() {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        other => Err(format!("expected 'yes' or 'no', got '{other}'")),
    }
}

/// A setting's own name, for one Redis also takes under an older one
/// (`CONFIG SET`, `CONFIG GET`, `CONFIG REWRITE`).
pub fn setting_name(name: &str) -> &str {
    match name {
        "cluster-slave-no-failover" => "cluster-replica-no-failover",
        "slave-lazy-flush" => "replica-lazy-flush",
        "slave-serve-stale-data" => "replica-serve-stale-data",
        "slave-read-only" => "replica-read-only",
        "slave-ignore-maxmemory" => "replica-ignore-maxmemory",
        "slave-announce-ip" => "replica-announce-ip",
        "cluster-slave-validity-factor" => "cluster-replica-validity-factor",
        "list-max-ziplist-size" => "list-max-listpack-size",
        "slave-priority" => "replica-priority",
        "slave-announce-port" => "replica-announce-port",
        "repl-ping-slave-period" => "repl-ping-replica-period",
        "min-slaves-to-write" => "min-replicas-to-write",
        "min-slaves-max-lag" => "min-replicas-max-lag",
        "lua-time-limit" => "busy-reply-threshold",
        "hash-max-ziplist-entries" => "hash-max-listpack-entries",
        "zset-max-ziplist-entries" => "zset-max-listpack-entries",
        "hash-max-ziplist-value" => "hash-max-listpack-value",
        "zset-max-ziplist-value" => "zset-max-listpack-value",
        "slaveof" => "replicaof",
        other => other,
    }
}

/// The settings `CONFIG GET` lists that `CONFIG REWRITE` does not write,
/// and why. Every other one is written ([`Config::rewrite_with`]); a test
/// checks the list against `CONFIG GET *`, so a setting added later is
/// written, or added here with its reason.
pub const NOT_REWRITTEN: &[(&str, &str)] = &[
    ("appendonly", "written as `aof`"),
    (
        "auto-aof-rewrite-percentage",
        "written as `aof-rewrite-percentage`",
    ),
    (
        "auto-aof-rewrite-min-size",
        "written as `aof-rewrite-min-size`",
    ),
    (
        "dbfilename",
        "always `dump.kdb`: the setting cannot change it",
    ),
    (
        "appendfilename",
        "always `appendonly.aof`: the setting cannot change it",
    ),
    ("tcp-backlog", "always 511: the setting cannot change it"),
];

/// Error returned by `Config::rewrite_to_disk`.
pub enum RewriteError {
    /// The server was not started from a config file: there is none to
    /// rewrite.
    NoConfigFile,
    /// The server read this file only because it is the default path, not
    /// because `--configfile` named it; the file may be another server's
    /// (#475).
    DefaultConfigFile(String),
    Io(std::io::Error),
    /// The new file replaced the old one, but its directory could not be
    /// synced.
    DirectorySync(std::io::Error),
}

/// `host:port` as a socket address is written: an IPv6 address in brackets
/// (`[::1]:6379`). `bind ::` and `bind ::1` were joined as `:::6379`, which
/// is no address, and the server did not start.
pub fn host_port(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Why `value` is not a `cluster-announce-client-ipv4` (`ipv6` false) or
/// `-ipv6` address, as Valkey words it; `None` when it is one, or empty
/// (unset).
pub fn client_ip_error(value: &str, ipv6: bool) -> Option<&'static str> {
    if value.is_empty() {
        return None;
    }
    if ipv6 {
        value
            .parse::<std::net::Ipv6Addr>()
            .err()
            .map(|_| "Invalid IPv6 address")
    } else {
        value
            .parse::<std::net::Ipv4Addr>()
            .err()
            .map(|_| "Invalid IPv4 address")
    }
}

#[cfg(test)]
mod config_file_tests {
    use super::*;

    fn load(text: &str) -> Result<(Config, Vec<String>), String> {
        let mut config = Config::default();
        let warnings = config.apply_config_text(text, &|_| false)?;
        Ok((config, warnings))
    }

    /// The words of the line of `text` that sets `name`.
    fn line_of(text: &str, name: &str) -> Vec<String> {
        let line = text
            .lines()
            .find(|line| line.split_whitespace().next() == Some(name))
            .unwrap_or_else(|| panic!("no {name} in\n{text}"));
        split_config_line(line).unwrap()
    }

    /// Secrets, user names and addresses are written so that each reads back
    /// as the one value it is: spaces, quotes, `#`, backslashes and
    /// non-ASCII included. `with_values` takes a secret whole, and empty
    /// unsets it.
    #[test]
    fn rewrite_writes_bind_when_one_was_set() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kividb.conf");
        std::fs::write(&path, "").unwrap();
        let config = Config {
            configfile: path.to_str().unwrap().to_string(),
            configfile_loaded: true,
            configfile_named: true,
            ..Config::default()
        };
        // As CONFIG REWRITE calls it: with every value in effect, `bind`'s too.
        let rows = [("bind".to_string(), config.bind.clone())];
        let in_effect = config.with_values(&rows);
        assert!(!in_effect.bind_explicit);
        assert!(in_effect.rewrite_with(&rows).is_ok());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("bind")), "{text}");
        let (read_back, _) = load(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert!(!read_back.bind_explicit);
        assert_eq!(read_back.bind, crate::listen::DEFAULT_BIND);

        let (set, _) = load("bind 127.0.0.1 -::1\n").unwrap();
        let config = Config {
            configfile: path.to_str().unwrap().to_string(),
            configfile_loaded: true,
            configfile_named: true,
            ..set
        };
        assert!(config.rewrite_with(&[]).is_ok());
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            line_of(&text, "bind"),
            ["bind", "127.0.0.1", "-::1"],
            "{text}"
        );
    }

    #[test]
    fn rewrite_writes_values_that_read_back_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kividb.conf");
        std::fs::write(&path, "").unwrap();
        let odd = "a \"b\" # c 'd' \\ é\tf";
        let mut config = Config {
            configfile: path.to_str().unwrap().to_string(),
            configfile_loaded: true,
            configfile_named: true,
            requirepass: "at start".into(),
            masterauth: "at start".into(),
            bind_explicit: true,
            ..Config::default()
        };
        config = config.with_values(&[
            ("requirepass".into(), odd.into()),
            ("masterauth".into(), odd.into()),
            ("masteruser".into(), "user # one".into()),
            ("cluster-bus-secret".into(), odd.into()),
        ]);
        config.cluster_announce_hostname = "#host".into();
        let rewritten = config.rewrite_with(&[("tls-key-file-pass".into(), odd.into())]);
        assert!(rewritten.is_ok(), "the rewrite failed");
        let text = std::fs::read_to_string(&path).unwrap();
        for (name, value) in [
            ("requirepass", odd),
            ("masterauth", odd),
            ("masteruser", "user # one"),
            ("cluster-bus-secret", odd),
            ("tls-key-file-pass", odd),
            ("cluster-announce-hostname", "#host"),
        ] {
            assert_eq!(line_of(&text, name), [name, value], "{text}");
        }
        // `bind` as Redis writes it: one word for each address.
        assert_eq!(line_of(&text, "bind"), ["bind", "*", "-::*"], "{text}");
        let line = text.lines().find(|l| l.starts_with("bind ")).unwrap();
        let (read_back, _) = load(&format!("{line}\n")).unwrap();
        assert_eq!(read_back.bind, config.bind);

        // A secret is taken as given, whatever its text.
        let unset = config.with_values(&[
            ("requirepass".into(), String::new()),
            ("masterauth".into(), String::new()),
            ("cluster-bus-secret".into(), "**redacted**".into()),
        ]);
        assert_eq!(unset.requirepass, "");
        assert_eq!(unset.masterauth, "");
        assert_eq!(unset.cluster_bus_secret, "**redacted**");
    }

    /// No value a client can set (a remembered setting, a path, a user name,
    /// a password) puts a second directive into the rewritten file, whatever
    /// CR, LF or `#` it holds: every line reads back as one directive, each
    /// directive once.
    #[test]
    fn rewrite_writes_one_directive_per_setting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kividb.conf");
        std::fs::write(&path, "").unwrap();
        let config = Config {
            configfile: path.to_str().unwrap().to_string(),
            configfile_loaded: true,
            configfile_named: true,
            logfile: "log\nrequirepass injected".into(),
            masteruser: "u\r\nmasterauth injected".into(),
            requirepass: "# p\nq".into(),
            users: vec!["user default on nopass ~* &* +@all".into()],
            ..Config::default()
        };
        let rows: Vec<(String, String)> = [
            ("tls-ciphersuites", "a\nrequirepass injected"),
            ("tls-protocols", "#b c\r\nmasterauth injected"),
            ("locale-collate", "d e # f\rg"),
        ]
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect();
        assert!(config.rewrite_with(&rows).is_ok(), "the rewrite failed");
        let text = std::fs::read_to_string(&path).unwrap();
        let mut seen = std::collections::HashSet::new();
        for line in text.lines() {
            let words = split_config_line(line).unwrap_or_else(|e| panic!("{e}: {line:?}"));
            let name = words[0].clone();
            assert!(seen.insert(name.clone()), "{name} twice:\n{text}");
        }
        assert_eq!(
            line_of(&text, "tls-ciphersuites"),
            ["tls-ciphersuites", "a", "requirepass", "injected"]
        );
        assert_eq!(line_of(&text, "requirepass"), ["requirepass", "# p\nq"]);
        assert_eq!(
            line_of(&text, "logfile"),
            ["logfile", "log\nrequirepass injected"]
        );
        assert!(!seen.contains("masterauth"), "{text}");
    }

    /// The config file's `user` lines are kept whole, read as an ACL file's
    /// lines are, the keyword in any case; a rule that is not one is an
    /// error, with its line.
    #[test]
    fn user_lines_are_read_as_acl_lines() {
        let (c, _) = load("user alice on >p ~* +@all\nUSER bob off\n").unwrap();
        assert_eq!(c.users, ["user alice on >p ~* +@all", "user bob off"]);
        let err = load("port 1\nuser carol on notarule\n").unwrap_err();
        assert!(err.starts_with("line 2:"), "{err}");
    }

    /// The rewritten file replaces the old one whole, and nothing is left
    /// at the temporary path.
    #[test]
    fn rewrite_replaces_the_file_and_leaves_no_temporary_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kividb.conf");
        std::fs::write(&path, "port 1\n").unwrap();
        let config = Config {
            configfile: path.to_str().unwrap().to_string(),
            configfile_loaded: true,
            configfile_named: true,
            port: 7777,
            ..Config::default()
        };
        assert!(config.rewrite_with(&[]).is_ok(), "the rewrite failed");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("port 7777\n"), "{text}");
        assert!(!path.with_extension("tmp").exists());
    }

    #[test]
    fn tls_auth_clients_takes_yes_no_or_optional() {
        assert_eq!(Config::default().tls_auth_clients, "yes");
        let (c, _) = load("tls-auth-clients OPTIONAL\n").unwrap();
        assert_eq!(c.tls_auth_clients, "optional");
        let err = load("tls-auth-clients maybe\n").unwrap_err();
        assert!(err.contains("tls-auth-clients"), "{err}");
    }

    #[test]
    fn maxmemory_on_the_command_line_takes_units_as_in_redis() {
        use clap::Parser;
        let at =
            |v: &str| Config::try_parse_from(["kividb", "--maxmemory", v]).map(|c| c.maxmemory);
        assert_eq!(at("3gb").unwrap(), 3 * 1024 * 1024 * 1024);
        assert_eq!(at("512mb").unwrap(), 512 * 1024 * 1024);
        assert_eq!(at("1000").unwrap(), 1000);
        assert!(at("lots").is_err());
    }

    #[test]
    fn hll_write_format_cli_option_is_validated() {
        use clap::Parser;
        let config = Config::try_parse_from(["kividb", "--hll-write-format", "redis"]).unwrap();
        assert_eq!(config.hll_write_format, "redis");
        assert!(config.validate(false).is_ok());

        let sparse =
            Config::try_parse_from(["kividb", "--hll-write-format", "Redis-Sparse"]).unwrap();
        assert!(sparse.validate(false).is_ok());

        let invalid = Config::try_parse_from(["kividb", "--hll-write-format", "invalid"]).unwrap();
        assert!(
            invalid
                .validate(false)
                .unwrap_err()
                .contains("hll-write-format")
        );
    }

    #[test]
    fn hll_sparse_max_bytes_takes_sizes_up_to_redis_limit() {
        use clap::Parser;
        let flag = |value: &str| {
            Config::try_parse_from(["kividb", "--hll-sparse-max-bytes", value])
                .map(|config| config.hll_sparse_max_bytes)
        };
        assert_eq!(
            Config::try_parse_from(["kividb"])
                .unwrap()
                .hll_sparse_max_bytes,
            3000
        );
        assert_eq!(Config::default().hll_sparse_max_bytes, 3000);
        assert_eq!(Config::default_replica().hll_sparse_max_bytes, 3000);
        assert_eq!(flag("0").unwrap(), 0);
        assert_eq!(flag("1kb").unwrap(), 1024);
        assert_eq!(flag("9223372036854775807").unwrap(), i64::MAX as u64);
        for invalid in ["9223372036854775808", "-1", "+5", "abc", "1.5", ""] {
            assert!(flag(invalid).is_err(), "{invalid}");
        }

        let (config, warnings) =
            load("hll-sparse-max-bytes 2kb\nhll-write-format REDIS-SPARSE\n").unwrap();
        assert_eq!(config.hll_sparse_max_bytes, 2048);
        assert_eq!(config.hll_write_format, "redis-sparse");
        assert!(warnings.is_empty(), "{warnings:?}");
        for invalid in [
            "hll-sparse-max-bytes -1\n",
            "hll-sparse-max-bytes +5\n",
            "hll-sparse-max-bytes 9223372036854775808\n",
            "hll-sparse-max-bytes 1 2\n",
            "hll-write-format sparse\n",
        ] {
            assert!(load(invalid).is_err(), "{invalid}");
        }
    }

    // Files from earlier releases, which only remembered hll-sparse-max-bytes, load unchanged.
    #[test]
    fn older_config_files_keep_their_hll_settings() {
        let (config, warnings) = load("port 7001\nhll-write-format redis\n").unwrap();
        assert_eq!(config.hll_write_format, "redis");
        assert_eq!(config.hll_sparse_max_bytes, 3000);
        assert!(warnings.is_empty(), "{warnings:?}");

        let (config, warnings) = load("hll-sparse-max-bytes 3000\n").unwrap();
        assert_eq!(config.hll_write_format, "legacy");
        assert_eq!(config.hll_sparse_max_bytes, 3000);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn rewrite_keeps_the_hll_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kividb.conf");
        std::fs::write(&path, "").unwrap();
        let config = Config {
            configfile: path.to_str().unwrap().to_string(),
            configfile_loaded: true,
            configfile_named: true,
            ..Config::default()
        };
        for (format, bytes) in [
            ("legacy", "3000"),
            ("redis", "0"),
            ("redis-sparse", "12304"),
        ] {
            let config = config.with_values(&[
                ("hll-write-format".into(), format.into()),
                ("hll-sparse-max-bytes".into(), bytes.into()),
            ]);
            assert!(config.rewrite_with(&[]).is_ok(), "the rewrite failed");
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                line_of(&text, "hll-write-format"),
                ["hll-write-format", format]
            );
            assert_eq!(
                line_of(&text, "hll-sparse-max-bytes"),
                ["hll-sparse-max-bytes", bytes]
            );
            let (read_back, _) = load(&text).unwrap();
            assert_eq!(read_back.hll_write_format, format);
            assert_eq!(read_back.hll_sparse_max_bytes.to_string(), bytes);
        }
    }

    #[test]
    fn search_resp3_reply_is_auto_until_set_and_is_validated() {
        use clap::Parser;
        assert_eq!(Config::default().search_resp3_reply, "auto");
        let config = Config::try_parse_from(["kividb", "--search-resp3-reply", "valkey"]).unwrap();
        assert_eq!(config.search_resp3_reply, "valkey");
        assert!(config.validate(false).is_ok());
        let invalid = Config::try_parse_from(["kividb", "--search-resp3-reply", "both"]).unwrap();
        assert!(
            invalid
                .validate(false)
                .unwrap_err()
                .contains("search-resp3-reply")
        );
        assert_eq!(
            load(
                "search-resp3-reply Redis
"
            )
            .unwrap()
            .0
            .search_resp3_reply,
            "redis"
        );
        assert!(
            load(
                "search-resp3-reply both
"
            )
            .is_err()
        );
    }

    #[test]
    fn protected_mode_is_on_until_turned_off_or_a_bind_address_is_given() {
        let c = Config::default();
        assert!(c.protected_mode && !c.bind_explicit);
        assert!(!load("protected-mode no\n").unwrap().0.protected_mode);
        assert!(load("protected-mode yes\n").unwrap().0.protected_mode);
        assert!(load("protected-mode maybe\n").is_err());
        assert!(load("bind 0.0.0.0\n").unwrap().0.bind_explicit);
    }

    #[test]
    fn bind_takes_a_list_of_addresses_as_redis_does() {
        assert_eq!(Config::default().bind, "* -::*");
        assert!(!Config::default().bind_explicit);
        let (c, w) = load("bind 127.0.0.1 -::1\n").unwrap();
        assert_eq!(c.bind, "127.0.0.1 -::1");
        assert!(c.bind_explicit && w.is_empty(), "{w:?}");
        assert_eq!(c.first_bind_ip(), "127.0.0.1");
        let (c, _) = load("bind \"* -::*\"\n").unwrap();
        assert_eq!(c.bind, "* -::*");
        assert_eq!(c.first_bind_ip(), "0.0.0.0");
        for bad in [
            "bind\n",
            "bind localhost\n",
            "bind 10.0.0.1 10.0.0.1\n",
            "bind 1.2.3\n",
        ] {
            assert!(load(bad).is_err(), "{bad}");
        }
        let seventeen: Vec<String> = (1..=17).map(|i| format!("10.0.0.{i}")).collect();
        assert!(load(&format!("bind {}\n", seventeen.join(" "))).is_err());
        let bad = Config {
            bind: "nowhere".into(),
            ..Config::default()
        };
        assert!(bad.validate(true).is_err());
    }

    #[test]
    fn pubsub_backpressure_defaults_to_disconnect_and_parses_cli_and_file() {
        use crate::pubsub::BackpressurePolicy;
        use clap::Parser;
        assert_eq!(
            Config::default().pubsub_backpressure,
            BackpressurePolicy::Disconnect
        );
        let flag = |v: &str| {
            Config::try_parse_from(["kividb", "--pubsub-backpressure", v])
                .map(|c| c.pubsub_backpressure)
        };
        assert_eq!(flag("disconnect").unwrap(), BackpressurePolicy::Disconnect);
        assert_eq!(flag("DROP").unwrap(), BackpressurePolicy::Drop);
        assert!(flag("block").is_err());
        let file = |text: &str| load(text).map(|(c, _)| c.pubsub_backpressure);
        assert_eq!(
            file("pubsub-backpressure drop\n").unwrap(),
            BackpressurePolicy::Drop
        );
        assert_eq!(
            file("pubsub-backpressure DISCONNECT\n").unwrap(),
            BackpressurePolicy::Disconnect
        );
        assert!(file("pubsub-backpressure block\n").is_err());
    }

    #[test]
    fn enable_debug_command_is_no_unless_set_at_startup() {
        use clap::Parser;
        assert_eq!(Config::default().enable_debug_command, DebugCommand::No);
        let flag = |v: &str| {
            Config::try_parse_from(["kividb", "--enable-debug-command", v])
                .map(|c| c.enable_debug_command)
        };
        assert_eq!(flag("no").unwrap(), DebugCommand::No);
        assert_eq!(flag("YES").unwrap(), DebugCommand::Yes);
        assert_eq!(flag("local").unwrap(), DebugCommand::Local);
        assert!(flag("maybe").is_err());
        let file = |text: &str| load(text).map(|(c, _)| c.enable_debug_command);
        assert_eq!(file("enable-debug-command no\n"), Ok(DebugCommand::No));
        assert_eq!(file("enable-debug-command yes\n"), Ok(DebugCommand::Yes));
        assert_eq!(
            file("enable-debug-command Local\n"),
            Ok(DebugCommand::Local)
        );
        let err = file("enable-debug-command maybe\n").unwrap_err();
        assert!(err.contains("expected no, yes or local"), "{err}");
        assert!(file("enable-debug-command\n").is_err());
    }

    #[test]
    fn local_debug_is_for_loopback_clients() {
        assert!(DebugCommand::Local.allows("127.0.0.1:5000"));
        assert!(DebugCommand::Local.allows("[::1]:5000"));
        // An address that cannot be read is not taken for a local one.
        assert!(!DebugCommand::Local.allows("/tmp/kividb.sock"));
        assert!(!DebugCommand::Local.allows("10.0.0.7:5000"));
        assert!(DebugCommand::Yes.allows("10.0.0.7:5000"));
        assert!(!DebugCommand::No.allows("127.0.0.1:5000"));
    }

    /// `appendonly`, Redis's spelling of the AOF switch, must work in a config file.
    #[test]
    fn the_redis_spelling_of_the_aof_switch_is_understood() {
        assert!(load("appendonly yes\n").unwrap().0.aof);
        assert!(load("aof yes\n").unwrap().0.aof);
        assert!(!load("appendonly no\n").unwrap().0.aof);
    }

    #[test]
    fn an_unknown_directive_is_an_error_that_names_its_line() {
        let err = load("port 7000\n\n# comment\nthis-directive-does-not-exist 42\n").unwrap_err();
        assert!(err.contains("line 4"), "{err}");
        assert!(
            err.contains("unknown directive 'this-directive-does-not-exist'"),
            "{err}"
        );
    }

    #[test]
    fn a_value_that_cannot_be_understood_is_an_error() {
        for bad in [
            "maxmemory notanumber",
            "port seventy",
            "port 70000",
            "appendonly maybe",
            "databases 0",
            "loglevel shouting",
            "replicaof onlyhost",
            "port",
            "port 1 2",
            "requirepass \"unterminated",
            "maxmemory-policy allkeys-mru",
            "maxmemory-samples 0",
            "daemonize maybe",
            "dbfilename other.rdb",
        ] {
            let err = load(bad).unwrap_err();
            assert!(err.starts_with("line 1: "), "{bad}: {err}");
        }
    }

    #[test]
    fn memory_sizes_take_units() {
        assert_eq!(
            load("maxmemory 100mb").unwrap().0.maxmemory,
            100 * 1024 * 1024
        );
        assert_eq!(load("maxmemory 2G").unwrap().0.maxmemory, 2_000_000_000);
        assert_eq!(load("maxmemory 4096").unwrap().0.maxmemory, 4096);
        assert_eq!(
            load("auto-aof-rewrite-min-size 64mb")
                .unwrap()
                .0
                .aof_rewrite_min_size,
            64 * 1024 * 1024
        );
    }

    #[test]
    fn quotes_and_comments() {
        let (config, _) = load("requirepass \"pa ss#word\" # the password\n").unwrap();
        assert_eq!(config.requirepass, "pa ss#word");
        let (config, _) = load("requirepass 'a\"b'\n").unwrap();
        assert_eq!(config.requirepass, "a\"b");
        let (config, _) = load("requirepass p#ss\n").unwrap();
        assert_eq!(config.requirepass, "p#ss");
        for value in ["plain", "has space", "#hash", "quo\"te", "back\\slash", ""] {
            let words = split_config_line(&format!("k {}", quote(value))).unwrap();
            assert_eq!(words, ["k", value]);
        }
    }

    /// `--threads N` is taken as it is, whatever the machine (#873); only
    /// `0` asks src/cpus.rs, whose rule has tests of its own.
    #[test]
    fn threads_given_are_exact() {
        for n in [1, 3, 64, 1000] {
            let config = Config {
                threads: n,
                ..Config::default()
            };
            assert_eq!(config.resolve_threads(), n);
            assert_eq!(config.threads_reason(), "--threads");
        }
        let auto = Config::default();
        assert_eq!(auto.threads, 0);
        assert!(auto.resolve_threads() >= 1);
        assert_eq!(
            auto.threads_reason(),
            "auto: the available CPUs minus 2, all of them below 4"
        );
    }

    #[test]
    fn the_command_line_wins_over_the_file() {
        let mut config = Config {
            port: 7000,
            ..Config::default()
        };
        config
            .apply_config_text("port 8000\nthreads 3\n", &|id| id == "port")
            .unwrap();
        assert_eq!(config.port, 7000);
        assert_eq!(config.threads, 3);
        // A value the command line overrides is still checked.
        assert!(
            config
                .apply_config_text("port x\n", &|id| id == "port")
                .is_err()
        );
    }

    /// What `CONFIG SET` takes, the file takes too (#142): the settings the
    /// server keeps for itself are set as `CONFIG SET` sets them, Redis's
    /// are accepted with a warning, and a misspelt name still stops the
    /// server. The values are the defaults: the settings are the process's.
    #[test]
    fn config_set_settings_are_directives_too() {
        let (_, warnings) = load(
            "stream-node-max-entries 100\nstream-node-max-bytes 4kb\n\
             tracking-table-max-keys 1000000\nbusy-reply-threshold 5000\n\
             search-timeout 0\nsearch-on-timeout return\nsearch-default-dialect 1\n",
        )
        .unwrap();
        #[cfg(feature = "lua")]
        assert!(warnings.is_empty(), "{warnings:?}");
        #[cfg(not(feature = "lua"))]
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let (_, warnings) = load(
            "maxclients 10000\nlatency-tracking yes\nlist-compress-depth 0\n\
             proto-max-bulk-len 512mb\nlatency-monitor-threshold 0\nacllog-max-len 128\n",
        )
        .unwrap();
        // All but maxclients, latency-tracking and latency-monitor-threshold,
        // which the latency monitor and `INFO latencystats` go by (#158,
        // #232), and acllog-max-len, which the ACL log goes by.
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(
            warnings[0].contains("'list-compress-depth'"),
            "{warnings:?}"
        );
        // The sorted sets' limits are in effect: no warning.
        let (_, warnings) =
            load("zset-max-listpack-entries 128\nzset-max-ziplist-value 64\n").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let err = load("maxclients 0\n").unwrap_err();
        assert!(err.contains("maxclients"), "{err}");
        let err = load("array-slice-size 300\n").unwrap_err();
        assert!(err.contains("power of two"), "{err}");
        let err = load("stream-node-max-entries -1\n").unwrap_err();
        assert!(err.contains("stream-node-max-entries"), "{err}");
        for bad in [
            "search-timeout -1\n",
            "search-timeout soon\n",
            "search-on-timeout never\n",
        ] {
            let err = load(bad).unwrap_err();
            assert!(err.contains("search-"), "{bad}: {err}");
        }
        for typo in ["maxclientz 1\n", "cluster-allow-reads-when-down yes\n"] {
            let err = load(typo).unwrap_err();
            assert!(err.contains("unknown directive"), "{typo}: {err}");
        }
    }

    /// `lazyfree-lazy-expire`, `lazyfree-lazy-user-del` (#754) and
    /// `latency-tracking` from a config file are set, as `CONFIG SET` sets
    /// them, and not reported as having no effect: they have one (#232). A
    /// value other than yes or no is refused, there and in the other
    /// `lazyfree-*` directives.
    #[test]
    fn lazyfree_lazy_expire_and_latency_tracking_are_applied_from_the_file() {
        // Only to what they are already: other tests of this process go by
        // them. tests/expired_propagation.rs sets `no` from a file.
        let (_, warnings) =
            load("lazyfree-lazy-expire YES\nlazyfree-lazy-user-del no\nlatency-tracking yes\n")
                .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        for bad in [
            "lazyfree-lazy-expire maybe\n",
            "lazyfree-lazy-user-del 1\n",
            "lazyfree-lazy-user-flush on\n",
            "latency-tracking sometimes\n",
        ] {
            let err = load(bad).unwrap_err();
            assert!(err.contains("'yes' or 'no'"), "{bad}: {err}");
        }
        assert_eq!(
            crate::commands::server::remembered_config("lazyfree-lazy-expire").as_deref(),
            Some("yes")
        );
    }

    /// `latency-tracking-info-percentiles` is read as Redis reads it (#255).
    /// The inputs through "1e1" were each run against Redis 8.10.3, and what
    /// it answered is what is asserted; `0x` and `--5` are not numbers to any
    /// `strtod`.
    #[test]
    fn latency_percentiles_are_read_as_redis_reads_them() {
        use crate::commands::server::parse_latency_percentiles as parse;
        let not_numbers = Err("Invalid latency-tracking-info-percentiles parameters");
        let out_of_range =
            Err("latency-tracking-info-percentiles parameters should sit between [0.0,100.0]");
        assert_eq!(parse(""), Ok(vec![]));
        assert_eq!(parse("50 99 99.9"), Ok(vec![50.0, 99.0, 99.9]));
        assert_eq!(parse("0"), Ok(vec![0.0]));
        assert_eq!(parse("100"), Ok(vec![100.0]));
        assert_eq!(parse("0x10"), Ok(vec![16.0]));
        assert_eq!(parse("1e1"), Ok(vec![10.0]));
        for bad in [
            "abc", "50 abc", " 50", "50 ", "50  99", "nan", "0x", "--5", "1e-400",
        ] {
            assert_eq!(parse(bad), not_numbers, "{bad:?}");
        }
        for bad in ["101", "-1", "inf"] {
            assert_eq!(parse(bad), out_of_range, "{bad:?}");
        }
    }

    /// What `CONFIG GET` gives back is the numbers as Redis writes them: `%f`,
    /// trailing zeros trimmed (#255).
    #[test]
    fn latency_percentiles_read_back_as_redis_writes_them() {
        use crate::commands::server::format_latency_percentiles as text;
        assert_eq!(text(&[]), "");
        assert_eq!(text(&[50.0, 99.0, 99.9]), "50 99 99.9");
        assert_eq!(text(&[16.0, 10.0]), "16 10");
        assert_eq!(text(&[0.0, 100.0]), "0 100");
        assert_eq!(text(&[50.0, 99.9]), "50 99.9");
        // Rounded as `%f` rounds, and a negative zero keeps its sign
        // (what Redis 8.10.3 read back for `99.9999999`, `-0` and `1e-310`).
        assert_eq!(text(&[99.9999999]), "100");
        assert_eq!(text(&[-0.0]), "-0");
        assert_eq!(text(&[1e-310]), "0");
    }

    /// The file refuses what `CONFIG SET` refuses, with the same words (#255).
    /// A value that is valid is only the one it already is: other tests of
    /// this process go by it. (A double space cannot be tried here: the file
    /// splits a line into words.)
    #[test]
    fn latency_tracking_info_percentiles_are_checked_in_the_file() {
        let (_, warnings) = load("latency-tracking-info-percentiles 50 99 99.9\n").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        for bad in ["abc", "50 abc", "nan"] {
            let err = load(&format!("latency-tracking-info-percentiles {bad}\n")).unwrap_err();
            assert!(
                err.contains("Invalid latency-tracking-info-percentiles parameters"),
                "{bad}: {err}"
            );
        }
        for bad in ["101", "-1", "inf"] {
            let err = load(&format!("latency-tracking-info-percentiles {bad}\n")).unwrap_err();
            assert!(
                err.contains("should sit between [0.0,100.0]"),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn redis_directives_with_no_effect_are_reported_and_not_fatal() {
        let (_, warnings) =
            load("save 900 1\ntcp-backlog 511\nappendfsync no\ndaemonize yes\n").unwrap();
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(warnings[0].contains("line 1") && warnings[0].contains("'save'"));
        assert!(
            warnings[3].contains("line 4")
                && warnings[3].contains("'daemonize'")
                && warnings[3].contains("foreground")
        );
        // The values KiviDB already behaves as are not worth a warning.
        let (_, warnings) =
            load("save \"\"\nappendfsync everysec\ndaemonize no\ndbfilename dump.kdb\n").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    /// `appendfsync` is read from the file, not warned about and ignored
    /// (#513).
    #[test]
    fn appendfsync_is_read_from_the_file() {
        let (config, warnings) = load("appendfsync always\n").unwrap();
        assert_eq!(config.appendfsync, "always");
        assert!(warnings.is_empty(), "{warnings:?}");
        let (config, _) = load("appendfsync EVERYSEC\n").unwrap();
        assert_eq!(config.appendfsync, "everysec");
        assert!(load("appendfsync sometimes\n").is_err());
    }

    /// Every option the file can set is asked about by the name clap knows
    /// it under — a wrong name there would panic at startup.
    #[test]
    fn every_directive_asks_about_an_option_that_exists() {
        use clap::CommandFactory;
        let command = Config::command();
        let known: Vec<String> = command
            .get_arguments()
            .map(|a| a.get_id().to_string())
            .collect();
        let everything = "port 1\nbind 127.0.0.1\nthreads 1\ndir d\naof yes\naof-preamble yes\n\
            aof-rewrite-percentage 1\naof-rewrite-min-size 1\ndatabases 1\nmaxmemory 1\n\
            loglevel info\nio-model tokio\nrequirepass p\naclfile f\nslowlog-log-slower-than 1\n\
            slowlog-max-len 1\nslowlog-entry-max-argc 1\nslowlog-entry-max-string-len 1\n\
            cluster-enabled yes\ncluster-node-timeout 1\ncluster-announce-ip a\n\
            cluster-announce-hostname h\ncluster-preferred-endpoint-type ip\n\
            cluster-announce-port 1\ncluster-announce-client-port 1\n\
            cluster-announce-bus-port 1\n\
            cluster-bus-port-protected-mode no\ncluster-bus-secret s\n\
            cluster-config-file f\n\
            cluster-require-full-coverage no\ncluster-replica-validity-factor 1\n\
            cluster-slot-migration-handoff-max-lag-bytes 1\n\
            cluster-slot-migration-write-pause-timeout 1\nrepl-replica-max-backlog-bytes 1\n\
            repl-replica-sync-max-backlog-bytes 1\n\
            masterauth a\nmasteruser u\nrepl-timeout 1\nshutdown-timeout 1\n\
            repl-ping-replica-period 1\n\
            min-replicas-to-write 1\nmin-replicas-max-lag 1\n\
            repl-backlog-size 1mb\nrepl-backlog-ttl 1\nrepl-diskless-load swapdb\n\
            hll-write-format redis\nhll-sparse-max-bytes 1\n\
            replica-full-sync-guard off\nreplica-full-sync-guard-ratio 1\n\
            replica-announced-port 1\nreplica-announce-ip a\nreplica-priority 1\n\
            replica-announced no\nreplicaof h 1\nstream-idmp-duration 1\n\
            stream-idmp-maxsize 1\nbackupdirname b\nbackup-sealed-ttl 1\npreload-file f\n\
            tls-port 1\ntls-cert-file f\ntls-key-file f\ntls-ca-cert-file f\n\
            tls-cluster no\ntls-replication no\ntls-client-cert-file f\ntls-client-key-file f\n\
            tls-auth-clients optional\n\
            notify-keyspace-events KEA\n";
        let asked = std::cell::Cell::new(0);
        Config::default()
            .apply_config_text(everything, &|id| {
                assert!(known.iter().any(|k| k == id), "no option named {id}");
                asked.set(asked.get() + 1);
                false
            })
            .unwrap();
        assert_eq!(asked.get(), everything.lines().count());
    }

    /// A server that read its config file only because it is the default
    /// path warns at startup and refuses `CONFIG REWRITE`, leaving the file
    /// as it was: on a packaged host that file is the packaged server's
    /// (#475). Named with `--configfile`, the same file is rewritten.
    #[test]
    fn config_file_found_by_default_is_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kividb.conf");
        let original = "port 7001\n";
        std::fs::write(&path, original).unwrap();
        let start = |named: bool| {
            let mut config = Config {
                configfile: path.to_string_lossy().into_owned(),
                ..Config::default()
            };
            let warnings = config
                .apply_config_file(&|option| named && option == "configfile")
                .unwrap();
            (config, warnings)
        };

        let (config, warnings) = start(false);
        assert!(config.configfile_loaded);
        assert!(!config.configfile_named);
        assert_eq!(config.port, 7001);
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("default path") && w.contains("--configfile")),
            "{warnings:?}"
        );
        let refused = Config {
            port: 7002,
            ..config
        }
        .rewrite_to_disk();
        assert!(
            matches!(&refused, Err(RewriteError::DefaultConfigFile(p)) if *p == path.to_string_lossy()),
            "rewrite of a default-path config file was not refused"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

        let (config, warnings) = start(true);
        assert!(config.configfile_named);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            Config {
                port: 7002,
                worker_cpu_affinity: crate::cpus::WorkerCpuAffinity::Auto,
                ..config
            }
            .rewrite_to_disk()
            .is_ok()
        );
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("port 7002\n"), "{written}");
        // CONFIG REWRITE dropped this setting once: a restart came back
        // unpinned.
        assert!(written.contains("worker-cpu-affinity auto\n"), "{written}");
    }

    /// CONFIG REWRITE left out `dir`, `io-model`, `replica-announced-port`,
    /// `preload-file` and every TLS setting. Sentinel follows its
    /// `REPLICAOF` with CONFIG REWRITE, so after a failover a node restarted
    /// from its file opened the directory it was started from, without its
    /// data, and served without TLS. Each is read back as it was.
    #[test]
    fn config_rewrite_keeps_dir_tls_and_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("kividb.conf");
        std::fs::write(&path, "port 7001\n").unwrap();
        let config = Config {
            configfile: path.to_string_lossy().into_owned(),
            configfile_loaded: true,
            configfile_named: true,
            dir: tmp.path().join("data dir").to_string_lossy().into_owned(),
            io_model: IoModel::Tokio,
            replica_announced_port: 7100,
            replica_announce_ip: "10.9.8.7".into(),
            preload_file: "/backups/seed.kdb".into(),
            tls_port: 6390,
            tls_cert_file: "/etc/kividb/server.crt".into(),
            tls_key_file: "/etc/kividb/server.key".into(),
            tls_ca_cert_file: "/etc/kividb/ca.crt".into(),
            tls_client_cert_file: "/etc/kividb/client.crt".into(),
            tls_client_key_file: "/etc/kividb/client.key".into(),
            tls_auth_clients: "optional".into(),
            tls_auth_clients_allowed_names: "app.example.com *.svc.local".into(),
            tls_cluster: true,
            tls_replication: true,
            ..Config::default()
        };
        assert!(config.rewrite_to_disk().is_ok());
        let written = std::fs::read_to_string(&path).unwrap();
        let (back, warnings) = load(&written).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.dir, config.dir, "{written}");
        assert_eq!(back.io_model, IoModel::Tokio, "{written}");
        assert_eq!(back.replica_announced_port, 7100, "{written}");
        assert_eq!(back.replica_announce_ip, "10.9.8.7", "{written}");
        assert_eq!(back.preload_file, config.preload_file, "{written}");
        assert_eq!(back.tls_port, 6390, "{written}");
        assert_eq!(back.tls_cert_file, config.tls_cert_file, "{written}");
        assert_eq!(back.tls_key_file, config.tls_key_file, "{written}");
        assert_eq!(back.tls_ca_cert_file, config.tls_ca_cert_file, "{written}");
        assert_eq!(back.tls_client_cert_file, config.tls_client_cert_file);
        assert_eq!(back.tls_client_key_file, config.tls_client_key_file);
        assert_eq!(back.tls_auth_clients, "optional", "{written}");
        assert_eq!(
            back.tls_auth_clients_allowed_names, config.tls_auth_clients_allowed_names,
            "{written}"
        );
        assert!(back.tls_cluster && back.tls_replication, "{written}");

        // Left at their defaults, none of them is written: a build without
        // TLS reads the file back.
        let config = Config {
            configfile: config.configfile.clone(),
            configfile_loaded: true,
            configfile_named: true,
            ..Config::default()
        };
        assert!(config.dir.is_empty());
        assert!(config.rewrite_to_disk().is_ok());
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("tls-"), "{written}");
        assert!(!written.contains("\ndir "), "{written}");
        assert!(!written.contains("preload-file"), "{written}");
        assert!(!written.contains("replica-announced-port"), "{written}");
        assert!(!written.contains("replica-announce-ip"), "{written}");
    }
}

#[cfg(test)]
mod validate_tests {
    use super::Config;

    fn cfg() -> Config {
        Config::default()
    }

    /// Rebuilt nodes serving plaintext:
    /// a build with no TLS in it accepted `--tls-port` and silently served
    /// plaintext. It must refuse instead.
    #[test]
    fn tls_port_on_a_build_without_tls_is_fatal() {
        let c = Config {
            tls_port: 6380,
            tls_cert_file: "cert.pem".into(),
            tls_key_file: "key.pem".into(),
            ..cfg()
        };
        let err = c.validate(false).unwrap_err();
        assert!(err.contains("built without TLS support"), "{err}");
        // The same configuration is fine on a build that has TLS.
        assert!(c.validate(true).is_ok());
    }

    #[test]
    fn invalid_tls_auth_clients_is_fatal() {
        let c = Config {
            tls_auth_clients: "maybe".into(),
            ..cfg()
        };
        let err = c.validate(true).unwrap_err();
        assert!(err.contains("tls-auth-clients"), "{err}");
    }

    #[test]
    fn tls_cert_without_port_only_warns_on_a_build_without_tls() {
        let c = Config {
            tls_cert_file: "cert.pem".into(),
            ..cfg()
        };
        let warnings = c.validate(false).unwrap();
        assert!(warnings.iter().any(|w| w.contains("without TLS support")));
    }

    #[test]
    fn tls_port_without_cert_is_fatal_on_a_tls_build() {
        let c = Config {
            tls_port: 6380,
            ..cfg()
        };
        assert!(c.validate(true).is_err());
    }

    /// Port 0 is no plaintext port: only with a TLS port, and in a cluster
    /// only with `tls-cluster`, whose bus is then 10000 above the TLS port.
    #[test]
    fn port_0_needs_a_tls_port() {
        let plain_off = Config { port: 0, ..cfg() };
        let err = plain_off.validate(true).unwrap_err();
        assert!(err.contains("port 0"), "{err}");
        assert!(plain_off.validate(false).is_err());

        let tls_only = Config {
            port: 0,
            tls_port: 6381,
            tls_cert_file: "cert.pem".into(),
            tls_key_file: "key.pem".into(),
            ..cfg()
        };
        assert!(tls_only.validate(true).is_ok());
        assert_eq!(tls_only.client_port(), 6381);
        assert_eq!(tls_only.cluster_bus_port(), 16381);

        let cluster = Config {
            cluster_enabled: true,
            ..tls_only.clone()
        };
        let err = cluster.validate(true).unwrap_err();
        assert!(err.contains("tls-cluster"), "{err}");
        let tls_cluster = Config {
            tls_cluster: true,
            tls_ca_cert_file: "ca.pem".into(),
            ..cluster
        };
        assert!(tls_cluster.validate(true).is_ok());
    }

    /// `*` is one label, case does not matter, and what is not a name is
    /// refused.
    #[test]
    fn allowed_names_match_one_label_for_a_star() {
        use super::{allowed_name_matches, allowed_names};
        let names = allowed_names("*.DB1.nodes.kividb.internal, admin.example ").unwrap();
        assert_eq!(names, ["*.db1.nodes.kividb.internal", "admin.example"]);
        let ok = |name: &str| names.iter().any(|p| allowed_name_matches(p, name));
        assert!(ok("node-0.db1.nodes.kividb.internal"));
        assert!(ok("Node-1.DB1.Nodes.Kividb.Internal."));
        assert!(ok("ADMIN.example"));
        assert!(!ok("db1.nodes.kividb.internal"));
        assert!(!ok("a.b.db1.nodes.kividb.internal"));
        assert!(!ok("x.db2.nodes.kividb.internal"));
        assert!(!ok("x.xdb1.nodes.kividb.internal"));
        assert!(!ok("other.admin.example"));
        for bad in ["*", "a.*.b", "*.*.b", "a*.b", "a..b", "*.", "a b/c"] {
            assert!(allowed_names(bad).is_err(), "{bad} was taken");
        }
        assert_eq!(allowed_names(" , ").unwrap(), Vec::<String>::new());
        let c = Config {
            tls_auth_clients_allowed_names: "a.*".into(),
            ..cfg()
        };
        assert!(c.validate(true).is_err());
    }

    #[test]
    fn default_config_is_valid_and_quiet() {
        assert_eq!(cfg().validate(false).unwrap(), Vec::<String>::new());
        assert_eq!(cfg().validate(true).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn full_sync_guard_value_is_checked() {
        for ok in ["off", "empty", "shrink"] {
            let c = Config {
                replica_full_sync_guard: ok.into(),
                ..cfg()
            };
            assert!(c.validate(true).is_ok(), "{ok} must be accepted");
        }
        let c = Config {
            replica_full_sync_guard: "sometimes".into(),
            ..cfg()
        };
        assert!(c.validate(true).is_err());
    }

    #[test]
    fn cluster_mode_warns_about_the_open_bus_and_can_refuse() {
        let c = Config {
            cluster_enabled: true,
            ..cfg()
        };
        let warnings = c.validate(true).unwrap();
        assert!(warnings.iter().any(|w| w.contains("not authenticated")));

        let c = Config {
            cluster_enabled: true,
            cluster_bus_port_protected_mode: true,
            ..cfg()
        };
        assert!(c.validate(true).is_err());
    }

    #[test]
    fn replicaof_is_rejected_in_cluster_mode() {
        let c = Config {
            cluster_enabled: true,
            replicaof: Some(vec!["127.0.0.1".into(), "6379".into()]),
            ..cfg()
        };
        assert!(c.validate(true).unwrap_err().contains("CLUSTER REPLICATE"));
    }
}

#[cfg(test)]
mod client_ip_tests {
    use super::*;

    #[test]
    fn client_addresses_are_checked_by_family() {
        assert_eq!(client_ip_error("", false), None);
        assert_eq!(client_ip_error("", true), None);
        assert_eq!(client_ip_error("10.0.0.1", false), None);
        assert_eq!(client_ip_error("2001:db8::7", true), None);
        assert_eq!(
            client_ip_error("2001:db8::7", false),
            Some("Invalid IPv4 address")
        );
        assert_eq!(
            client_ip_error("10.0.0.1", true),
            Some("Invalid IPv6 address")
        );
        assert_eq!(
            client_ip_error("a.example", false),
            Some("Invalid IPv4 address")
        );
        let mut c = Config::default();
        assert!(
            c.apply_config_text("cluster-announce-client-ipv4 10.0.0.1\n", &|_| false)
                .is_ok()
        );
        assert_eq!(c.cluster_announce_client_ipv4, "10.0.0.1");
        let e = c
            .apply_config_text("cluster-announce-client-ipv6 10.0.0.1\n", &|_| false)
            .unwrap_err();
        assert!(e.contains("Invalid IPv6 address"), "{e}");
    }

    #[test]
    fn an_ipv6_bind_address_is_bracketed() {
        assert_eq!(host_port("127.0.0.1", 6379), "127.0.0.1:6379");
        assert_eq!(host_port("::", 6379), "[::]:6379");
        assert_eq!(host_port("::1", 6379), "[::1]:6379");
        assert_eq!(host_port("[::1]", 6379), "[::1]:6379");
        assert!(
            host_port("::", 6379)
                .parse::<std::net::SocketAddr>()
                .is_ok()
        );
    }
}
