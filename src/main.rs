#![cfg_attr(test, allow(clippy::disallowed_methods))]
use crate::replication::{ReplState, start_hub};

use config::Config;
use parking_lot::RwLock;
#[allow(unused_imports)]
use std::net::SocketAddr;
use std::{sync::Arc, time::Instant};
#[allow(unused_imports)]
use tokio::net::TcpListener;

// First, so its logging macros are in scope in every module after it.
#[macro_use]
pub mod loglevel;
mod acl;
mod aof;
pub mod big_argument;
pub mod big_reply;
mod cli_directives;
pub mod client_registry;
pub mod cluster;
pub mod cmdstats;
// The large form of hashes and sets (#764); nothing uses it yet.
#[cfg(target_pointer_width = "64")]
mod collection_table;
pub mod command_gate;
mod commands;
mod compaction;
mod config;
mod counted_btree;
mod cpus;
mod deferred;
mod element;
pub mod eviction;
pub mod expiry;
pub mod field_expiry;
mod geohash;
mod give_back;
mod hash_fields;
mod json_tree;
pub mod key_bytes;
pub mod key_moves;
pub mod keyspace_events;
pub mod keyspec;
pub mod latency;
pub mod lazyfree;
mod list_values;
pub mod listen;
#[cfg(feature = "lua")]
mod lua_vm_blocking;
mod member_set;
pub mod memory_use;
pub mod monitor;
pub mod node_tls;
pub mod output_limits;
mod packed_hash;
mod packed_list;
mod packed_set;
mod packed_zset;
pub mod pause;
mod ping;
pub mod protected_mode;
mod pubsub;
pub mod redis_settings;
pub mod replication;
mod resize_background;
mod resp;
mod script_clock;
#[cfg(all(feature = "lua", target_os = "linux"))]
mod script_home;
mod server;
mod shared_bytes;
pub mod shutdown;
mod sketch;
pub mod slowlog;
mod snapshot;
mod sorted_set;
mod stats;
mod store;
pub mod tag_locks;
#[cfg(test)]
mod test_hooks;
#[allow(dead_code, unused_imports)] // The engine's side of it is being built.
mod tier;
pub mod tracking;
pub mod types;
mod update_check;
mod value_slab;
mod vector;
pub mod wait_table;
pub mod watch;
pub mod write_gate;
pub mod write_order;
mod zset_table;

#[cfg(feature = "tls")]
mod tls;

pub use crate::loglevel::{LOG_LEVEL, log};
use crate::shutdown::{SHUTDOWN_MODE, SHUTDOWN_PENDING, mode};
use std::sync::atomic::Ordering::Relaxed;

#[cfg(target_os = "linux")]
mod server_uring;
#[cfg(target_os = "linux")]
use config::IoModel;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, Ordering};

/// Counts what it allocates: `maxmemory` is measured against that. See
/// `memory_use`.
#[global_allocator]
static ALLOCATOR: memory_use::Counting = memory_use::Counting;

pub static RUNTIME_MAXMEMORY: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn print_banner(threads: usize, config: &Arc<Config>) {
    let version = env!("CARGO_PKG_VERSION");

    // get system info
    let cpus = cpus::detect();
    let available = cpus::available(&cpus);

    let mem_gb = {
        // read from /proc/meminfo on linux, fallback on mac
        #[cfg(target_os = "linux")]
        {
            std::fs::read_to_string("/proc/meminfo")
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find(|l| l.starts_with("MemTotal"))
                        .and_then(|l| l.split_whitespace().nth(1))
                        .and_then(|n| n.parse::<u64>().ok())
                })
                .map(|kb| kb / 1024 / 1024)
                .unwrap_or(0)
        }
        #[cfg(not(target_os = "linux"))]
        {
            0u64
        }
    };

    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let bind = &config.bind;
    let port = config.port;
    let databases = config.databases;

    let aof_status = if config.aof { "enabled" } else { "disabled" };

    println!(
        r#"                                                                                     
                                                                                                    
                                                   :::.                                     
                                .:-==-:.       :#%@%%%@%%=                                  
                          -*@@%%%######%%%%%=:%%+:::::::=%%:                                
                      :*%%#+-::::::::::::::=*%#:::::::::::#%.                               
                    +%%*::::::::::::::::::::::::::::%@%-::+%#.                              
                  =%%=::::::::::::::::::::::::::::::=#+:::*%@@@#.                           
                .%%+:::::::::::::::::::::::::::::::::::::+%@@@@@@%+.                  ██╗  ██╗ ██╗           ██╗ ███████╗  ███████╗ 
               -%%-::::::::::::::::::::::::::::::::::::*%%*+#%@@@@@%#:                ██║ ██╔╝ ╚═╝           ╚═╝ ╚██╔══██╗ ╚██╔══██╗
              .%%:::::::::::::::::::::::::::::::::%@@%%*.        =#%@@%-              █████╔╝  ██╗ ██╗   ██╗ ██╗  ██║  ██║  ██████╔╝
              +@=::::::::::::::::::::::::::::::::+@#.               .=%@%-            ██╔═██╗  ██║ ╚██╗ ██╔╝ ██║  ██║  ██║  ██╔══██╗
              %#::::::::::::::::::::::::::::::::+%%:                    =%%:          ██║ ╚██╗ ██║  ╚████╔╝  ██║ ███████╔╝ ███████╔╝
              @#:::::::::::::::::::::::::::::::*@%=                       .#+         ╚═╝  ╚═╝ ╚═╝   ╚═══╝   ╚═╝ ╚══════╝  ╚══════╝ 
              %%:::::::::::::::::::::::::::::+%@%-                          .               
              =@*::::::::::::::::::::::::::*%@@*                                            
               *@*::::=+:::::::::::::::-*%@@%%:                                             
                *@#-:##::::::::::-=+*%@@@@%*.                                               
                 :#@%@*::::::*%@@@%%@@@%*:                                                  
                   .*%%=:::*%%%%%%%@@%+                                                     
                     .#@@@%*-   .#%@*.                                                      
                      .#@*        :%@%:                                                     
                        %@*         =%@#                                                    
                         #@#          +%%+                                                  
                          *%%+:...     .*@%*:....                                           
                       *%%%%%%%@%%%%+ %%%%%%%@@%%%%-                                        
                               .+-            :+.                                           
                                                                                                    
    "#
    );

    println!("  KiviDB v{version} - A fast Redis®-compatible store written in Rust");
    println!("  https://kividb.io");
    println!();
    println!("  Licensed under the GNU Affero General Public License, version 3 (AGPLv3)");
    println!();
    println!("  * Version        : {version}");
    let mode = if config.cluster_enabled {
        "cluster"
    } else {
        "standalone"
    };
    println!("  * Mode           : {mode}");
    println!("  * OS             : {os} {arch}");
    if mem_gb > 0 {
        println!("  * Memory         : {mem_gb}GiB available");
    }
    if available.cpus == cpus.online {
        println!("  * CPUs           : {} online", cpus.online);
    } else {
        println!(
            "  * CPUs           : {} online, {} available ({})",
            cpus.online, available.cpus, available.reason
        );
    }
    if port == 0 {
        println!("  * Listening on   : no plaintext port (port 0): TLS only");
    } else {
        println!("  * Listening on   : {bind}:{port}");
    }

    #[cfg(feature = "tls")]
    if config.tls_enabled() {
        println!("  * TLS port       : {}:{}", config.bind, config.tls_port);
    }

    // Cluster-specific lines, only when enabled
    if config.cluster_enabled {
        let bus_port = config.cluster_bus_port();
        println!("  * Cluster bus    : {bind}:{bus_port}");
        println!("  * Node timeout   : {}ms", config.cluster_node_timeout);
        // The node ID isn't known here — it's generated/loaded inside
        // ClusterState::from_disk_or_fresh, which happens AFTER the banner.
        // We could either call it before banner, or print a placeholder
        // and log the actual ID elsewhere. The cleanest approach is to
        // print "Node ID: (pending init)" and rely on a separate log line
        // emitted after ClusterState construction.
        println!("  * Node ID        : (printed after cluster init)");
    }

    println!(
        "  * Worker threads : {threads} ({})",
        config.threads_reason()
    );
    println!("  * AOF            : {aof_status}");
    // Name the source recovery will actually use. This line used to read
    // "KDB snapshot (SAVE / BGSAVE)" unconditionally, which was true even with
    // --aof: the AOF was written but never read back, so an operator who
    // enabled it and mounted a volume still lost everything since the last
    // snapshot on a crash.
    println!(
        "  * Persistence    : {}",
        if config.aof {
            "AOF (recovered on start) + KDB snapshot (SAVE / BGSAVE)"
        } else {
            "KDB snapshot (SAVE / BGSAVE)"
        }
    );
    println!("  * Databases      : {databases}");
    println!(
        "  * ACL file       : {}",
        if config.aclfile.is_empty() {
            "none".into()
        } else {
            config.aclfile.clone()
        }
    );
    println!();
}

#[cfg(target_os = "linux")]
fn is_uring_available() -> bool {
    use std::os::unix::io::RawFd;

    #[repr(C)]
    struct IoUringParams {
        sq_entries: u32,
        cq_entries: u32,
        flags: u32,
        sq_thread_cpu: u32,
        sq_thread_idle: u32,
        features: u32,
        wq_fd: u32,
        resv: [u32; 3],
        sq_off: [u8; 40],
        cq_off: [u8; 40],
    }

    let mut params = IoUringParams {
        sq_entries: 0,
        cq_entries: 0,
        flags: 0,
        sq_thread_cpu: 0,
        sq_thread_idle: 0,
        features: 0,
        wq_fd: 0,
        resv: [0; 3],
        sq_off: [0; 40],
        cq_off: [0; 40],
    };

    let ret = unsafe {
        libc::syscall(
            libc::SYS_io_uring_setup,
            1u32,
            &mut params as *mut IoUringParams,
        )
    };

    if ret < 0 {
        return false;
    }

    unsafe { libc::close(ret as RawFd) };
    true
}

// Entry point
fn main() {
    // `kividb kdb-decompress <in> <out>` and `kividb kdb-compress <in> <out>`
    // (#879): tools, not a server. For images with no shell, as `--ping` is.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = snapshot::blocks::subcommand(&args) {
        std::process::exit(code);
    }
    // An error that ends the server is logged like any other line, rather
    // than printed as a Rust `Debug` dump.
    if let Err(e) = run() {
        log_fatal!("{e}");
        std::process::exit(1);
    }
}

/// Exit on a command line clap refused, as clap does (usage, exit 2), except
/// under `--ping`: Docker reserves a health check's exit code 2, so the
/// check fails with 1 like any other failure. `--help` and `--version` are
/// left to clap.
fn bad_arguments(e: clap::Error) -> ! {
    use clap::error::ErrorKind;
    let shown = matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion);
    if !shown && std::env::args_os().any(|a| a == "--ping") {
        let _ = e.print();
        std::process::exit(1);
    }
    e.exit()
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Parsed by hand rather than with `Config::parse()`, to keep the matches:
    // the config file must not override an option given on the command line,
    // and only the matches know which those are.
    //
    // The flags KiviDB has go to clap; every other `--<directive> <values>`
    // is held back and applied after the config file, as `redis-server` does
    // (#390). See `src/cli_directives.rs`.
    let command = <Config as clap::CommandFactory>::command();
    let split =
        cli_directives::split(&command, std::env::args_os().collect()).unwrap_or_else(|e| {
            // As for clap's refusals: a health check fails with 1, not 2.
            if std::env::args_os().any(|a| a == "--ping") {
                eprintln!("kividb --ping: {e}");
            } else {
                log_fatal!("Bad command line: {e}");
            }
            std::process::exit(1)
        });
    let matches = command
        .clone()
        .try_get_matches_from(split.native.iter())
        .unwrap_or_else(|e| bad_arguments(e));
    let mut cfg = <Config as clap::FromArgMatches>::from_arg_matches(&matches)
        .unwrap_or_else(|e| bad_arguments(e));
    let from_cli =
        |option: &str| matches.value_source(option) == Some(clap::parser::ValueSource::CommandLine);
    cfg.bind_explicit =
        matches.value_source("bind") == Some(clap::parser::ValueSource::CommandLine);
    // Config file, then the text on standard input (`-`, as in Redis; not for
    // a health check, which must not wait for it), then the directives of the
    // command line: each over the one before, and none over a flag.
    let mut config_file = cfg.apply_config_file(&from_cli);
    if let Ok(warnings) = &mut config_file
        && split.stdin
        && !cfg.ping
    {
        let mut text = String::new();
        let read = std::io::Read::read_to_string(&mut std::io::stdin(), &mut text);
        let applied = read
            .map_err(|e| format!("can't read the config from standard input: {e}"))
            .and_then(|_| {
                cfg.apply_config_text(&text, &from_cli)
                    .map_err(|e| format!("standard input: {e}"))
            });
        match applied {
            Ok(more) => warnings.extend(more.into_iter().map(|w| format!("standard input: {w}"))),
            Err(e) => config_file = Err(e),
        }
    }
    if let Ok(warnings) = &mut config_file {
        match cli_directives::apply(&mut cfg, &command, &split.directives, &from_cli) {
            Ok(more) => warnings.extend(more),
            Err(e) => config_file = Err(e),
        }
    }
    // `--ping` is a client: it needs the ports, TLS files and password the
    // command line and config file give, and nothing a server does after
    // this. It prints no warnings about the file: health checks run every few
    // seconds, and the server has already logged them.
    if cfg.ping {
        if let Err(e) = config_file {
            eprintln!("kividb --ping: {e}");
            std::process::exit(1);
        }
        std::process::exit(ping::run(&cfg));
    }
    match config_file {
        Ok(warnings) => {
            for w in warnings {
                log_warn!("{w}");
            }
        }
        Err(e) => {
            log_fatal!("Bad directive or wrong number of arguments — {e}");
            std::process::exit(1);
        }
    }
    // `dir`: everything on disk is relative to it. The config file's own path
    // is pinned down first, so CONFIG REWRITE still finds it.
    if !cfg.dir.is_empty() {
        if let Ok(absolute) = std::path::absolute(&cfg.configfile) {
            cfg.configfile = absolute.to_string_lossy().into_owned();
        }
        if let Err(e) = std::env::set_current_dir(&cfg.dir) {
            log_fatal!("Can't chdir to '{}': {e}", cfg.dir);
            std::process::exit(1);
        }
    }
    // Refuse a configuration that would start something other than what was
    // asked for — most importantly `--tls-port` on a build with no TLS in it,
    // which used to come up serving plaintext without a word in the log.
    match cfg.validate(cfg!(feature = "tls")) {
        Ok(warnings) => {
            for w in warnings {
                log_warn!("{w}");
            }
        }
        Err(e) => {
            log_fatal!("{e}");
            std::process::exit(1);
        }
    }
    // Before the threads that serve start: none of their memory is faulted
    // in as huge pages.
    let thp = crate::memory_use::disable_thp(cfg.disable_thp);
    #[cfg(target_os = "linux")]
    log_info!("{}", thp.reason());
    #[cfg(not(target_os = "linux"))]
    let _ = thp;
    if let Err(e) = crate::node_tls::init(&cfg) {
        log_fatal!("TLS between nodes: {e}");
        std::process::exit(1);
    }
    crate::protected_mode::set(cfg.protected_mode);
    crate::protected_mode::set_bind_explicit(cfg.bind_explicit);
    // `appendfsync`, from the command line or the file (#513). The file's
    // `no` has been warned about as it was read; the command line's is here.
    if from_cli("appendfsync") && cfg.appendfsync.eq_ignore_ascii_case("no") {
        log_warn!(
            "'--appendfsync no' syncs the append-only file once a second, as 'everysec' does"
        );
    }
    let _ = crate::commands::server::config_set_global("appendfsync", &cfg.appendfsync);
    crate::commands::search::set_resp3_reply(&cfg.search_resp3_reply);
    let threads = cfg.resolve_threads();
    #[cfg(feature = "lua")]
    crate::lua_vm_blocking::workers_are(threads);
    crate::vector::backlog::configure(cfg.search_index_threads);
    let config = Arc::new(cfg);
    RUNTIME_MAXMEMORY.store(config.maxmemory, std::sync::atomic::Ordering::Relaxed);
    // Without Lua there are no scripts to run beside each other, and the
    // commands are spared looking for a tag to wait on.
    tag_locks::set_mode(if cfg!(feature = "lua") {
        config.lua_parallel_scripts
    } else {
        config::ParallelScripts::No
    });
    tag_locks::set_connections_move(config.lua_connection_affinity);
    vector::flat_int8::set_enabled(config.search_flat_int8);
    eviction::configure(&config);
    compaction::configure(&config);
    give_back::set_enabled(config.allocator_give_back);
    snapshot::SNAPSHOT_DATABASES.store(config.databases, std::sync::atomic::Ordering::Relaxed);
    snapshot::SNAPSHOT_CLUSTER.store(config.cluster_enabled, std::sync::atomic::Ordering::Relaxed);
    keyspace_events::set_classes(keyspace_events::parse_ks_flags(
        &config.notify_keyspace_events,
    ));
    let started_at = Instant::now();
    if let Some(l) = log::parse_level(&config.loglevel) {
        LOG_LEVEL.store(l, std::sync::atomic::Ordering::Relaxed);
    }
    loglevel::set_json(config.log_format == "json");
    if let Err(e) = loglevel::set_logfile(&config.logfile) {
        log_fatal!(
            "Can't open the log file '{}': {e}. Check that its directory exists and is \
             writable by this user, or leave logfile unset to log to standard error",
            config.logfile
        );
        std::process::exit(1);
    }

    // Whether a newer release is out on GitHub: the first thing printed.
    // Waits for the reply at most 1.5 s; a later one is dropped. See
    // src/update_check.rs.
    if let Some(pending) = update_check::start(&config) {
        update_check::show(pending);
    }

    print_banner(threads, &config);
    log_info!(
        "KiviDB {} starting: pid {}, {} build, config file {}",
        env!("CARGO_PKG_VERSION"),
        std::process::id(),
        update_check::variant(),
        if config.configfile_loaded {
            format!("'{}'", config.configfile)
        } else {
            "none".to_string()
        }
    );
    // One engine to a data directory, before anything in it is read.
    if lock_data_dir() {
        // Before this process saves anything: the saves that left a dump
        // there were another process's.
        aof::remove_cut_short_dumps();
    }
    vector::beside::configure(threads);
    // io_uring's workers hold open files of their own, kept from clients.
    #[cfg(target_os = "linux")]
    let uring = match config.io_model {
        IoModel::Uring => true,
        IoModel::Tokio => false,
        IoModel::Auto => is_uring_available(),
    };
    #[cfg(not(target_os = "linux"))]
    let uring = false;
    if let Err(e) = crate::client_registry::fit_max_clients(if uring { threads } else { 0 }) {
        log_fatal!("{e}");
        std::process::exit(1);
    }

    // `backupdirname` is relative to `dir`, which is now the working
    // directory.
    commands::backup::recover(&config);
    // `LASTSAVE` until the first save: the start, as in Redis (#149).
    stats::record_save();
    crate::commands::memory::note_startup();

    #[cfg(target_os = "linux")]
    match config.io_model {
        IoModel::Uring => {
            log_info!("I/O model      : io_uring (forced)");
            run_uring(config, started_at)?;
        }
        IoModel::Tokio => {
            log_info!("I/O model      : tokio (forced)");
            run_tokio(config, started_at)?;
        }
        IoModel::Auto => {
            if uring {
                log_info!("I/O model      : io_uring");
                run_uring(config, started_at)?;
            } else {
                log_info!("I/O model      : tokio (io_uring unavailable)");
                run_tokio(config, started_at)?;
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        log_info!("I/O model      : tokio");
        run_tokio(Arc::clone(&config), started_at)?;
    }

    Ok(())
}

/// The file in the data directory that a running engine holds locked.
const DATA_DIR_LOCK: &str = "kividb.lock";

/// Take the data directory — the working directory by now — for this
/// process, waiting while another process has it.
///
/// Two engines in one directory read and write the same files. A second one
/// started while the first was stopping, as a replacement container can be
/// on the same volume, loaded the dump the first was about to replace, then
/// carried on the first one's replication stream from where that stopped,
/// and its replicas dropped their data for the older copy (#303). The lock
/// is an exclusive `flock` (`LockFileEx` on Windows) held until the process
/// exits, when the system releases it however the process ends. The other
/// process is usually on its way out, so this waits for it rather than
/// giving up. Whether the lock is held: a start that could not take it goes
/// on without it.
fn lock_data_dir() -> bool {
    static HELD: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();
    let file = match std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(DATA_DIR_LOCK)
    {
        Ok(file) => file,
        Err(e) => {
            log_warn!(
                "Can't open {DATA_DIR_LOCK} in the data directory ({e}): starting without the \
                 lock that keeps a second process out of it"
            );
            return false;
        }
    };
    let waiting_since = Instant::now();
    let mut told: Option<Instant> = None;
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) => {
                if told.is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(5)) {
                    let dir = std::env::current_dir()
                        .map(|dir| dir.display().to_string())
                        .unwrap_or_else(|_| ".".into());
                    log_warn!(
                        "The data directory {dir} is in use by another process (it holds \
                         {DATA_DIR_LOCK}): waiting for it to be free ({}s so far)",
                        waiting_since.elapsed().as_secs()
                    );
                    told = Some(Instant::now());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                log_warn!(
                    "Can't lock {DATA_DIR_LOCK} ({e}): starting without the lock that keeps a \
                     second process out of the data directory"
                );
                return false;
            }
        }
    }
    if told.is_some() {
        log_info!(
            "The data directory is free after {:.1}s: starting",
            waiting_since.elapsed().as_secs_f64()
        );
    }
    let _ = HELD.set(file);
    true
}

/// Walk keys to populate TEXT / inverted / FLAT data and HNSW graphs. A graph
/// restored from the snapshot is kept and brought up to date with the keys,
/// which an AOF delta may have changed since (see
/// [`vector::backfill_from_db_progress`] `keep_loaded_hnsw`).
///
/// Caller must set [`vector::SNAPSHOT_INDEX_REBUILD`] true before clients are
/// accepted; the background thread clears it when this returns.
fn backfill_snapshot_search_indexes(
    store: &store::Store,
    index_store: &vector::IndexStore,
    names: &[String],
) {
    let mut n = 0usize;
    for name in names {
        let def_for_fill = {
            let idx = index_store.read();
            match idx.get(name) {
                Some(d) => d.clone(),
                None => {
                    log_warn!("Index `{name}` missing after registration — skipping backfill");
                    continue;
                }
            }
        };
        let db_i = def_for_fill.db_index.min(store.len().saturating_sub(1));
        vector::backfill_from_db_progress(&store[db_i], &def_for_fill, true, true);
        n += 1;
    }
    if n > 0 {
        log_info!("Snapshot index merge pass finished for {n} index(es)");
    }
}

fn spawn_snapshot_index_backfill_thread(
    store: store::Store,
    index_store: vector::IndexStore,
    index_names: Vec<String>,
) {
    crate::cpus::spawn(move || {
        backfill_snapshot_search_indexes(&store, &index_store, &index_names);
        vector::SNAPSHOT_INDEX_REBUILD.store(false, std::sync::atomic::Ordering::Release);
        log_info!("Search index startup complete — full command set is available");
    });
}

/// Load (or create) this node's cluster state, exiting if the cluster config
/// file exists but cannot be used. See `ClusterState::from_config`.
fn load_cluster_state(config: &Config) -> cluster::ClusterState {
    match cluster::ClusterState::from_config(config) {
        Ok(state) => state,
        Err(e) => {
            log_fatal!("{e}");
            std::process::exit(1);
        }
    }
}

/// Start following a master if this node is configured to: `--replicaof`
/// in standalone mode, or the replica role recorded in `nodes.conf` in cluster
/// mode.
///
/// The cluster case used to be handled inline on each startup path, and both
/// copies were wrong. The io_uring one called `tokio::spawn` from a thread with
/// no runtime, which panics, so a cluster replica could not restart on the
/// default I/O model at all. And both, on finding that the recorded master was
/// missing from the node table, returned `Ok(())` from the function that runs
/// the server — a clean exit, with a log line claiming it was "staying as
/// master temporarily".
fn start_configured_replication(
    config: &Config,
    cluster_state: &cluster::ClusterState,
    starter: &replication::replica_client::ReplicaStarter,
) {
    if let Some((host, port)) = config.replicaof_addr() {
        starter.start(host, port);
        return;
    }
    if !config.cluster_enabled {
        return;
    }
    let Some(master_id) = cluster_state.my_master_id() else {
        return;
    };
    // Still a replica as far as the cluster is concerned: mark the role so
    // this node stays read-only. The bus starts the replication client
    // (`ClusterState::reconcile_replication`) once it knows the master's
    // address, and, for this first sync after a start, once enough of the
    // masters have answered that it is not to complete a promotion, or a
    // node timeout has passed: a node restarted before its promotion was
    // saved learns from them that it is the owner, and completes the
    // promotion (`ClusterState::first_sync_may_begin`).
    log_info!(
        "Cluster: Restored replica role of master {}: replicating once the masters have \
         answered (at most one node timeout)",
        cluster::node::node_id_str(&master_id)
    );
    starter.repl_state.become_slave();
}

/// Whether this node starts as a master that links the compactions it loaded
/// as 1.1 kept them, before it serves a client: not a replica by
/// `replicaof`, nor by its cluster config, and without a saved resync point.
/// A replica takes its links from its master's stream or full sync, and
/// links what it holds itself once it is promoted. A node with a saved point
/// keeps it, to be continued by a master it is pointed at: it links once it
/// is promoted, or after its first write of its own as a master.
fn starts_as_master(
    config: &Config,
    cluster_state: &cluster::ClusterState,
    repl_state: &crate::replication::ReplState,
) -> bool {
    config.replicaof_addr().is_none()
        && cluster_state.my_master_id().is_none()
        && !repl_state
            .has_resync_point
            .load(std::sync::atomic::Ordering::Relaxed)
}

/// Give `repl_state` what links the compactions the node holds as 1.1 kept
/// them (`snapshot::link_compactions`), and on a node that starts as a
/// master (`master`) link them now, with the write stream and the AOF in
/// place and writes held. Called once, at startup, before a client is
/// served.
fn link_compactions(
    store: &store::Store,
    repl_state: &Arc<crate::replication::ReplState>,
    hub_tx: &crate::replication::HubTx,
    master: bool,
) {
    repl_state.install_compaction_linker(crate::replication::CompactionLinker::new(
        store.clone(),
        hub_tx.clone(),
        repl_state,
    ));
    if master {
        repl_state.link_compactions_now();
    }
}

fn run_tokio(config: Arc<Config>, started_at: Instant) -> Result<(), Box<dyn std::error::Error>> {
    let threads = config.resolve_threads();
    if let Some(line) = crate::cpus::not_pinned_here(config.worker_cpu_affinity, true) {
        log_info!("Worker CPUs    : {line}");
    }
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    commands::helpers::serve_in_turn(&mut runtime, threads)
        .worker_threads(threads)
        .thread_keep_alive(commands::helpers::RUNTIME_THREAD_KEEP_ALIVE)
        .enable_all()
        .build()?
        .block_on(async_main_tokio(config, started_at))
}

/// Make sure nothing else is listening on `addr`, and keep other KiviDBs off
/// it for as long as the returned claim lives (the life of the process).
///
/// Two checks, because the io_uring workers bind with SO_REUSEPORT and the
/// kernel then lets any other socket with that option share the port:
///
/// * A probe socket *without* SO_REUSEPORT. The kernel refuses its bind if
///   any socket at all holds the port, whatever options that one set.
/// * A claim that outlives the probe: an abstract Unix socket named after the
///   address. It closes the gap between the probe and the workers' binds, in
///   which two servers started at once would both pass the probe. The kernel
///   releases it when the process ends, however it ends. Where it cannot be
///   made at all, the probe alone decides.
///
/// A server that has just been killed leaves its listening sockets behind for
/// a moment: io_uring holds them until the kernel has torn its ring down,
/// which happens after the process is gone. A restart straight after a crash
/// would meet them and be refused. So while the claim is ours — no living
/// KiviDB has the port — a probe that finds the port in use is tried again
/// for a few seconds before it is believed.
#[cfg(target_os = "linux")]
fn claim_port(addr: &SocketAddr) -> std::io::Result<Option<std::os::unix::net::UnixListener>> {
    use std::os::linux::net::SocketAddrExt;
    let name = format!("kividb-listen-{addr}");
    let claim = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes())
        .and_then(|name| std::os::unix::net::UnixListener::bind_addr(&name));
    let claim = match claim {
        Ok(claim) => Some(claim),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return Err(e),
        Err(_) => None,
    };
    let patience = if claim.is_some() {
        std::time::Duration::from_secs(3)
    } else {
        std::time::Duration::ZERO
    };
    let started = Instant::now();
    loop {
        // As the workers' sockets: a port in TIME_WAIT after a restart is
        // free, and an IPv6 one takes IPv6 only.
        let probe = crate::listen::socket(*addr)?;
        match probe.bind(&(*addr).into()) {
            Ok(()) => return Ok(claim),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && started.elapsed() < patience => {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Log that clients are taken on each of `addrs`, or with port 0 that they
/// are not.
fn ready(addrs: &[SocketAddr], port: u16) {
    if port == 0 {
        log_info!("No plaintext port (port 0): accepting TLS connections only");
    } else {
        for addr in addrs {
            log_info!("Ready to accept connections on {addr}");
        }
    }
}

#[cfg(target_os = "linux")]
fn run_uring(config: Arc<Config>, started_at: Instant) -> Result<(), Box<dyn std::error::Error>> {
    stats::IO_URING.store(true, std::sync::atomic::Ordering::Relaxed);
    // Before the store holds a key: from here on a key's shard is its slot's.
    if config.cluster_enabled {
        store::shard_by_slot();
    }
    let store: store::Store = store::new_store(config.databases);
    let index_store = vector::new_index_store();
    let lastsave = Arc::new(RwLock::new(0i64));
    let aof_enabled = config.aof;
    // Initialise the runtime toggle to match the startup flag.
    crate::aof::AOF_ENABLED.store(config.aof, std::sync::atomic::Ordering::Relaxed);
    let started_at = Arc::new(started_at);
    let threads = config.resolve_threads();
    let wait_table = Arc::new(crate::wait_table::WaitTable::new());
    let dict_store = vector::new_dict_store();
    vector::register_dict_store(&index_store, &dict_store);
    let ts_index = store::new_ts_index();
    let pubsub = crate::pubsub::PubSubHub::with_limits_and_backpressure(
        &config.client_output_buffer_limit,
        config.pubsub_backpressure,
    );
    let shutdown = Arc::new(AtomicBool::new(false));
    let repl_state = Arc::new(ReplState::from_config(&config));
    let acl_store = acl::new_acl_store(&config.requirepass);
    let acl_log = acl::new_acl_log();
    acl_log.set_max_len(config.acllog_max_len);
    let slowlog = crate::slowlog::new_slowlog_from_config(&config);
    let latency = crate::latency::new_latency_tracker();
    let monitor_registry = crate::monitor::new_monitor_registry();
    let tracking_table = crate::tracking::new_tracking_table();
    let cluster_state = std::sync::Arc::new(load_cluster_state(&config));

    // HNSW compaction worker — drains background rebuild requests.
    // Single OS thread; no tokio runtime needed.
    let (compaction_tx, compaction_rx) = vector::new_compaction_channel();
    {
        let index_store_for_compaction = Arc::clone(&index_store);
        let store_for_compaction = Arc::clone(&store);
        vector::spawn_compaction_worker(
            index_store_for_compaction,
            store_for_compaction,
            compaction_rx,
        );
    }

    if !config.aclfile.is_empty() {
        match acl::load_acl_file(&config.aclfile, &acl_store, &config.requirepass) {
            Ok(_) => log_info!("ACL file loaded: {}", config.aclfile),
            Err(e) => {
                log_fatal!(
                    "Can't load the ACL file '{}': {e}. Fix the line named, or start \
                     without aclfile",
                    config.aclfile
                );
                std::process::exit(1);
            }
        }
    }
    // Never together with `aclfile` (`Config::validate`).
    if !config.users.is_empty()
        && let Err(e) = acl::load_config_users(&config.users, &acl_store, &config.requirepass)
    {
        log_fatal!("Can't load {e}");
        std::process::exit(1);
    }
    // start_hub needs a tokio runtime — give it its own single-thread runtime
    // just like the AOF writer, so it never competes with the io_uring workers.
    let hub_tx = {
        let repl_state_hub = Arc::clone(&repl_state);
        let (tx, rx) = std::sync::mpsc::sync_channel::<crate::replication::HubTx>(1);
        crate::cpus::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async move {
                    let hub_tx = start_hub(repl_state_hub);
                    tx.send(hub_tx).unwrap();
                    // Keep this runtime alive forever — the hub task lives here
                    std::future::pending::<()>().await;
                });
        });
        rx.recv().unwrap()
    };
    crate::stats::spawn_instantaneous_ops_sampler();
    // No key is swept until what it deletes can be logged: the dataset is
    // loaded and the AOF's sender installed, further down. A `DEL` sent
    // before that went nowhere, and the key came back at the next restart.
    let starting = crate::expiry::Loading::start();
    crate::commands::helpers::spawn_active_expire_task(
        Arc::clone(&store),
        Arc::clone(&index_store),
        pubsub.clone(),
        Arc::clone(&latency),
        &repl_state,
        &hub_tx,
    );
    crate::compaction::spawn(Arc::clone(&store));
    crate::give_back::start();
    if config.cluster_enabled {
        log_info!(
            "Cluster: Node ID        : {}",
            crate::cluster::node_id_str(&cluster_state.myself())
        );
        log_info!("Cluster: Bus port       : {}", config.cluster_bus_port());
    }
    let watch_registry = crate::watch::new_watch_registry();
    crate::watch::register_for(&store, &watch_registry);
    let client_registry = crate::client_registry::new_client_registry();
    crate::client_registry::start_idle_sweep(&client_registry);
    crate::tracking::register_for(&store, &tracking_table, &client_registry, &acl_store);

    log_info!("Shards per DB  : {}", store::num_shards());
    if server_uring::coop_taskrun() {
        log_info!("I/O model      : io_uring (completions taken at the worker's next system call)");
    } else {
        log_info!("I/O model      : io_uring");
    }

    // Local recovery runs on replicas too. A full resync loads into a staging
    // store and swaps it in, so there is nothing to merge with; and a replica
    // that starts empty has no way to notice that the "master" it was pointed
    // at is a blank node about to overwrite the only copy of the data — which
    // is exactly what the full-sync guard needs to see.
    {
        let loaded = crate::aof::recover_local(
            config.aof,
            &store,
            &index_store,
            &dict_store,
            &wait_table,
            &ts_index,
            &config,
            &compaction_tx,
            &repl_state,
        );
        // The expiry task started watching before anything was loaded: the
        // hashes with field TTLs are the ones just loaded.
        crate::field_expiry::rescan(&store);
        // A cluster master killed with no AOF has only what it last saved,
        // if anything: it serves none of its slots until its replica, which
        // may hold the data, has taken over or said it holds nothing.
        if config.cluster_enabled {
            refuse_keys_outside_db0(&store);
            crate::replication::CLEAN_EXIT_MARKER.store(true, std::sync::atomic::Ordering::Relaxed);
            let stopped_cleanly =
                crate::replication::take_clean_exit_marker(loaded.dump_fingerprint);
            let keys: usize = store
                .iter()
                .flat_map(|db| db.iter())
                .map(|shard| crate::read_lock!(shard).len())
                .sum();
            cluster_state.check_dataset_at_start(
                config.aof || stopped_cleanly || !config.preload_file.is_empty(),
                keys,
            );
        }
        // A node that was a replica when it was last saved, and has loaded
        // exactly that save, can ask its master to continue from there.
        if loaded.exact_dump
            && let Some(point) = loaded
                .dump_fingerprint
                .and_then(crate::replication::load_saved_resync_point)
        {
            log_info!(
                "Replication: Loaded dataset is offset {} of {} — a partial resync will be asked for",
                point.offset,
                point.repl_id
            );
            repl_state
                .repl_offset
                .store(point.offset, std::sync::atomic::Ordering::Relaxed);
            repl_state.set_resync_point(Some(point));
        } else if loaded.exact_dump
            && config.replicaof_addr().is_none()
            && cluster_state.my_master_id().is_none()
            && let Some((repl_id, offset)) = loaded
                .dump_fingerprint
                .and_then(crate::replication::load_saved_master_point)
        {
            // And a master stopped cleanly carries on its stream, so that
            // its replicas need not be sent everything again.
            log_info!(
                "Replication: Loaded dataset is offset {offset} of this node's stream {repl_id} \
                 — replicas stopped cleanly with it can be continued"
            );
            // Without the AOF, nothing this process writes moves the dump
            // on: the point is true of the dataset only until its first
            // write. Taken now, before anything is served, so that a start
            // after a crash does not resume from it a second time.
            if !config.aof {
                crate::replication::consume_saved_point();
            }
            crate::aof::failpoint("master-resuming");
            repl_state.resume_saved_stream(repl_id, offset, &hub_tx);
        } else if config.replicaof_addr().is_none()
            && cluster_state.my_master_id().is_none()
            && store
                .iter()
                .any(|db| db.iter().any(|shard| !crate::read_lock!(shard).is_empty()))
        {
            repl_state.fingerprint_at_start(&store, &hub_tx);
        }
        if !loaded.index_names.is_empty() {
            vector::SNAPSHOT_INDEX_REBUILD.store(true, std::sync::atomic::Ordering::Release);
            if loaded.hnsw_loaded {
                log_info!(
                    "HNSW graph(s) loaded from snapshot — running text/numeric index pass in background"
                );
            } else {
                log_info!(
                    "Rebuilding {} search index(es) in the background (most commands return LOADING until rebuild finishes)",
                    loaded.index_names.len()
                );
            }
            spawn_snapshot_index_backfill_thread(
                Arc::clone(&store),
                Arc::clone(&index_store),
                loaded.index_names,
            );
        }
    }

    // Spawn a dedicated thread to watch for SIGTERM / SIGINT.
    // On signal: save snapshot and exit immediately.
    // We don't try to gracefully drain worker threads — io_uring accept()
    // cannot be interrupted without kernel-level mechanisms, and adding
    // timeouts to accept hurts throughput. Instead we just save and exit.
    // NEW — handles both OS signals AND command-issued SHUTDOWN
    let shutdown_signal = Arc::clone(&shutdown);
    let signal_snapshot_store = Arc::clone(&store);
    let signal_snapshot_index_store = Arc::clone(&index_store);
    let signal_repl_state = Arc::clone(&repl_state);
    let signal_hub_tx = hub_tx.clone();
    crate::cpus::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                // Wait for OS signal OR SHUTDOWN command (polled every 100ms).
                // The poll arm is the only addition — OS signal behaviour is
                // identical to before.
                // Streams, made once: a signal that arrives while a shutdown
                // runs is kept, and starts one when that shutdown is aborted
                // or fails. A `ctrl_c()` made afresh each time round missed
                // a SIGINT that came in between.
                #[cfg(unix)]
                let (mut sigterm, mut sigint) = {
                    use tokio::signal::unix::{SignalKind, signal};
                    (
                        signal(SignalKind::terminate()).unwrap(),
                        signal(SignalKind::interrupt()).unwrap(),
                    )
                };
                loop {
                    // Whether it was a signal, and not a client's SHUTDOWN.
                    let from_signal;
                    loop {
                        #[cfg(unix)]
                        tokio::select! {
                            _ = sigint.recv() => {
                                log_info!("SIGINT received — shutting down gracefully");
                                from_signal = true;
                                break;
                            }
                            _ = sigterm.recv() => {
                                log_info!("SIGTERM received — shutting down gracefully");
                                from_signal = true;
                                break;
                            }
                            _ = tokio::time::sleep(tokio::time::Duration::from_millis(100)) => {
                                // SHUTDOWN_PENDING is set by the command handler.
                                // One atomic load per 100ms — negligible cost.
                                if crate::shutdown::SHUTDOWN_PENDING.load(Ordering::Relaxed) {
                                    log_info!("SHUTDOWN command received — shutting down");
                                    from_signal = false;
                                    break;
                                }
                            }
                        }
                        #[cfg(not(unix))]
                        tokio::select! {
                            _ = tokio::signal::ctrl_c() => {
                                log_info!("Ctrl+C received — shutting down gracefully");
                                from_signal = true;
                                break;
                            }
                            _ = tokio::time::sleep(tokio::time::Duration::from_millis(100)) => {
                                if crate::shutdown::SHUTDOWN_PENDING.load(Ordering::Relaxed) {
                                    log_info!("SHUTDOWN command received — shutting down");
                                    from_signal = false;
                                    break;
                                }
                            }
                        }
                    }

                    // Read the mode the SHUTDOWN command (or OS signal) requested.
                    // OS signals leave SHUTDOWN_MODE at its default (SAVE), which is correct.
                    let m = crate::shutdown::SHUTDOWN_MODE.load(Ordering::Relaxed);
                    // A client's SHUTDOWN that fails is answered with an error
                    // and the server runs on (as is an aborted one); from a
                    // signal, or with FORCE, a failed save ends the process.
                    let by_command =
                        !from_signal && !crate::shutdown::SHUTDOWN_FORCE.load(Ordering::Relaxed);
                    let ended = crate::shutdown::Final {
                        store: &signal_snapshot_store,
                        index_store: &signal_snapshot_index_store,
                        repl_state: &signal_repl_state,
                        hub_tx: &signal_hub_tx,
                    }
                    .run(m, by_command);
                    if ended == crate::shutdown::Ended::KeepRunning {
                        // Given up, and undone: back to waiting.
                        continue;
                    }

                    // Only now, with the final save written: the connections
                    // stay open, and so does the port, until here, so that a
                    // client that asked is answered an error if it failed.
                    // Signal the io_uring accept workers to stop their loop.
                    shutdown_signal.store(true, Ordering::SeqCst);
                    // And stop their ports, after the flag: the accept each
                    // worker is waiting in ends, and the worker sees the flag.
                    // Left listening, a port went on taking connections after
                    // the process had exited (see `listen::stop_uring_ports`).
                    crate::listen::stop_uring_ports();
                    std::process::exit(0);
                }
            });
    });

    // The AOF writer has a thread and a runtime of its own (it is just file
    // I/O), and the io_uring workers queue records for it directly: sending
    // on a tokio channel needs no runtime on the sending side.
    //
    // There used to be a std channel in between, and a thread that did
    // nothing but move records from the one to the other. A record that
    // arrived alone — which is how a script's arrives — woke that thread,
    // which woke the writer; and a std receiver spins and yields before it
    // sleeps, which on a one-CPU machine is the worker's own time. Under
    // BullMQ on one CPU it was about a sixth of every script call, and more
    // than half of the server's system time.
    let (aof_tx, tokio_rx) = aof::queue();
    // Reachable from the replication applier, which is built too deep to be
    // handed this channel directly. See `aof::install_global_aof_sender`.
    aof::install_global_aof_sender(Box::new(aof_tx.clone()));
    link_compactions(
        &store,
        &repl_state,
        &hub_tx,
        starts_as_master(&config, &cluster_state, &repl_state),
    );
    // The keys active expiry deletes are logged from here on.
    drop(starting);
    let aof_writer = aof::start_aof_writer(tokio_rx);
    crate::cpus::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(aof_writer)
    });

    // Whether or not the AOF is on now: `CONFIG SET appendonly yes` turns
    // it on later, and its log is to be rewritten as one turned on at
    // startup is (#146). With the AOF off, the thread only waits.
    aof::spawn_auto_rewrite_thread(
        Arc::clone(&store),
        Arc::clone(&index_store),
        config.aof_rewrite_percentage,
        config.aof_rewrite_min_size,
    );

    // Replica client — runs on its own thread and runtime (see
    // `ReplicaStarter::start`), so it never competes with the io_uring workers.
    let replica_starter = crate::replication::replica_client::ReplicaStarter {
        store: Arc::clone(&store),
        index_store: Arc::clone(&index_store),
        dict_store: Arc::clone(&dict_store),
        wait_table: Arc::clone(&wait_table),
        ts_index: Arc::clone(&ts_index),
        config: Arc::clone(&config),
        compaction_tx: compaction_tx.clone(),
        repl_state: Arc::clone(&repl_state),
        hub_tx: hub_tx.clone(),
        pubsub: pubsub.clone(),
        client_registry: Arc::clone(&client_registry),
        tracking_table: Arc::clone(&tracking_table),
        monitor_registry: Arc::clone(&monitor_registry),
    };
    // The cluster bus starts here, once everything it may need to act on —
    // the stores, the replication state, the pub/sub hub — exists.
    cluster_state.start(
        &config,
        cluster::ClusterHooks {
            replica_starter: replica_starter.clone(),
            pubsub: pubsub.clone(),
        },
    );
    start_configured_replication(&config, &cluster_state, &replica_starter);

    // The workers share the port with SO_REUSEPORT, and so could a second
    // KiviDB started on it by mistake: it would come up "ready", and the
    // kernel would hand each of the two a share of the clients. Claim the
    // port first, at each address of `bind`, and refuse to start if it is
    // taken — as Redis would. An optional address the host does not have is
    // passed over here, once, and the workers listen on the others.
    // Port 0: no plaintext port, until `CONFIG SET port` opens one.
    let mut addrs: Vec<(SocketAddr, bool)> = Vec::new();
    let mut _port_claims = Vec::new();
    for each in config.bind_addrs()? {
        let addr = SocketAddr::new(each.ip, config.port);
        if config.port != 0 {
            match claim_port(&addr) {
                Ok(claim) => _port_claims.push(claim),
                Err(e) if each.optional && crate::listen::is_unavailable(&e) => {
                    crate::listen::passed_over(&addr, &e);
                    continue;
                }
                Err(e) => {
                    log_fatal!("{}", crate::listen::cant_listen(&addr, &e));
                    std::process::exit(1);
                }
            }
        }
        addrs.push((addr, each.optional));
    }
    if addrs.is_empty() {
        log_fatal!(
            "Can't listen on any address of bind '{}': each was passed over",
            config.bind
        );
        std::process::exit(1);
    }
    let addrs = Arc::new(addrs);

    // Spawn one OS thread per worker. Each thread runs its own
    // tokio_uring runtime — single-threaded, no cross-thread task stealing.
    // The kernel hands each new connection to one of the listeners by a hash
    // of its addresses (SO_REUSEPORT), which is even only over very many:
    // 150 connections on 32 workers left some workers with three times what
    // others had, and those were the limit while the others idled. So a
    // worker that accepts a connection it has too many for passes it to the
    // worker with the fewest: `loads` is how many each has, and `inboxes`
    // is where each is passed them.
    let loads: Arc<Vec<std::sync::atomic::AtomicUsize>> = Arc::new(
        (0..threads)
            .map(|_| std::sync::atomic::AtomicUsize::new(0))
            .collect(),
    );
    // A client a worker has served, when another is to go on serving it
    // (`server_uring::Moving`), is passed the same way.
    type Passed = (
        std::net::TcpStream,
        String,
        crate::client_registry::Slot,
        Option<Box<server_uring::Moving>>,
    );
    let (inboxes, mut inbox_ends): (Vec<_>, Vec<_>) = (0..threads)
        .map(|_| {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Passed>();
            (tx, Some(rx))
        })
        .unzip();
    let inboxes = Arc::new(inboxes);
    // `worker-cpu-affinity auto`: each worker on a CPU of its own, when they
    // are as many as the CPUs this process may use (src/cpus.rs).
    let pinned = {
        let pinning = crate::cpus::pinning(
            config.worker_cpu_affinity,
            threads,
            crate::cpus::allowed_cpu_ids().as_deref(),
            crate::cpus::detect().quota,
        );
        match pinning {
            // Said once every worker has tried: what happened, not the plan.
            crate::cpus::Pinning::Pin(cpus) => Some(Arc::new(crate::cpus::PinReport::new(cpus))),
            crate::cpus::Pinning::Not(_) => {
                if config.worker_cpu_affinity != crate::cpus::WorkerCpuAffinity::Off {
                    log_info!("Worker CPUs    : {}", pinning.describe());
                }
                None
            }
        }
    };
    let handles: Vec<_> = (0..threads)
        .map(|worker| {
            let pinned = pinned.clone();
            let loads = Arc::clone(&loads);
            let inboxes = Arc::clone(&inboxes);
            let mut inbox = inbox_ends[worker].take().expect("one inbox a worker");
            let shutdown = Arc::clone(&shutdown);
            let store = Arc::clone(&store);
            let lastsave = Arc::clone(&lastsave);
            let aof_tx = aof_tx.clone();
            let config = Arc::clone(&config);
            let started_at = Arc::clone(&started_at);
            let index_store = Arc::clone(&index_store);
            let wait_table = Arc::clone(&wait_table);
            let dict_store = Arc::clone(&dict_store);
            let ts_index = Arc::clone(&ts_index);
            let pubsub = pubsub.clone();
            let hub_tx = hub_tx.clone();
            let repl_state = Arc::clone(&repl_state);
            let watch_registry = Arc::clone(&watch_registry);
            let client_registry = Arc::clone(&client_registry);
            let acl_store = Arc::clone(&acl_store);
            let acl_log = Arc::clone(&acl_log);
            let slowlog = Arc::clone(&slowlog);
            let latency = Arc::clone(&latency);
            let compaction_tx = compaction_tx.clone();
            let cluster_state = Arc::clone(&cluster_state);
            let monitor_registry = Arc::clone(&monitor_registry);
            let tracking_table = Arc::clone(&tracking_table);
            let addrs = Arc::clone(&addrs);
            crate::cpus::spawn(move || {
                // Its connections wait for long work sent off it (#762).
                crate::deferred::mark_ring_thread();
                if let Some(report) = &pinned {
                    let bound = crate::cpus::pin_this_thread(report.cpu(worker), report.cpus());
                    if let Some(line) = report.tried(worker, &bound) {
                        log_info!("Worker CPUs    : {line}");
                    }
                }
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    server_uring::worker_runtime().start(async move {
                        #[cfg(feature = "lua")]
                        crate::script_home::this_is(worker, threads);
                        // A socket of this worker's at each address. Port 0:
                        // none, until `CONFIG SET port` opens one, which moves
                        // them.
                        let listeners: Vec<_> = addrs
                            .iter()
                            .map(|&(addr, optional)| {
                                let socket = (addr.port() != 0).then(|| {
                                    match crate::listen::open(addr, true) {
                                        Ok(socket) => tokio_uring::net::TcpListener::from_std(socket),
                                        Err(e) => {
                                            log_fatal!("{}", crate::listen::cant_listen(&addr, &e));
                                            std::process::exit(1);
                                        }
                                    }
                                });
                                crate::listen::UringListener::new(
                                    socket,
                                    crate::listen::server_of(&config),
                                    addr,
                                    optional,
                                )
                            })
                            .collect();
                        static READY: std::sync::Once = std::sync::Once::new();
                        READY.call_once(|| {
                            let listed: Vec<SocketAddr> = addrs.iter().map(|&(addr, _)| addr).collect();
                            ready(&listed, config.port);
                        });

                        /// One connection in a worker's count, until it is dropped.
                        struct Counted(Arc<Vec<std::sync::atomic::AtomicUsize>>, usize);
                        impl Drop for Counted {
                            fn drop(&mut self) {
                                self.0[self.1].fetch_sub(1, Ordering::Relaxed);
                            }
                        }
                        let loads_of_clients = Arc::clone(&loads);
                        let inboxes_of_clients = Arc::clone(&inboxes);
                        let admitting = Arc::clone(&client_registry);
                        // Starts a client on this worker. Its place in the
                        // worker's count was taken by whoever chose the worker.
                        let start_client = std::rc::Rc::new(
                            move |stream: tokio_uring::net::TcpStream,
                                  peer_addr_str: String,
                                  slot: crate::client_registry::Slot,
                                  moved: Option<Box<server_uring::Moving>>| {
                            let store = Arc::clone(&store);
                            let lastsave = Arc::clone(&lastsave);
                            let aof_tx = aof_tx.clone();
                            let config = Arc::clone(&config);
                            let started_at = Arc::clone(&started_at);
                            let index_store = Arc::clone(&index_store);
                            let wait_table = Arc::clone(&wait_table);
                            let dict_store = Arc::clone(&dict_store);
                            let ts_index = Arc::clone(&ts_index);
                            let pubsub = pubsub.clone();
                            let hub_tx = hub_tx.clone();
                            let repl_state = Arc::clone(&repl_state);
                            let watch_registry = Arc::clone(&watch_registry);
                            let client_registry = Arc::clone(&client_registry);
                            let acl_store = Arc::clone(&acl_store);
                            let acl_log = Arc::clone(&acl_log);
                            let slowlog = Arc::clone(&slowlog);
                            let latency = Arc::clone(&latency);
                            let compaction_tx = compaction_tx.clone();
                            let cluster_state = Arc::clone(&cluster_state);
                            let monitor_registry = Arc::clone(&monitor_registry);
                            let tracking_table = Arc::clone(&tracking_table);

                            let counted = Counted(Arc::clone(&loads_of_clients), worker);
                            let inboxes = Arc::clone(&inboxes_of_clients);
                            tokio_uring::spawn(async move {
                                let counted = counted;
                                let slot = slot;
                                match server_uring::handle_client(
                                    stream,
                                    moved,
                                    store,
                                    lastsave,
                                    aof_tx,
                                    aof_enabled,
                                    config,
                                    started_at,
                                    index_store,
                                    dict_store,
                                    wait_table,
                                    ts_index,
                                    pubsub,
                                    hub_tx,
                                    repl_state,
                                    watch_registry,
                                    client_registry,
                                    peer_addr_str,
                                    acl_store,
                                    acl_log,
                                    slowlog,
                                    latency,
                                    compaction_tx,
                                    cluster_state,
                                    monitor_registry,
                                    tracking_table
                                )
                                .await
                                {
                                    Ok(None) => {}
                                    // Another worker goes on with it: counted
                                    // there from here on, its place among the
                                    // clients kept.
                                    Ok(Some((stream, peer_addr, moving))) => {
                                        #[cfg(feature = "lua")]
                                        crate::script_home::on_its_way().await;
                                        let to = moving.to;
                                        counted.0[to].fetch_add(1, Ordering::Relaxed);
                                        drop(counted);
                                        // The workers run until the process ends.
                                        let _ = inboxes[to].send((stream, peer_addr, slot, Some(moving)));
                                    }
                                    Err(e) => {
                                        let s = e.to_string();
                                        if !s.contains("unexpected end of file")
                                            && !s.contains("Connection reset")
                                        {
                                            log_verbose!("Connection error: {e}");
                                        }
                                    }
                                }
                            });
                            },
                        );
                        {
                            // What other workers pass to this one.
                            let start_client = std::rc::Rc::clone(&start_client);
                            tokio_uring::spawn(async move {
                                while let Some((stream, peer_addr_str, slot, moved)) =
                                    inbox.recv().await
                                {
                                    start_client(
                                        tokio_uring::net::TcpStream::from_std(stream),
                                        peer_addr_str,
                                        slot,
                                        moved,
                                    );
                                }
                            });
                        }
                        // The builds with mimalloc: this worker's free pages
                        // back once the server has gone idle (`give_back`).
                        if crate::give_back::ON_WORKERS {
                            tokio_uring::spawn(crate::give_back::hand_back_on_this_worker());
                        }

                        // One accept loop for each address of `bind`: the first
                        // runs here, the others beside it on this worker. Each
                        // has a socket of its own on the port (SO_REUSEPORT).
                        let accept_on = move |mut listener: crate::listen::UringListener| {
                            let shutdown = Arc::clone(&shutdown);
                            let admitting = Arc::clone(&admitting);
                            let loads = Arc::clone(&loads);
                            let inboxes = Arc::clone(&inboxes);
                            let start_client = std::rc::Rc::clone(&start_client);
                            async move {
                                loop {
                                    // Shutting down: accept nothing more, and keep
                                    // serving the connections this worker has until
                                    // the process ends. Returning ended this worker's
                                    // runtime and every connection on it, a replica's
                                    // among them, before the shutdown had sent that
                                    // replica the end of the stream (#306).
                                    if shutdown.load(Ordering::Relaxed) {
                                        std::future::pending::<()>().await;
                                        return;
                                    }

                                    let (stream, peer_addr) = match listener.accept().await {
                                        Ok(v) => v,
                                        // Its port was stopped for the shutdown.
                                        // The connections open here are served, as
                                        // the final snapshot lets them, until the
                                        // process ends.
                                        Err(_) if shutdown.load(Ordering::Relaxed) => {
                                            std::future::pending::<()>().await;
                                            return;
                                        }
                                        Err(e) => {
                                            log_throttled!(10, crate::loglevel::WARN, "Accept error: {e} — if this is \"Too many open files\", raise the open-file limit (ulimit -n, or LimitNOFILE= under systemd)");
                                            continue;
                                        }
                                    };
                                    let Some(mut slot) = crate::client_registry::admit(&admitting) else {
                                        tokio_uring::spawn(async move {
                                            let _ = stream
                                                .write_all(crate::client_registry::TOO_MANY_CLIENTS.to_vec())
                                                .await;
                                        });
                                        continue;
                                    };
                                    crate::stats::TOTAL_CONNECTIONS_RECEIVED
                                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

                                    if shutdown.load(Ordering::Relaxed) {
                                        std::future::pending::<()>().await;
                                        return;
                                    }

                                    let mut peer_addr_str = peer_addr.to_string();
                                    let mine = loads[worker].fetch_add(1, Ordering::Relaxed) + 1;
                                    let (least, fewest) = loads
                                        .iter()
                                        .map(|load| load.load(Ordering::Relaxed))
                                        .enumerate()
                                        .min_by_key(|(_, load)| *load)
                                        .unwrap_or((worker, mine));
                                    if least != worker && fewest + 1 < mine {
                                        use std::os::fd::{AsRawFd, FromRawFd};
                                        // The other worker is given a second handle
                                        // on the socket, and this one's is closed.
                                        // SAFETY: the stream's descriptor is open, and
                                        // the copy is owned by nothing else.
                                        let copy = unsafe { libc::dup(stream.as_raw_fd()) };
                                        if copy >= 0 {
                                            let passed = unsafe { std::net::TcpStream::from_raw_fd(copy) };
                                            loads[worker].fetch_sub(1, Ordering::Relaxed);
                                            loads[least].fetch_add(1, Ordering::Relaxed);
                                            match inboxes[least].send((passed, peer_addr_str, slot, None)) {
                                                Ok(()) => continue,
                                                Err(tokio::sync::mpsc::error::SendError((_, peer, back, _))) => {
                                                    // That worker has gone: it stays here.
                                                    loads[least].fetch_sub(1, Ordering::Relaxed);
                                                    loads[worker].fetch_add(1, Ordering::Relaxed);
                                                    peer_addr_str = peer;
                                                    slot = back;
                                                }
                                            }
                                        }
                                    }
                                    start_client(stream, peer_addr_str, slot, None);
                                }
                            }
                        };
                        let mut listeners = listeners.into_iter();
                        let first = listeners.next();
                        for other in listeners {
                            tokio_uring::spawn(accept_on(other));
                        }
                        if let Some(first) = first {
                            accept_on(first).await;
                        }
                    });
                }));
                if result.is_err() {
                    log_warn!(
                        "An io_uring worker failed to start: the kernel or a seccomp profile \
                         (Docker's default one, for example) may not allow io_uring. Start with \
                         --io-model tokio, or allow io_uring"
                    );
                }
            })
        })
        .collect();

    // TLS uses Tokio's `TlsStream` + `server::handle_client` — same as the pure Tokio binary path.
    // io_uring stays on the cleartext port; TLS is accepted on `tls_port` in parallel.
    // Also with no TLS port: `CONFIG SET tls-port` opens one.
    #[cfg(feature = "tls")]
    {
        use crate::tls::acceptor;

        // Checked here, so that a certificate that cannot be loaded stops
        // the server as it starts.
        if config.tls_enabled()
            && let Err(e) = acceptor::build(&acceptor::Files::of(&config))
        {
            log_fatal!("TLS: {e}");
            std::process::exit(1);
        }

        let tls_config = Arc::clone(&config);
        let tls_store = Arc::clone(&store);
        let tls_lastsave = Arc::clone(&lastsave);
        // The writer's own queue, as plaintext connections have. A reply to a
        // write waits until a barrier sent on this queue is in the file, and
        // the connection writes the queue itself to get there (`aof::written`).
        // TLS connections used to have a queue of their own, copied onto this
        // one by a task: the barrier was still on that queue when the
        // connection wrote, and nothing else wrote it until the next
        // once-a-second sync, so each write over TLS waited up to a second.
        let tls_aof_tx = aof_tx.clone();
        let tls_started_at = Arc::clone(&started_at);
        let tls_index_store = Arc::clone(&index_store);
        let tls_wait_table = Arc::clone(&wait_table);
        let tls_dict_store = dict_store.clone();
        let tls_ts_index = ts_index.clone();
        let tls_pubsub = pubsub.clone();
        let tls_hub_tx = hub_tx.clone();
        let tls_repl_state = Arc::clone(&repl_state);
        let tls_watch_registry = Arc::clone(&watch_registry);
        let tls_client_registry = Arc::clone(&client_registry);
        let tls_acl_store = Arc::clone(&acl_store);
        let tls_acl_log = Arc::clone(&acl_log);
        let tls_slowlog = Arc::clone(&slowlog);
        let tls_latency = Arc::clone(&latency);
        let tls_compaction_tx = compaction_tx.clone();
        let tls_cluster_state = Arc::clone(&cluster_state);
        let tls_monitor_registry = Arc::clone(&monitor_registry);
        let tls_tracking_table = Arc::clone(&tracking_table);
        let tls_aof_enabled = aof_enabled;

        let server = crate::listen::server_of(&config);
        crate::cpus::spawn(move || {
            let mut runtime = tokio::runtime::Builder::new_multi_thread();
            commands::helpers::serve_in_turn(&mut runtime, 2)
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap()
                .block_on(async move {
                    let mut tls_listener = match acceptor::listener(&tls_config) {
                        Ok(l) => l,
                        Err(e) => {
                            log_warn!("TLS: bind failed on io_uring binary path: {e}");
                            return;
                        }
                    };

                    loop {
                        let (tcp_stream, peer_addr) = match tls_listener.accept().await {
                            Ok(pair) => pair,
                            Err(e) => {
                                log_warn!("TLS: accept error: {e}");
                                // Out of file descriptors, it would otherwise spin.
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                continue;
                            }
                        };

                        // Installed before the port is opened.
                        let Some(acceptor) = acceptor::current(server) else {
                            continue;
                        };
                        let Some(slot) = crate::client_registry::admit(&tls_client_registry) else {
                            continue;
                        };
                        let store = Arc::clone(&tls_store);
                        let lastsave = Arc::clone(&tls_lastsave);
                        let aof_tx = tls_aof_tx.clone();
                        let config = Arc::clone(&tls_config);
                        let started_at = Arc::clone(&tls_started_at);
                        let index_store = Arc::clone(&tls_index_store);
                        let wait_table = Arc::clone(&tls_wait_table);
                        let dict_store = tls_dict_store.clone();
                        let ts_index = tls_ts_index.clone();
                        let pubsub = tls_pubsub.clone();
                        let hub_tx = tls_hub_tx.clone();
                        let repl_state = Arc::clone(&tls_repl_state);
                        let watch_registry = Arc::clone(&tls_watch_registry);
                        let client_registry = Arc::clone(&tls_client_registry);
                        let acl_store = Arc::clone(&tls_acl_store);
                        let acl_log = Arc::clone(&tls_acl_log);
                        let slowlog = Arc::clone(&tls_slowlog);
                        let latency = Arc::clone(&tls_latency);
                        let compaction_tx = tls_compaction_tx.clone();
                        let cluster_state = Arc::clone(&tls_cluster_state);
                        let monitor_registry = Arc::clone(&tls_monitor_registry);
                        let tracking_table = Arc::clone(&tls_tracking_table);

                        tokio::spawn(async move {
                            let Some((tls_stream, _slot)) =
                                acceptor::handshake(&acceptor, tcp_stream, peer_addr, slot).await
                            else {
                                return;
                            };
                            crate::stats::TOTAL_CONNECTIONS_RECEIVED
                                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let peer_addr_str = peer_addr.to_string();

                            if let Err(e) = server::handle_client(
                                tls_stream,
                                store,
                                lastsave,
                                aof_tx,
                                tls_aof_enabled,
                                config,
                                started_at,
                                index_store,
                                dict_store,
                                wait_table,
                                ts_index,
                                pubsub,
                                hub_tx,
                                repl_state,
                                watch_registry,
                                client_registry,
                                peer_addr_str,
                                acl_store,
                                acl_log,
                                slowlog,
                                latency,
                                compaction_tx,
                                cluster_state,
                                monitor_registry,
                                tracking_table,
                            )
                            .await
                            {
                                let s = e.to_string();
                                if !s.contains("unexpected end of file")
                                    && !s.contains("Connection reset")
                                {
                                    log_verbose!("Connection error: {e}");
                                }
                            }
                        });
                    }
                });
        });
    }

    for h in handles {
        let _ = h.join();
    }
    drop(aof_tx);
    // The accept workers have stopped because the server is shutting down.
    // The final snapshot is written by the signal thread, which then ends the
    // process — and this thread must wait for it. It used to return here
    // instead: with connections arriving, every worker saw the shutdown flag
    // within moments, `main` returned, and the process exited with status 0
    // while the snapshot was still being written — or before it had begun.
    // An idle server did not show it, because a worker with nothing to
    // accept never looks at the flag.
    if shutdown.load(Ordering::SeqCst) {
        loop {
            std::thread::park();
        }
    }
    Ok(())
}

async fn async_main_tokio(
    config: Arc<Config>,
    started_at: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    log_info!("Shards per DB  : {}", store::num_shards());
    log_info!("Bind address   : {} (port {})", config.bind, config.port);

    // Before the store holds a key: from here on a key's shard is its slot's.
    if config.cluster_enabled {
        store::shard_by_slot();
    }
    let store: store::Store = store::new_store(config.databases);
    let lastsave = Arc::new(RwLock::new(0i64));
    let aof_enabled = config.aof;
    // Initialise the runtime toggle to match the startup flag.
    crate::aof::AOF_ENABLED.store(config.aof, std::sync::atomic::Ordering::Relaxed);
    let started_at = Arc::new(started_at);
    let index_store = vector::new_index_store();
    let wait_table = Arc::new(crate::wait_table::WaitTable::new());
    let dict_store = vector::new_dict_store();
    vector::register_dict_store(&index_store, &dict_store);
    let ts_index = store::new_ts_index();
    let pubsub = crate::pubsub::PubSubHub::with_limits_and_backpressure(
        &config.client_output_buffer_limit,
        config.pubsub_backpressure,
    );
    // Unbounded: a bounded AOF queue drops durability records under load.
    let (aof_tx, aof_rx) = aof::queue();
    // Reachable from the replication applier, which is built too deep to be
    // handed this channel directly. See `aof::install_global_aof_sender`.
    aof::install_global_aof_sender(Box::new(aof_tx.clone()));
    let repl_state = Arc::new(ReplState::from_config(&config));
    let hub_tx = start_hub(Arc::clone(&repl_state));
    crate::stats::spawn_instantaneous_ops_sampler();
    let latency = crate::latency::new_latency_tracker();
    // No key or field is swept until the stream is live, further down, whose
    // replicas are told of it: one that is continued would keep what was
    // deleted before (`run_uring` holds it off as well).
    let starting = crate::expiry::Loading::start();
    crate::commands::helpers::spawn_active_expire_task(
        Arc::clone(&store),
        Arc::clone(&index_store),
        pubsub.clone(),
        Arc::clone(&latency),
        &repl_state,
        &hub_tx,
    );
    crate::compaction::spawn(Arc::clone(&store));
    crate::give_back::start();
    crate::give_back::hand_back_on_tokio_workers(config.resolve_threads());
    let watch_registry = crate::watch::new_watch_registry();
    crate::watch::register_for(&store, &watch_registry);
    let client_registry = crate::client_registry::new_client_registry();
    crate::client_registry::start_idle_sweep(&client_registry);
    let acl_store = acl::new_acl_store(&config.requirepass);
    let acl_log = acl::new_acl_log();
    acl_log.set_max_len(config.acllog_max_len);
    let slowlog = crate::slowlog::new_slowlog_from_config(&config);
    let monitor_registry = crate::monitor::new_monitor_registry();
    let tracking_table = crate::tracking::new_tracking_table();
    crate::tracking::register_for(&store, &tracking_table, &client_registry, &acl_store);
    let cluster_state = std::sync::Arc::new(load_cluster_state(&config));

    // HNSW compaction worker — must live before replication (replica applier sends here).
    let (compaction_tx, compaction_rx) = vector::new_compaction_channel();
    {
        let index_store_for_compaction = Arc::clone(&index_store);
        let store_for_compaction = Arc::clone(&store);
        vector::spawn_compaction_worker(
            index_store_for_compaction,
            store_for_compaction,
            compaction_rx,
        );
    }

    if config.cluster_enabled {
        log_info!(
            "Cluster: Node ID        : {}",
            crate::cluster::node_id_str(&cluster_state.myself())
        );
        log_info!("Cluster: Bus port       : {}", config.cluster_bus_port());
    }

    if !config.aclfile.is_empty() {
        match acl::load_acl_file(&config.aclfile, &acl_store, &config.requirepass) {
            Ok(_) => log_info!("ACL file loaded: {}", config.aclfile),
            Err(e) => {
                log_fatal!(
                    "Can't load the ACL file '{}': {e}. Fix the line named, or start \
                     without aclfile",
                    config.aclfile
                );
                std::process::exit(1);
            }
        }
    }
    // Never together with `aclfile` (`Config::validate`).
    if !config.users.is_empty()
        && let Err(e) = acl::load_config_users(&config.users, &acl_store, &config.requirepass)
    {
        log_fatal!("Can't load {e}");
        std::process::exit(1);
    }

    let bind = config.bind_addrs()?;
    let mut listener_early: Option<Vec<crate::listen::Opened>> = None;

    // Try native KDB format first, fall back to Redis RDB. Replicas load
    // too — see the note at the same point in `run_uring`.
    {
        let loaded = crate::aof::recover_local(
            config.aof,
            &store,
            &index_store,
            &dict_store,
            &wait_table,
            &ts_index,
            &config,
            &compaction_tx,
            &repl_state,
        );
        // The expiry task started watching before anything was loaded: the
        // hashes with field TTLs are the ones just loaded.
        crate::field_expiry::rescan(&store);
        // A cluster master killed with no AOF has only what it last saved,
        // if anything: it serves none of its slots until its replica, which
        // may hold the data, has taken over or said it holds nothing.
        if config.cluster_enabled {
            refuse_keys_outside_db0(&store);
            crate::replication::CLEAN_EXIT_MARKER.store(true, std::sync::atomic::Ordering::Relaxed);
            let stopped_cleanly =
                crate::replication::take_clean_exit_marker(loaded.dump_fingerprint);
            let keys: usize = store
                .iter()
                .flat_map(|db| db.iter())
                .map(|shard| crate::read_lock!(shard).len())
                .sum();
            cluster_state.check_dataset_at_start(
                config.aof || stopped_cleanly || !config.preload_file.is_empty(),
                keys,
            );
        }
        // A node that was a replica when it was last saved, and has loaded
        // exactly that save, can ask its master to continue from there.
        if loaded.exact_dump
            && let Some(point) = loaded
                .dump_fingerprint
                .and_then(crate::replication::load_saved_resync_point)
        {
            log_info!(
                "Replication: Loaded dataset is offset {} of {} — a partial resync will be asked for",
                point.offset,
                point.repl_id
            );
            repl_state
                .repl_offset
                .store(point.offset, std::sync::atomic::Ordering::Relaxed);
            repl_state.set_resync_point(Some(point));
        } else if loaded.exact_dump
            && config.replicaof_addr().is_none()
            && cluster_state.my_master_id().is_none()
            && let Some((repl_id, offset)) = loaded
                .dump_fingerprint
                .and_then(crate::replication::load_saved_master_point)
        {
            // And a master stopped cleanly carries on its stream, so that
            // its replicas need not be sent everything again.
            log_info!(
                "Replication: Loaded dataset is offset {offset} of this node's stream {repl_id} \
                 — replicas stopped cleanly with it can be continued"
            );
            // Without the AOF, nothing this process writes moves the dump
            // on: the point is true of the dataset only until its first
            // write. Taken now, before anything is served, so that a start
            // after a crash does not resume from it a second time.
            if !config.aof {
                crate::replication::consume_saved_point();
            }
            crate::aof::failpoint("master-resuming");
            repl_state.resume_saved_stream(repl_id, offset, &hub_tx);
        } else if config.replicaof_addr().is_none()
            && cluster_state.my_master_id().is_none()
            && store
                .iter()
                .any(|db| db.iter().any(|shard| !crate::read_lock!(shard).is_empty()))
        {
            repl_state.fingerprint_at_start(&store, &hub_tx);
        }
        link_compactions(
            &store,
            &repl_state,
            &hub_tx,
            starts_as_master(&config, &cluster_state, &repl_state),
        );
        drop(starting);
        if !loaded.index_names.is_empty() {
            vector::SNAPSHOT_INDEX_REBUILD.store(true, std::sync::atomic::Ordering::Release);
            let mut listening = String::new();
            if config.port != 0 {
                let opened = crate::listen::open_all(&bind, config.port)?;
                listening = opened
                    .iter()
                    .map(|each| each.addr.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                listener_early = Some(opened);
            }
            if loaded.hnsw_loaded {
                log_info!(
                    "Listening on {listening} — HNSW graph(s) loaded from snapshot; running text/numeric index pass in background"
                );
            } else {
                log_info!(
                    "Listening on {listening} — rebuilding {} search index(es) in the background (most commands return LOADING until rebuild finishes; see INFO logs for progress)",
                    loaded.index_names.len()
                );
            }
            spawn_snapshot_index_backfill_thread(
                Arc::clone(&store),
                Arc::clone(&index_store),
                loaded.index_names,
            );
        }
    }
    // The AOF writer gets a dedicated single-thread runtime rather than a task on
    // the shared one. `rewrite_aof` quiesces by holding every shard lock and then
    // waits for the writer to perform the swap; if the writer were a task here,
    // enough connection tasks blocking synchronously on those same locks could
    // occupy every worker thread and the writer would never be polled -- the
    // server would hang holding all locks. A dedicated runtime makes that
    // impossible. (The io_uring path already does this for its own reasons.)
    // Whether or not the AOF is on now: `CONFIG SET appendonly yes` turns
    // it on later, and its log is to be rewritten as one turned on at
    // startup is (#146). With the AOF off, the thread only waits.
    aof::spawn_auto_rewrite_thread(
        Arc::clone(&store),
        Arc::clone(&index_store),
        config.aof_rewrite_percentage,
        config.aof_rewrite_min_size,
    );
    let aof_writer = aof::start_aof_writer(aof_rx);
    crate::cpus::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(aof_writer)
    });

    // Replica client — runs on its own thread and runtime (see
    // `ReplicaStarter::start`).
    let replica_starter = crate::replication::replica_client::ReplicaStarter {
        store: Arc::clone(&store),
        index_store: Arc::clone(&index_store),
        dict_store: Arc::clone(&dict_store),
        wait_table: Arc::clone(&wait_table),
        ts_index: Arc::clone(&ts_index),
        config: Arc::clone(&config),
        compaction_tx: compaction_tx.clone(),
        repl_state: Arc::clone(&repl_state),
        hub_tx: hub_tx.clone(),
        pubsub: pubsub.clone(),
        client_registry: Arc::clone(&client_registry),
        tracking_table: Arc::clone(&tracking_table),
        monitor_registry: Arc::clone(&monitor_registry),
    };
    // The cluster bus starts here, once everything it may need to act on —
    // the stores, the replication state, the pub/sub hub — exists.
    cluster_state.start(
        &config,
        cluster::ClusterHooks {
            replica_starter: replica_starter.clone(),
            pubsub: pubsub.clone(),
        },
    );
    start_configured_replication(&config, &cluster_state, &replica_starter);

    // ONE listener — tokio's multi-thread runtime handles distribution
    // Port 0: none, until `CONFIG SET port` opens one.
    // A socket at each address of `bind`.
    let opened = match listener_early {
        Some(opened) => opened,
        None => crate::listen::open_all(&bind, config.port)?,
    };
    let listed: Vec<SocketAddr> = opened.iter().map(|each| each.addr).collect();
    // `CONFIG SET port` moves them.
    let mut listener = crate::listen::Listeners::new(
        opened,
        crate::listen::server_of(&config),
        crate::listen::Kind::Plain,
    )?;
    ready(&listed, config.port);

    // Also with no TLS port: `CONFIG SET tls-port` opens one.
    #[cfg(feature = "tls")]
    {
        use crate::tls::acceptor;

        let mut tls_listener = match acceptor::listener(&config) {
            Ok(listener) => listener,
            Err(e) => {
                log_fatal!("TLS: {e}");
                std::process::exit(1);
            }
        };

        let tls_config = Arc::clone(&config);
        let tls_store = Arc::clone(&store);
        let tls_lastsave = Arc::clone(&lastsave);
        // The writer's own queue, as plaintext connections have. A reply to a
        // write waits until a barrier sent on this queue is in the file, and
        // the connection writes the queue itself to get there (`aof::written`).
        // TLS connections used to have a queue of their own, copied onto this
        // one by a task: the barrier was still on that queue when the
        // connection wrote, and nothing else wrote it until the next
        // once-a-second sync, so each write over TLS waited up to a second.
        let tls_aof_tx = aof_tx.clone();
        let tls_started_at = Arc::clone(&started_at);
        let tls_index_store = Arc::clone(&index_store);
        let tls_wait_table = Arc::clone(&wait_table);
        let tls_dict_store = dict_store.clone();
        let tls_ts_index = ts_index.clone();
        let tls_pubsub = pubsub.clone();
        let tls_hub_tx = hub_tx.clone();
        let tls_repl_state = Arc::clone(&repl_state);
        let tls_watch_registry = Arc::clone(&watch_registry);
        let tls_client_registry = Arc::clone(&client_registry);
        let tls_acl_store = Arc::clone(&acl_store);
        let tls_acl_log = Arc::clone(&acl_log);
        let tls_slowlog = Arc::clone(&slowlog);
        let tls_latency = Arc::clone(&latency);
        let tls_compaction_tx = compaction_tx.clone();
        let tls_cluster_state = Arc::clone(&cluster_state);
        let tls_monitor_registry = Arc::clone(&monitor_registry);
        let tls_tracking_table = Arc::clone(&tracking_table);

        let server = crate::listen::server_of(&config);
        tokio::spawn(async move {
            loop {
                let (tcp_stream, peer_addr) = match tls_listener.accept().await {
                    Ok(pair) => pair,
                    Err(e) => {
                        log_warn!("TLS: accept error: {e}");
                        // Out of file descriptors, it would otherwise spin.
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        continue;
                    }
                };

                // Installed before the port is opened.
                let Some(acceptor) = acceptor::current(server) else {
                    continue;
                };
                let Some(slot) = crate::client_registry::admit(&tls_client_registry) else {
                    continue;
                };
                let store = Arc::clone(&tls_store);
                let lastsave = Arc::clone(&tls_lastsave);
                let aof_tx = tls_aof_tx.clone();
                let config = Arc::clone(&tls_config);
                let started_at = Arc::clone(&tls_started_at);
                let index_store = Arc::clone(&tls_index_store);
                let wait_table = Arc::clone(&tls_wait_table);
                let dict_store = tls_dict_store.clone();
                let ts_index = tls_ts_index.clone();
                let pubsub = tls_pubsub.clone();
                let hub_tx = tls_hub_tx.clone();
                let repl_state = Arc::clone(&tls_repl_state);
                let watch_registry = Arc::clone(&tls_watch_registry);
                let client_registry = Arc::clone(&tls_client_registry);
                let acl_store = Arc::clone(&tls_acl_store);
                let acl_log = Arc::clone(&tls_acl_log);
                let slowlog = Arc::clone(&tls_slowlog);
                let latency = Arc::clone(&tls_latency);
                let compaction_tx = tls_compaction_tx.clone();
                let cluster_state = Arc::clone(&tls_cluster_state);
                let monitor_registry = Arc::clone(&tls_monitor_registry);
                let tracking_table = Arc::clone(&tls_tracking_table);

                tokio::spawn(async move {
                    let Some((tls_stream, _slot)) =
                        acceptor::handshake(&acceptor, tcp_stream, peer_addr, slot).await
                    else {
                        return;
                    };
                    crate::stats::TOTAL_CONNECTIONS_RECEIVED
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let peer_addr_str = peer_addr.to_string();

                    if let Err(e) = server::handle_client(
                        tls_stream,
                        store,
                        lastsave,
                        aof_tx,
                        aof_enabled,
                        config,
                        started_at,
                        index_store,
                        dict_store,
                        wait_table,
                        ts_index,
                        pubsub,
                        hub_tx,
                        repl_state,
                        watch_registry,
                        client_registry,
                        peer_addr_str,
                        acl_store,
                        acl_log,
                        slowlog,
                        latency,
                        compaction_tx,
                        cluster_state,
                        monitor_registry,
                        tracking_table,
                    )
                    .await
                    {
                        if e.to_string().contains("unexpected end of file")
                            || e.to_string().contains("Connection reset")
                        {
                            return;
                        }
                        log_verbose!("Connection error: {e}");
                    }
                });
            }
        });
    }

    // Set up signal handlers before entering the accept loop.
    // Both SIGTERM (systemd/kill) and SIGINT (Ctrl+C) trigger shutdown.
    // Streams, made once: a signal is kept until it is taken (see
    // `signal_pending` below).
    #[cfg(unix)]
    let (mut sigterm, mut sigint) = {
        use tokio::signal::unix::{SignalKind, signal};
        (
            signal(SignalKind::terminate())?,
            signal(SignalKind::interrupt())?,
        )
    };

    let snapshot_store = Arc::clone(&store);
    let snapshot_index_store = Arc::clone(&index_store);
    let snapshot_repl_state = Arc::clone(&repl_state);
    // Interval that fires every 50ms to check for command-issued SHUTDOWN.
    // Created OUTSIDE the loop so it accumulates ticks — unlike sleep()
    // inside select!, which resets every iteration and never fires if
    // listener.accept() always completes first.
    let mut shutdown_check = tokio::time::interval(tokio::time::Duration::from_millis(50));
    // A shutdown is under way (see where the loop starts one).
    let attempting = Arc::new(std::sync::atomic::AtomicBool::new(false));
    shutdown_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Consume the first tick which fires immediately.
    shutdown_check.tick().await;
    // Not polled again once it has completed (that panics): made afresh
    // instead.
    #[cfg(not(unix))]
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(not(unix))]
    tokio::pin!(ctrl_c);
    // A signal has asked for a shutdown that has not yet begun: one arrived
    // while another shutdown was under way, which may still be aborted or
    // fail. Taken when the next one begins.
    let mut signal_pending = false;
    loop {
        #[cfg(unix)]
        let shutdown = tokio::select! {
            result = listener.accept() => {
                match result {
                    Ok((socket, peer_addr)) => {
                        let Some(slot) = crate::client_registry::admit(&client_registry) else {
                            crate::client_registry::turn_away(socket);
                            continue;
                        };
                        crate::stats::TOTAL_CONNECTIONS_RECEIVED
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

                        {
                        let peer_addr_str = peer_addr.to_string();
                        let store = Arc::clone(&store);
                        let lastsave = Arc::clone(&lastsave);
                        let aof_tx = aof_tx.clone();
                        let config = Arc::clone(&config);
                        let started_at = Arc::clone(&started_at);
                        let index_store = Arc::clone(&index_store);
                        let wait_table = Arc::clone(&wait_table);
                        let dict_store = Arc::clone(&dict_store);
                        let ts_index = Arc::clone(&ts_index);
                        let pubsub = pubsub.clone();
                        let hub_tx = hub_tx.clone();
                        let repl_state = Arc::clone(&repl_state);
                        let watch_registry = Arc::clone(&watch_registry);
                        let client_registry = Arc::clone(&client_registry);
                        let acl_store = Arc::clone(&acl_store);
                        let acl_log = Arc::clone(&acl_log);
                        let slowlog = Arc::clone(&slowlog);
                        let latency = Arc::clone(&latency);
                        let compaction_tx = compaction_tx.clone();
                        let cluster_state = Arc::clone(&cluster_state);
                        let monitor_registry = Arc::clone(&monitor_registry);
                        let tracking_table = Arc::clone(&tracking_table);
                        tokio::spawn(server::Connection(async move {
                            let _slot = slot;
                            if let Err(e) = server::handle_client(
                                socket,
                                store,
                                lastsave,
                                aof_tx,
                                aof_enabled,
                                config,
                                started_at,
                                index_store,
                                dict_store,
                                wait_table,
                                ts_index,
                                pubsub,
                                hub_tx,
                                repl_state,
                                watch_registry,
                                client_registry,
                                peer_addr_str,
                                acl_store,
                                acl_log,
                                slowlog,
                                latency,
                                compaction_tx,
                                cluster_state,
                                monitor_registry,
                                tracking_table
                            )
                            .await
                            {
                                if e.to_string().contains("unexpected end of file")
                                    || e.to_string().contains("Connection reset")
                                {
                                    return;
                                }
                                log_verbose!("Connection error: {e}");
                            }
                        }));
                        false
                        }
                    }
                    Err(e) => {
                        log_throttled!(10, crate::loglevel::WARN, "Accept error: {e} — if this is \"Too many open files\", raise the open-file limit (ulimit -n, or LimitNOFILE= under systemd)");
                        false
                    }
                }
            }
            _ = sigint.recv() => {
                log_info!("SIGINT received — shutting down gracefully");
                signal_pending = true;
                true
            }
            _ = sigterm.recv() => {
                log_info!("SIGTERM received — shutting down gracefully");
                signal_pending = true;
                true
            }
            // NEW: poll for command-issued SHUTDOWN every 50 ms.
            // This arm fires rarely (only after SHUTDOWN is sent by a client),
            // so the 50 ms timer overhead is negligible.
            _ = shutdown_check.tick() => {
                // One atomic load every 50ms. Free when SHUTDOWN is never called.
                SHUTDOWN_PENDING.load(Relaxed)
            }
        };

        #[cfg(not(unix))]
        let shutdown = tokio::select! {
            result = listener.accept() => {
                match result {
                    Ok((socket, peer_addr)) => {
                        let Some(slot) = crate::client_registry::admit(&client_registry) else {
                            crate::client_registry::turn_away(socket);
                            continue;
                        };
                        crate::stats::TOTAL_CONNECTIONS_RECEIVED
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);

                        {
                        let peer_addr_str = peer_addr.to_string();
                        let store = Arc::clone(&store);
                        let lastsave = Arc::clone(&lastsave);
                        let aof_tx = aof_tx.clone();
                        let config = Arc::clone(&config);
                        let started_at = Arc::clone(&started_at);
                        let index_store = Arc::clone(&index_store);
                        let wait_table = Arc::clone(&wait_table);
                        let dict_store = Arc::clone(&dict_store);
                        let ts_index = Arc::clone(&ts_index);
                        let pubsub = pubsub.clone();
                        let hub_tx = hub_tx.clone();
                        let repl_state = Arc::clone(&repl_state);
                        let watch_registry = Arc::clone(&watch_registry);
                        let client_registry = Arc::clone(&client_registry);
                        let acl_store = Arc::clone(&acl_store);
                        let acl_log = Arc::clone(&acl_log);
                        let slowlog = Arc::clone(&slowlog);
                        let latency = Arc::clone(&latency);
                        let compaction_tx = compaction_tx.clone();
                        let cluster_state = Arc::clone(&cluster_state);
                        let monitor_registry = Arc::clone(&monitor_registry);
                        let tracking_table = Arc::clone(&tracking_table);
                        tokio::spawn(server::Connection(async move {
                            let _slot = slot;
                            if let Err(e) = server::handle_client(
                                socket,
                                store,
                                lastsave,
                                aof_tx,
                                aof_enabled,
                                config,
                                started_at,
                                index_store,
                                dict_store,
                                wait_table,
                                ts_index,
                                pubsub,
                                hub_tx,
                                repl_state,
                                watch_registry,
                                client_registry,
                                peer_addr_str,
                                acl_store,
                                acl_log,
                                slowlog,
                                latency,
                                compaction_tx,
                                cluster_state,
                                monitor_registry,
                                tracking_table
                            )
                            .await
                            {
                                if e.to_string().contains("unexpected end of file")
                                    || e.to_string().contains("Connection reset")
                                {
                                    return;
                                }
                                log_verbose!("Connection error: {e}");
                            }
                        }));
                        false
                        }
                    }
                    Err(e) => {
                        log_throttled!(10, crate::loglevel::WARN, "Accept error: {e} — if this is \"Too many open files\", raise the open-file limit (ulimit -n, or LimitNOFILE= under systemd)");
                        false
                    }
                }
            }
            _ = &mut ctrl_c => {
                log_info!("Ctrl+C received — shutting down gracefully");
                ctrl_c.set(tokio::signal::ctrl_c());
                signal_pending = true;
                true
            }
            _ = shutdown_check.tick() => {
                SHUTDOWN_PENDING.load(Relaxed)
            }
        };

        // Not again while one is under way (the tick above sees the flag
        // until the shutdown ends or fails), and not waited for here: the
        // loop goes on accepting, so that a client can `SHUTDOWN ABORT` a
        // shutdown that waits for the replicas.
        // A signal that came while one was under way is not dropped: it is
        // taken here once that one has been aborted or has failed (the tick
        // comes round every 50 ms).
        if (shutdown || signal_pending) && !attempting.swap(true, Relaxed) {
            // The mode the SHUTDOWN command (or OS signal) requested. A
            // client's SHUTDOWN that fails is answered with an error and the
            // server runs on, as does an aborted one; from a signal, or with
            // FORCE, a failed save ends the process.
            let from_signal = std::mem::take(&mut signal_pending);
            let m = SHUTDOWN_MODE.load(Relaxed);
            let by_command = !from_signal
                && SHUTDOWN_PENDING.load(Relaxed)
                && !crate::shutdown::SHUTDOWN_FORCE.load(Relaxed);
            let store_c = Arc::clone(&snapshot_store);
            let index_c = Arc::clone(&snapshot_index_store);
            let repl_c = Arc::clone(&snapshot_repl_state);
            let hub_c = hub_tx.clone();
            let attempting = Arc::clone(&attempting);
            tokio::spawn(async move {
                if m & mode::NOW == 0 {
                    // Give the AOF writer a moment to flush pending entries.
                    // SHUTDOWN NOW skips this wait.
                    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
                }
                if m & mode::NOSAVE == 0 {
                    log_info!("Stopping — writing final snapshot...");
                }
                // The same sequence as on io_uring (`shutdown::Final`): with
                // the replica's position in its master's stream beside the
                // dataset, so that the restart can ask to continue, and no
                // command run from the clients' pause to the exit: the
                // connections already open keep running, and a write one made
                // after the snapshot's cut was acknowledged and then lost.
                let ended = crate::cpus::spawn_blocking(move || {
                    let ended = crate::shutdown::Final {
                        store: &store_c,
                        index_store: &index_c,
                        repl_state: &repl_c,
                        hub_tx: &hub_c,
                    }
                    .run(m, by_command);
                    // From here, not from the task that waits for this: every
                    // worker may be at the command gate, which stays closed,
                    // with none left to run that task.
                    if matches!(ended, crate::shutdown::Ended::Exit) {
                        unsafe { libc::_exit(0) }
                    }
                    ended
                })
                .await;
                match ended {
                    // Not reached: that thread has ended the process.
                    Ok(crate::shutdown::Ended::Exit) => {}
                    // Aborted, or failed at a client's request: undone, and
                    // the server runs on.
                    Ok(crate::shutdown::Ended::KeepRunning) => attempting.store(false, Relaxed),
                    Err(e) => {
                        log_error!("Snapshot task panicked: {e}");
                        std::process::exit(1);
                    }
                }
            });
        }
    }

    // Left only by the shutdown's own `_exit`, above.
    #[allow(unreachable_code)]
    unsafe {
        libc::_exit(0)
    };
    #[allow(unreachable_code)]
    Ok(())
}

/// A cluster node serves database 0 alone: keys loaded into another, from
/// the AOF (a snapshot with them is refused as it is read, see
/// `snapshot::SNAPSHOT_CLUSTER`), are where no client can reach them, and
/// slot accounting and migration never see them. Redis refuses to start;
/// so does KiviDB (#484).
fn refuse_keys_outside_db0(store: &store::Store) {
    for (db, shards) in store.iter().enumerate().skip(1) {
        let keys: usize = shards
            .iter()
            .map(|shard| crate::read_lock!(shard).len())
            .sum();
        if keys > 0 {
            log_fatal!(
                "{}: {keys} keys were loaded into database {db}",
                snapshot::CLUSTER_KEYS_OUTSIDE_DB0
            );
            log_fatal!("{}.", snapshot::CLUSTER_KEYS_OUTSIDE_DB0_AT_START);
            std::process::exit(1);
        }
    }
}
