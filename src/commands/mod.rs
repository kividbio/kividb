mod acl;
pub(crate) mod aggregate_pipeline;
pub(crate) mod arity;
mod array;
pub(crate) mod backup;
pub(crate) mod bf;
mod bitmap;
pub(crate) mod bless;
pub mod blocking;
pub(crate) mod cf;
pub(crate) mod cluster;
pub(crate) mod cms;
mod command_docs;
mod command_docs_table;
mod connection;
pub mod ctx;
mod debug_cmd;
pub mod expr;
mod generics;
pub(crate) use generics::restore_wanted;
pub(crate) use generics::sort_reads_keys_it_does_not_name;
mod geo;
mod glob_redis;
pub mod handler;
mod hash;
pub(crate) mod hash_import;
pub mod helpers;
pub(crate) mod hotkeys;
mod hybrid;
pub(crate) mod hyperloglog;
pub(crate) mod json;
pub(crate) mod json_fpha;
pub(crate) mod json_path;
mod key_spec_table;
pub(crate) mod key_specs;
pub mod latency;
mod list_move;
mod lists;
pub(crate) mod login;
pub(crate) mod long_double;
#[cfg(feature = "lua")]
mod lua;
#[cfg(feature = "lua")]
mod lua_arg;
#[cfg(feature = "lua")]
mod lua_codec;
#[cfg(feature = "lua")]
mod lua_compat51;
#[cfg(feature = "lua")]
mod lua_format;
#[cfg(feature = "lua")]
mod lua_keys_only;
#[cfg(feature = "lua")]
pub(crate) use lua::{
    busy_reply as script_busy_reply, cached_script_declares_no_writes,
    cached_script_declares_writes, function_declares_no_writes, library_snapshot,
    lua_command_runs_long_sync_vm, restore_library_snapshot, running_script_is_over_its_time_limit,
    script_declares_no_writes, script_declares_writes, script_denies_oom, script_keeps_to_its_keys,
    script_refuses_writes, take_last_vm_run_us, with_client_resp,
};
#[cfg(not(feature = "lua"))]
mod lua {
    use crate::commands::ctx::Ctx;

    pub fn handle(_ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
        match name {
            "EVAL" | "EVALSHA" | "EVAL_RO" | "EVALSHA_RO" | "SCRIPT" => {
                Some(crate::resp::write::resp_error(
                    "ERR This KiviDB instance was not compiled with Lua scripting support. \
                     Rebuild with --features lua to enable it.",
                ))
            }
            _ => None,
        }
    }
}
// `pub(crate)` only so the replication full-resync path can reuse
// `purge_allocator` after it swaps the old dataset out; the MEMORY subcommand
// handlers themselves stay internal.
pub(crate) mod memory;
pub(crate) mod memory_layout;
mod pubsub;
mod random_picks;
pub(crate) mod search;
pub(crate) mod search_tools;
pub mod server;
mod set_card;
mod set_expiry;
mod sets;
pub mod slowlog;
// HSCAN and SSCAN over the large form of hashes and sets (#770).
#[cfg(target_pointer_width = "64")]
mod table_scan;
// `pub(crate)` only so `replication::script_feed` can share XADD's option scan
// when rewriting an auto-generated ID; the handlers themselves stay internal.
pub(crate) mod stream_extra;
pub(crate) mod streams;
mod strftime;
mod strings;
pub(crate) mod tdigest;
pub(crate) mod topk;
pub mod transaction;
// `pub(crate)` only so `replication::script_feed` finds where a
// `TS.INCRBY` has its `TIMESTAMP`, as the command reads it.
pub(crate) mod ts;
mod ts_query;
// `pub(crate)` only so `vector::backlog`'s property test runs the filtered
// KNN ways a query takes.
pub(crate) mod vector;
mod vset;
mod vset_filter;
mod zset;

pub use handler::execute_command;
