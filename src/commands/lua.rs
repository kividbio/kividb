//! Lua scripting (`EVAL`, `SCRIPT`, …) — compiled with `--features lua`.

use crate::commands::ctx::Ctx;
use crate::commands::handler::execute_command_from_script;
use crate::commands::helpers::glob_match;
use crate::replication;
use crate::resp::write::{
    resp_array, resp_bignum_resp3, resp_bool_resp3, resp_bulk, resp_bulk_str, resp_double_bulk,
    resp_double_resp3, resp_error, resp_integer, resp_map, resp_map_for, resp_null_for,
    resp_set_for, resp_set_resp3, resp_simple, resp_verbatim_resp3,
};
use crate::snapshot::{crc64_digest, redis_function_dump_sources};
use mlua::prelude::*;
use mlua::{HookTriggers, VmState};
use parking_lot::{Mutex as ParkingMutex, RwLock};
use sha1::{Digest, Sha1};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// LuaJIT's BitOp library (`bit.*`), on Lua 5.4's bitwise operators. The
/// chunk returns the library.
const BIT_LIBRARY: &str = r#"
local bit = {}
bit.tobit  = function(n) return n & 0xFFFFFFFF end
bit.band   = function(a, ...) local r = a for _, v in ipairs({...}) do r = r & v end return r & 0xFFFFFFFF end
bit.bor    = function(a, ...) local r = a for _, v in ipairs({...}) do r = r | v end return r & 0xFFFFFFFF end
bit.bxor   = function(a, ...) local r = a for _, v in ipairs({...}) do r = r ~ v end return r & 0xFFFFFFFF end
bit.bnot   = function(a) return (~a) & 0xFFFFFFFF end
bit.lshift = function(a, n) return (a << n) & 0xFFFFFFFF end
bit.rshift = function(a, n) return (a >> n) & 0xFFFFFFFF end
bit.arshift= function(a, n) return (a >> n) end
bit.rol    = function(a, n) n = n & 31; return ((a << n) | (a >> (32 - n))) & 0xFFFFFFFF end
bit.ror    = function(a, n) n = n & 31; return ((a >> n) | (a << (32 - n))) & 0xFFFFFFFF end
bit.bswap  = function(a)
    return ((a & 0xFF) << 24) | (((a >> 8) & 0xFF) << 16) | (((a >> 16) & 0xFF) << 8) | ((a >> 24) & 0xFF)
end
bit.tohex = function(n, width)
    n = n & 0xFFFFFFFF
    width = width or 8
    if width < 0 then width = -width end
    -- LuaJIT widens INT_MIN negation; clamp so string.format never sees a bogus width.
    if width > 8 then width = 8 end
    if width < 1 then width = 8 end
    return string.format("%0" .. width .. "X", n)
end
return bit
"#;

/// Redis's `struct` library (Roberto Ierusalimschy's lua_struct):
/// `struct.pack`, `struct.unpack`, `struct.size`, on Lua 5.4's `string.pack`,
/// one item at a time, so that `c0` (a string as long as the value before it)
/// works (#154). Its formats as Redis's: `s` is a zero-terminated string,
/// `l`, `L` and `T` are 8 bytes, `c` alone is one byte, numbers given for
/// integers are cut to integers. The chunk returns the library.
const STRUCT_LIBRARY: &str = r##"
local struct = {}
local function struct_items(fmt)
    local items, at = {}, 1
    while at <= #fmt do
        local option = fmt:sub(at, at)
        local size = fmt:match("^%d+", at + 1) or ""
        at = at + 1 + #size
        items[#items + 1] = { option, size }
    end
    return items
end
local struct_plain = {}
for option in ("xbBhHiIfd"):gmatch(".") do struct_plain[option] = true end
local function struct_option(option, size)
    if option == "s" then return "z" end
    if option == "l" then return "i8" end
    if option == "L" or option == "T" then return "I8" end
    if option == "c" then return "c" .. (size == "" and "1" or size) end
    if struct_plain[option] then return option .. size end
    error("invalid format option '" .. option .. "'")
end
local function struct_integer(value)
    local n = tonumber(value)
    if n == nil then error("bad argument to 'pack' (number expected)") end
    return math.tointeger(n) or (n >= 0 and math.floor(n) or math.ceil(n))
end
local function struct_state(option)
    return option == "<" or option == ">" or option == "=" or option == "!"
end
struct.pack = function(fmt, ...)
    local values, next_value, state, out = table.pack(...), 1, "", {}
    for _, item in ipairs(struct_items(fmt)) do
        local option, size = item[1], item[2]
        if struct_state(option) then
            state = state .. option .. size
        elseif option == " " then
        elseif option == "x" then
            out[#out + 1] = string.pack(state .. "x" .. size)
        elseif option == "c" and size == "0" then
            out[#out + 1] = tostring(values[next_value])
            next_value = next_value + 1
        else
            local value = values[next_value]
            next_value = next_value + 1
            if option == "s" or option == "c" then
                value = tostring(value)
            elseif option ~= "f" and option ~= "d" then
                value = struct_integer(value)
            end
            out[#out + 1] = string.pack(state .. struct_option(option, size), value)
        end
    end
    return table.concat(out)
end
struct.unpack = function(fmt, data, at)
    at = at or 1
    local state, out = "", {}
    for _, item in ipairs(struct_items(fmt)) do
        local option, size = item[1], item[2]
        if struct_state(option) then
            state = state .. option .. size
        elseif option == " " then
        elseif option == "x" then
            at = string.unpack(state .. "x" .. size, data, at)
        elseif option == "c" and size == "0" then
            -- The value before is the length, and is not returned.
            local length = tonumber(out[#out])
            if length == nil then error("format 'c0' needs a previous size") end
            if not (length > -1 and length < #data + 2 - at) then
                error("bad argument #2 to 'unpack' (data string too short)")
            end
            length = length < 0 and 0 or math.floor(length)
            out[#out] = data:sub(at, at + length - 1)
            at = at + length
        else
            local value
            value, at = string.unpack(state .. struct_option(option, size), data, at)
            out[#out + 1] = value
        end
    end
    out[#out + 1] = at
    return table.unpack(out)
end
struct.size = function(fmt)
    local state, total = "", 0
    for _, item in ipairs(struct_items(fmt)) do
        local option, size = item[1], item[2]
        if struct_state(option) then
            state = state .. option .. size
        elseif option == "s" or (option == "c" and size == "0") then
            error("options 'c0' - 's' have undefined sizes")
        elseif option ~= " " then
            total = total + string.packsize(state .. struct_option(option, size))
        end
    end
    return total
end
return struct
"##;

/// Scripts by SHA1. A source is shared with whoever runs it: scripts are a
/// few kilobytes each, and one was copied whole for every call.
static SCRIPT_STORE: OnceLock<RwLock<ahash::AHashMap<String, Arc<str>>>> = OnceLock::new();

fn script_store() -> &'static RwLock<ahash::AHashMap<String, Arc<str>>> {
    // Looked up by every EVALSHA: ahash, not SipHash (#901).
    SCRIPT_STORE.get_or_init(|| RwLock::new(ahash::AHashMap::new()))
}

thread_local! {
    /// Whether each script this thread has been asked about keeps to its
    /// `KEYS` (`lua_keys_only`): by a 128-bit hash of the body for `EVAL`,
    /// and of the digest for `EVALSHA`, so that nothing of the script is
    /// copied. Read once a thread, and again only after
    /// [`KEEPS_TO_KEYS_MAX`] others.
    static KEEPS_TO_KEYS: RefCell<[ahash::AHashMap<u128, bool>; 2]> =
        RefCell::new(Default::default());
}

/// Scripts written out anew for each call would grow [`KEEPS_TO_KEYS`]
/// without end: past this it starts again.
const KEEPS_TO_KEYS_MAX: usize = 1024;

/// Whether the script of `cmd` (`EVAL`, `EVALSHA` or their `_RO` forms,
/// with their arguments) keeps to its `KEYS`: names no key but `KEYS[n]`,
/// and calls only commands whose keys are known (`lua_keys_only`). False
/// for a digest of no script the server has.
pub(crate) fn script_keeps_to_its_keys(cmd: &[&[u8]]) -> bool {
    let (Some(name), Some(&named)) = (cmd.first(), cmd.get(1)) else {
        return false;
    };
    let by_digest = name.len() >= 7 && name[..7].eq_ignore_ascii_case(b"EVALSHA");
    let hash = xxhash_rust::xxh3::xxh3_128(named);
    let known = KEEPS_TO_KEYS.with(|known| known.borrow()[by_digest as usize].get(&hash).copied());
    if let Some(known) = known {
        return known;
    }
    let keeps = if by_digest {
        let Ok(sha) = std::str::from_utf8(named) else {
            return false;
        };
        let Some(source) = script_store()
            .read()
            .get(&sha.to_ascii_lowercase())
            .cloned()
        else {
            return false;
        };
        super::lua_keys_only::keeps_to_its_keys(&source)
    } else {
        std::str::from_utf8(named).is_ok_and(super::lua_keys_only::keeps_to_its_keys)
    };
    KEEPS_TO_KEYS.with(|known| {
        let mut known = known.borrow_mut();
        let known = &mut known[by_digest as usize];
        if known.len() >= KEEPS_TO_KEYS_MAX {
            known.clear();
        }
        known.insert(hash, keeps);
    });
    keeps
}

/// How many scripts sent only with `EVAL` the cache keeps, as Redis 7.4:
/// past this, the least recently used goes. A client that writes its values
/// into the script, rather than passing them as arguments, grew the cache
/// for ever (#155). `SCRIPT LOAD`ed scripts are not counted, and stay.
const EVAL_SCRIPTS_MAX: usize = 500;

/// The scripts sent only with `EVAL`, by when they were last run.
#[derive(Default)]
struct EvalScripts {
    by_use: std::collections::BTreeMap<u64, String>,
    last_used: ahash::AHashMap<String, u64>,
    clock: u64,
}

static EVAL_SCRIPTS: std::sync::LazyLock<parking_lot::Mutex<EvalScripts>> =
    std::sync::LazyLock::new(Default::default);

/// A script `EVAL` has just put in the cache: counted, and the least
/// recently used let go past [`EVAL_SCRIPTS_MAX`].
fn eval_script_added(sha: &str) {
    let mut scripts = EVAL_SCRIPTS.lock();
    scripts.clock += 1;
    let now = scripts.clock;
    if let Some(was) = scripts.last_used.insert(sha.to_string(), now) {
        scripts.by_use.remove(&was);
    }
    scripts.by_use.insert(now, sha.to_string());
    while scripts.by_use.len() > EVAL_SCRIPTS_MAX {
        let Some((_, oldest)) = scripts.by_use.pop_first() else {
            break;
        };
        scripts.last_used.remove(&oldest);
        script_store().write().remove(&oldest);
        crate::stats::EVICTED_SCRIPTS.fetch_add(1, Ordering::Relaxed);
    }
}

/// A cached script has been run: if it is one `EVAL` sent, it is now the most
/// recently used.
fn eval_script_used(sha: &str) {
    let mut scripts = EVAL_SCRIPTS.lock();
    let scripts = &mut *scripts;
    let Some(last_used) = scripts.last_used.get_mut(sha) else {
        return;
    };
    scripts.clock += 1;
    let now = scripts.clock;
    // Moved to its new place, not made again: a script sent with `EVAL` each
    // time (Appwrite's) made two copies of its digest a call (#901).
    let was = std::mem::replace(last_used, now);
    let name = scripts
        .by_use
        .remove(&was)
        .unwrap_or_else(|| sha.to_string());
    scripts.by_use.insert(now, name);
}

/// `SCRIPT LOAD` of a script: kept from now on, whatever `EVAL` sent.
fn eval_script_loaded(sha: &str) {
    let mut scripts = EVAL_SCRIPTS.lock();
    if let Some(was) = scripts.last_used.remove(sha) {
        scripts.by_use.remove(&was);
    }
}

/// Whether a script's first line is a shebang with the `no-writes` flag.
pub(crate) fn script_declares_no_writes(source: &[u8]) -> bool {
    let line = source.split(|b| *b == b'\n').next().unwrap_or_default();
    line.starts_with(b"#!")
        && std::str::from_utf8(line).is_ok_and(|line| {
            line.split_whitespace()
                .filter_map(|word| word.strip_prefix("flags="))
                .any(|flags| flags.split(',').any(|flag| flag.trim() == "no-writes"))
        })
}

/// Whether a script says it may write: a shebang without `no-writes`. One
/// with no shebang says nothing, and runs on a replica until it writes.
pub(crate) fn script_declares_writes(source: &[u8]) -> bool {
    source.starts_with(b"#!") && !script_declares_no_writes(source)
}

/// [`script_declares_writes`] of the cached script with this SHA1.
pub(crate) fn cached_script_declares_writes(sha: &[u8]) -> bool {
    let sha = String::from_utf8_lossy(sha).to_ascii_lowercase();
    script_store()
        .read()
        .get(&sha)
        .is_some_and(|source| script_declares_writes(source.as_bytes()))
}

/// The same, of the cached script with this SHA1.
/// Whether a script command, queued in a transaction, is one Redis refuses
/// with memory over the limit (its `denyoom`, from the script's flags): a
/// script with a first line that says neither `allow-oom` nor `no-writes`,
/// a function registered with neither. One not known (no such script
/// cached, no such function) is not: it is held to its flags when it runs.
pub(crate) fn script_denies_oom(name: &str, cmd: &[&[u8]]) -> bool {
    let Some(&first) = cmd.get(1) else {
        return false;
    };
    match name {
        "EVAL" => source_denies_oom(first),
        "EVALSHA" => {
            let sha = String::from_utf8_lossy(first).to_ascii_lowercase();
            script_store()
                .read()
                .get(&sha)
                .is_some_and(|source| source_denies_oom(source.as_bytes()))
        }
        "FCALL" => function_denies_oom(first),
        _ => false,
    }
}

fn source_denies_oom(source: &[u8]) -> bool {
    let Ok(source) = std::str::from_utf8(source) else {
        return false;
    };
    source.starts_with("#!")
        && preprocess_eval_script(source)
            .is_ok_and(|(_, flags)| !flags.allow_oom && !flags.no_writes)
}

fn function_denies_oom(name: &[u8]) -> bool {
    let Ok(name) = std::str::from_utf8(name) else {
        return false;
    };
    let Ok(canon_name) = resolve_registered_function_name(name) else {
        return false;
    };
    let Some(library) = fn_name_to_library().read().get(&canon_name).cloned() else {
        return false;
    };
    let store = function_store().read();
    store
        .get(&library)
        .and_then(|library| library.registered.iter().find(|f| f.name == canon_name))
        .is_some_and(|function| {
            !function
                .flags
                .iter()
                .any(|flag| flag == "allow-oom" || flag == "no-writes")
        })
}

pub(crate) fn cached_script_declares_no_writes(sha: &[u8]) -> bool {
    let sha = String::from_utf8_lossy(sha).to_ascii_lowercase();
    script_store()
        .read()
        .get(&sha)
        .is_some_and(|source| script_declares_no_writes(source.as_bytes()))
}

/// Functions registered with the `no-writes` flag.
static NO_WRITES_FUNCTIONS: RwLock<Option<std::collections::HashSet<String>>> = RwLock::new(None);

/// Whether the function of this name was registered with `no-writes`.
pub(crate) fn function_declares_no_writes(name: &[u8]) -> bool {
    let name = String::from_utf8_lossy(name);
    NO_WRITES_FUNCTIONS
        .read()
        .as_ref()
        .is_some_and(|functions| functions.contains(name.as_ref()))
}

/// Script bodies cached for `SCRIPT LOAD` / `EVALSHA` (Redis INFO field).
pub(crate) fn cached_script_count() -> usize {
    script_store().read().len()
}

/// `used_memory_scripts_eval`: what the cached scripts' text takes, with
/// their SHA1s.
pub(crate) fn cached_scripts_bytes() -> u64 {
    script_store()
        .read()
        .iter()
        .map(|(sha, body)| (sha.len() + body.len()) as u64)
        .sum()
}

#[derive(Clone)]
struct FunctionLibrary {
    name: String,
    engine: String,
    body: String,
    functions: Vec<String>,
    /// What each function was registered with, for `FUNCTION LIST`. Not
    /// part of a dump: running the library again says it again.
    registered: Vec<Registered>,
}

/// One `redis.register_function`.
#[derive(Clone, Debug, PartialEq)]
struct Registered {
    name: String,
    description: Option<String>,
    flags: Vec<String>,
}

/// The flags a function may be registered with, in the order Redis lists
/// them.
const FUNCTION_FLAGS: &[&str] = &[
    "no-writes",
    "allow-oom",
    "allow-stale",
    "no-cluster",
    "allow-cross-slot-keys",
];

static FUNCTION_STORE: OnceLock<RwLock<HashMap<String, FunctionLibrary>>> = OnceLock::new();

fn function_store() -> &'static RwLock<HashMap<String, FunctionLibrary>> {
    FUNCTION_STORE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Maps Lua function name → library shebang name (`#!lua name=<lib>`). Required because
/// `FCALL` resolves by function name only; scanning `function_store.values()` is nondeterministic
/// and can load the wrong library body into the VM after a registry miss.
static FN_NAME_TO_LIBRARY: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();

fn fn_name_to_library() -> &'static RwLock<HashMap<String, String>> {
    FN_NAME_TO_LIBRARY.get_or_init(|| RwLock::new(HashMap::new()))
}

/// The shared Lua VMs (Redis-compatible): scripts do not run in parallel. A
/// second script, and every other client's command, waits for the one that
/// is running — and is told `BUSY` only once that one has run for longer
/// than `lua-time-limit`. (They used to be told `BUSY` at once, so any two
/// clients using scripts at the same time saw errors.)
/// Requires mlua `send` so `Lua` is `Send` and can live behind a static `Mutex`.
///
/// Two VMs behind the one lock, as Redis has two: one for `EVAL` scripts
/// and one the function libraries are loaded into. What one holds (`EVAL`'s
/// compiled scripts, say) is not counted against the other
/// (`used_memory_lua`, `used_memory_vm_functions`), and flushing one leaves
/// the other. The lock is still one: scripts and functions take turns.
static LUA_VM: ParkingMutex<Vms> = ParkingMutex::new(Vms {
    eval: None,
    functions: None,
});

struct Vms {
    eval: Option<Lua>,
    functions: Option<Lua>,
}

impl Vms {
    fn of(&mut self, vm: Vm) -> &mut Option<Lua> {
        match vm {
            Vm::Eval => &mut self.eval,
            Vm::Functions => &mut self.functions,
        }
    }
}

/// Which of the two VMs (see [`LUA_VM`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Vm {
    Eval,
    Functions,
}

impl Vm {
    /// Its size when it was last let go, for `INFO`.
    fn bytes(self) -> &'static AtomicU64 {
        match self {
            Vm::Eval => &EVAL_VM_BYTES,
            Vm::Functions => &FUNCTIONS_VM_BYTES,
        }
    }

    /// How many times it has been flushed: each thread's own VM of this
    /// kind (parallel scripts) is made again when this has moved on.
    fn generation(self) -> &'static AtomicU64 {
        static EVAL: AtomicU64 = AtomicU64::new(0);
        static FUNCTIONS: AtomicU64 = AtomicU64::new(0);
        match self {
            Vm::Eval => &EVAL,
            Vm::Functions => &FUNCTIONS,
        }
    }
}
thread_local! {
    /// Points at the active [`Lua`] while the global VM mutex is held on this thread.
    static EXEC_LUA: RefCell<Option<std::ptr::NonNull<Lua>>> = const { RefCell::new(None) };
}
/// Nested `try_with_lua` / nested eval on the same OS thread.
static LUA_HOLD_DEPTH: AtomicUsize = AtomicUsize::new(0);
/// Whether other clients wait for a script, or are told `BUSY`: [`VM_HELD`]
/// while a thread holds `LUA_VM` (outermost acquisition), and
/// [`BESIDE_OVER_LIMIT`] for each script running beside others that has run
/// for longer than `lua-time-limit`. One word, so that the look every
/// command takes at it (`lua_server_busy_for_command`) is one load.
static SCRIPT_BUSY: AtomicUsize = AtomicUsize::new(0);
/// [`SCRIPT_BUSY`]: a thread holds `LUA_VM`.
const VM_HELD: usize = 1;
/// [`SCRIPT_BUSY`]: added by a script running beside others once it has run
/// for longer than `lua-time-limit` (`beside_script_over_its_time_limit`),
/// and taken away when it ends.
const BESIDE_OVER_LIMIT: usize = 2;
/// Unix ms at which the script now holding the VM took it.
static LUA_SCRIPT_STARTED_MS: AtomicU64 = AtomicU64::new(0);
/// Whether the script now holding the VM has written. `SCRIPT KILL` comes
/// from another client, on another thread, and the script's own note of it
/// is in its thread's [`SCRIPT_EVAL`]: read there, it was always no, and a
/// script that had written was answered OK and ran on (#129).
static LUA_HOLDER_WROTE: AtomicBool = AtomicBool::new(false);
/// Bytes the functions' VM held when it was last let go: `INFO`'s
/// `used_memory_vm_functions`, read without waiting for a running script.
static FUNCTIONS_VM_BYTES: AtomicU64 = AtomicU64::new(0);
/// `used_memory_lua`: the `EVAL` VM, as [`FUNCTIONS_VM_BYTES`] is read.
static EVAL_VM_BYTES: AtomicU64 = AtomicU64::new(0);

/// `used_memory_lua`: the VM `EVAL` scripts run in.
pub(crate) fn eval_vm_bytes() -> u64 {
    EVAL_VM_BYTES.load(Ordering::Relaxed)
}

/// `used_memory_vm_functions`: the VM the functions are loaded into.
pub(crate) fn functions_vm_bytes() -> u64 {
    FUNCTIONS_VM_BYTES.load(Ordering::Relaxed)
}

/// Whether a script has been running for longer than `lua-time-limit`: the
/// script that holds the shared VM, or one running beside others on its
/// thread's own, found so by its hook or here, by its start
/// ([`BESIDE_STARTED`]). The point at which waiting for it stops and `BUSY`
/// begins. Never, with the limit set to 0.
pub(crate) fn running_script_is_over_its_time_limit() -> bool {
    let limit = LUA_TIME_LIMIT_MS.load(Ordering::Relaxed);
    let busy = SCRIPT_BUSY.load(Ordering::Acquire);
    let over = limit > 0
        && (busy >= BESIDE_OVER_LIMIT
            || (busy & VM_HELD != 0
                && crate::replication::unix_ms()
                    .saturating_sub(LUA_SCRIPT_STARTED_MS.load(Ordering::Relaxed))
                    > limit)
            || beside_found_over(limit));
    if over {
        say_over_its_time_limit(limit);
    }
    over
}

/// How long one wait for the VM lasts before the time limit is looked at
/// again.
const VM_WAIT_SLICE: std::time::Duration = std::time::Duration::from_millis(10);
/// Max script runtime in ms (0 = no limit). Default matches Redis.
static LUA_TIME_LIMIT_MS: AtomicU64 = AtomicU64::new(5000);
/// `SCRIPT KILL` (or `FUNCTION KILL`) of the script that holds the shared VM.
static LUA_SCRIPT_KILL_REQUESTED: AtomicBool = AtomicBool::new(false);
/// `SCRIPT KILL`s of the scripts running beside others, ever: each such
/// script is killed by one that comes after it started
/// ([`BESIDE_KILL_FROM`]), however the others end meanwhile.
static BESIDE_KILLS: AtomicU64 = AtomicU64::new(0);
/// Scripts running beside others that have written, for `SCRIPT KILL`.
static TAG_SCRIPTS_WROTE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// For the script running beside others on this thread: [`BESIDE_KILLS`]
    /// as it started. `None` on a thread that runs no such script.
    static BESIDE_KILL_FROM: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// The script running beside others on this thread, which has no entry
    /// of [`BESIDE_STARTED`], has run for longer than `lua-time-limit`, and
    /// is counted in [`SCRIPT_BUSY`].
    static BESIDE_OVER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The script running beside others on this thread has written, and is
    /// counted in [`TAG_SCRIPTS_WROTE`].
    static BESIDE_WROTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// After the first SCRIPT KILL hook fires, we escalate to `every_line` (Redis `script_lua.c`) so
    /// `pcall` cannot swallow the kill error and spin forever on an outer `while` loop. Of the VM
    /// this thread runs its script in: the shared one, or its own.
    static KILL_HOOK_ESCALATED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the script running on this thread is to be killed: by a `SCRIPT
/// KILL` since it started, for one running beside others; by the request
/// to the script holding the shared VM otherwise.
fn kill_requested() -> bool {
    match BESIDE_KILL_FROM.with(std::cell::Cell::get) {
        Some(from) => BESIDE_KILLS.load(Ordering::SeqCst) != from,
        None => LUA_SCRIPT_KILL_REQUESTED.load(Ordering::SeqCst),
    }
}

/// When each script running beside others started: one entry for each
/// thread that runs them ([`MY_BESIDE_SLOT`]), in ms since
/// [`BESIDE_EPOCH`] plus one, 0 while it runs none, and [`OVER_MARK`] added
/// once the script is counted in [`SCRIPT_BUSY`]. A script is found past
/// `lua-time-limit` by its hook, and by whoever waits for scripts
/// ([`running_script_is_over_its_time_limit`]): one waiting in a long
/// `redis.call` runs no Lua, and its hook does not run.
const BESIDE_SLOTS: usize = 1024;
static BESIDE_STARTED: [AtomicU64; BESIDE_SLOTS] = [const { AtomicU64::new(0) }; BESIDE_SLOTS];
/// Which entries of [`BESIDE_STARTED`] a thread has.
static BESIDE_SLOT_TAKEN: [AtomicBool; BESIDE_SLOTS] =
    [const { AtomicBool::new(false) }; BESIDE_SLOTS];
/// One past the highest entry ever given: the entries a look reads.
static BESIDE_SLOTS_SEEN: AtomicUsize = AtomicUsize::new(0);
const OVER_MARK: u64 = 1 << 63;
/// A thread with no entry (more threads than [`BESIDE_SLOTS`] run such
/// scripts at once): only its hook finds its script past the limit
/// ([`BESIDE_OVER`]).
const NO_SLOT: usize = usize::MAX;
static BESIDE_EPOCH: std::sync::LazyLock<std::time::Instant> =
    std::sync::LazyLock::new(std::time::Instant::now);

/// A thread's entry of [`BESIDE_STARTED`], given back when the thread ends.
struct BesideSlot(usize);

impl Drop for BesideSlot {
    fn drop(&mut self) {
        if self.0 != NO_SLOT {
            BESIDE_STARTED[self.0].store(0, Ordering::SeqCst);
            BESIDE_SLOT_TAKEN[self.0].store(false, Ordering::Release);
        }
    }
}

thread_local! {
    static MY_BESIDE_SLOT: BesideSlot = BesideSlot(take_beside_slot());
}

fn take_beside_slot() -> usize {
    for (at, taken) in BESIDE_SLOT_TAKEN.iter().enumerate() {
        if taken
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            BESIDE_SLOTS_SEEN.fetch_max(at + 1, Ordering::SeqCst);
            return at;
        }
    }
    NO_SLOT
}

fn beside_ms(at: std::time::Instant) -> u64 {
    at.saturating_duration_since(*BESIDE_EPOCH).as_millis() as u64
}

/// Whether the script in entry `slot` of [`BESIDE_STARTED`] has run for
/// longer than `limit` ms at `now_ms`: counted in [`SCRIPT_BUSY`] the first
/// time, once, by whoever finds it, until it ends.
fn beside_entry_over(slot: usize, now_ms: u64, limit: u64) -> bool {
    let entry = &BESIDE_STARTED[slot];
    let started = entry.load(Ordering::Acquire);
    if started == 0 {
        return false;
    }
    if started & OVER_MARK != 0 {
        return true;
    }
    if now_ms.saturating_sub(started - 1) <= limit {
        return false;
    }
    match entry.compare_exchange(
        started,
        started | OVER_MARK,
        Ordering::SeqCst,
        Ordering::Acquire,
    ) {
        Ok(_) => {
            SCRIPT_BUSY.fetch_add(BESIDE_OVER_LIMIT, Ordering::SeqCst);
            true
        }
        // Ended meanwhile (0, or another script's start), or found by
        // another.
        Err(now) => now & OVER_MARK != 0,
    }
}

/// Whether any script running beside others has run longer than `limit`
/// ms: counted as such if so ([`beside_entry_over`]).
fn beside_found_over(limit: u64) -> bool {
    if TAG_SCRIPTS_RUNNING.load(Ordering::SeqCst) == 0 {
        return false;
    }
    let now = beside_ms(std::time::Instant::now());
    (0..BESIDE_SLOTS_SEEN.load(Ordering::SeqCst)).any(|slot| beside_entry_over(slot, now, limit))
}

/// For the script running beside others on this thread, from its hook:
/// whether it has run for longer than `lua-time-limit`. The first time it
/// has, it is counted in [`SCRIPT_BUSY`] until it ends, and every other
/// client's command is answered `BUSY` meanwhile, as for a script that runs
/// alone ([`running_script_is_over_its_time_limit`]).
fn beside_script_over_its_time_limit(now: std::time::Instant) -> bool {
    let limit = LUA_TIME_LIMIT_MS.load(Ordering::Relaxed);
    if limit == 0 {
        return false;
    }
    let slot = MY_BESIDE_SLOT.with(|s| s.0);
    let over = if slot != NO_SLOT {
        beside_entry_over(slot, beside_ms(now), limit)
    } else {
        if BESIDE_OVER.with(std::cell::Cell::get) {
            return true;
        }
        let over = VM_RUN_STARTED
            .with(std::cell::Cell::get)
            .is_some_and(|started| {
                now.duration_since(started) > std::time::Duration::from_millis(limit)
            });
        if over {
            BESIDE_OVER.with(|o| o.set(true));
            SCRIPT_BUSY.fetch_add(BESIDE_OVER_LIMIT, Ordering::SeqCst);
        }
        over
    };
    if over {
        say_over_its_time_limit(limit);
    }
    over
}

/// The log line of a script past `lua-time-limit`, at most every 10 s.
fn say_over_its_time_limit(limit: u64) {
    log_throttled!(
        10,
        crate::loglevel::WARN,
        "A script has run for more than lua-time-limit ({limit} ms): other clients now get \
         BUSY. SCRIPT KILL (or FUNCTION KILL) stops it if it has not written yet; otherwise \
         only SHUTDOWN NOSAVE does"
    );
}

thread_local! {
    /// Populated during `FUNCTION LOAD` via `redis.register_function`.
    static REGISTER_PENDING: RefCell<Vec<Registered>> = const { RefCell::new(Vec::new()) };
    /// Only push to [`REGISTER_PENDING`] while loading a library (not FCALL re-init).
    static IN_FUNCTION_LOAD: RefCell<bool> = const { RefCell::new(false) };
    /// A library that is loaded is being run again, in a VM that has not
    /// run it (see `fcall_inner`): what it registers is callable at once.
    static RERUNNING_LIBRARY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where a function a library registers is kept in the VM's registry.
fn function_key(name: &str) -> String {
    format!("__fn_{name}")
}

/// Where it is kept until the whole library has loaded: a load that fails
/// must leave nothing behind, and above all not a function of the same name
/// from the library it was to replace.
fn pending_function_key(name: &str) -> String {
    format!("__fn_pending_{name}")
}

fn lua_runtime_error<T>(message: &str) -> LuaResult<T> {
    Err(LuaError::RuntimeError(message.to_string()))
}

/// `redis.register_function`, as a library's code sees it while it loads.
///
/// ```text
/// redis.register_function('name', fn)
/// redis.register_function{function_name='name', callback=fn,
///                         description='…', flags={'no-writes', …}}
/// ```
fn register_function(lua: &Lua, args: LuaMultiValue) -> LuaResult<()> {
    let loading = IN_FUNCTION_LOAD.with(|load| *load.borrow());
    let rerunning = RERUNNING_LIBRARY.with(|rerun| rerun.get());
    if !loading && !rerunning {
        return lua_runtime_error(
            "redis.register_function can only be called on FUNCTION LOAD command",
        );
    }
    let args: Vec<LuaValue> = args.into_iter().collect();
    let mut description = None;
    let mut flags: Vec<String> = Vec::new();
    let (name, callback) = match args.as_slice() {
        [LuaValue::Table(named)] => {
            let mut name = None;
            let mut callback = None;
            for pair in named.pairs::<LuaValue, LuaValue>() {
                let (key, value) = pair?;
                let LuaValue::String(key) = key else {
                    return lua_runtime_error(
                        "named argument key given to redis.register_function is not a string",
                    );
                };
                match (key.as_bytes().as_ref(), value) {
                    (b"function_name", LuaValue::String(value)) => name = Some(value),
                    (b"function_name", _) => {
                        return lua_runtime_error(
                            "function_name argument given to redis.register_function must be a string",
                        );
                    }
                    (b"description", LuaValue::String(value)) => {
                        description = Some(value.to_string_lossy());
                    }
                    (b"description", _) => {
                        return lua_runtime_error(
                            "description argument given to redis.register_function must be a string",
                        );
                    }
                    (b"callback", LuaValue::Function(value)) => callback = Some(value),
                    (b"callback", _) => {
                        return lua_runtime_error(
                            "callback argument given to redis.register_function must be a function",
                        );
                    }
                    (b"flags", LuaValue::Table(given)) => {
                        for flag in given.sequence_values::<LuaValue>() {
                            let flag = match flag? {
                                LuaValue::String(flag) => flag.to_string_lossy(),
                                _ => return lua_runtime_error("unknown flag given"),
                            };
                            if !FUNCTION_FLAGS.contains(&flag.as_str()) {
                                return lua_runtime_error("unknown flag given");
                            }
                            if !flags.contains(&flag) {
                                flags.push(flag);
                            }
                        }
                    }
                    (b"flags", _) => {
                        return lua_runtime_error(
                            "flags argument to redis.register_function must be a table representing function flags",
                        );
                    }
                    _ => {
                        return lua_runtime_error(
                            "unknown argument given to redis.register_function",
                        );
                    }
                }
            }
            let Some(name) = name else {
                return lua_runtime_error(
                    "redis.register_function must get a function name argument",
                );
            };
            let Some(callback) = callback else {
                return lua_runtime_error("redis.register_function must get a callback argument");
            };
            (name, callback)
        }
        [_] => {
            return lua_runtime_error(
                "calling redis.register_function with a single argument is only applicable to Lua table (representing named arguments).",
            );
        }
        [name, callback] => {
            let LuaValue::String(name) = name else {
                return lua_runtime_error(
                    "first argument to redis.register_function must be a string",
                );
            };
            let LuaValue::Function(callback) = callback else {
                return lua_runtime_error(
                    "second argument to redis.register_function must be a function",
                );
            };
            (name.clone(), callback.clone())
        }
        _ => return lua_runtime_error("wrong number of arguments to redis.register_function"),
    };

    let name_bytes = name.as_bytes();
    if name_bytes.is_empty()
        || !name_bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
    {
        // The words are Redis's, which says "Library" of a function's name
        // too.
        return lua_runtime_error(
            "Library names can only contain letters, numbers, or underscores(_) and must be at least one character long",
        );
    }
    let name = String::from_utf8_lossy(&name_bytes).into_owned();
    flags.sort_by_key(|flag| FUNCTION_FLAGS.iter().position(|known| known == flag));

    if rerunning {
        return lua.set_named_registry_value(&function_key(&name), callback);
    }
    if REGISTER_PENDING.with(|pending| pending.borrow().iter().any(|other| other.name == name)) {
        return lua_runtime_error("Function already exists in the library");
    }
    lua.set_named_registry_value(&pending_function_key(&name), callback)?;
    REGISTER_PENDING.with(|pending| {
        pending.borrow_mut().push(Registered {
            name,
            description,
            flags,
        })
    });
    Ok(())
}

/// What `new_lua_vm` keeps of the VM's read-only tables, with the VM (its app
/// data).
struct ReadOnly {
    /// A script's environment: the read-only face of the globals.
    env: LuaTable,
    /// Lua's `protect(table)`: the read-only face of a table of the server's.
    /// `protect(table, face)` tells it of a face the server made.
    protect: LuaFunction,
}

impl ReadOnly {
    fn of(lua: &Lua) -> LuaResult<mlua::AppDataRef<'_, ReadOnly>> {
        lua.app_data_ref::<ReadOnly>()
            .ok_or_else(|| LuaError::RuntimeError("the VM has no read-only tables".into()))
    }
}

/// What `cjson`'s settings functions set, kept with the VM (its app data),
/// where no script reads or writes it but through them.
struct CjsonSettings {
    /// The metatable decoded arrays are given while `tag_arrays` is on: it
    /// says `__is_cjson_array`, so that an empty one is encoded as an array.
    /// A script is given a read-only face of it (see `new_lua_vm`).
    array_mt: LuaTable,
    tag_arrays: Cell<bool>,
    encode_max_depth: Cell<i64>,
    decode_max_depth: Cell<i64>,
    encode_invalid_numbers: Cell<bool>,
}

impl CjsonSettings {
    fn of(lua: &Lua) -> LuaResult<mlua::AppDataRef<'_, CjsonSettings>> {
        lua.app_data_ref::<CjsonSettings>()
            .ok_or_else(|| LuaError::RuntimeError("the VM has no cjson settings".into()))
    }
}

/// The tables a library's code runs with: its environment, that table's
/// metatable, and what the metatable points at while the library loads.
///
/// A library is loaded with next to nothing in reach — `redis`, holding
/// `register_function`, `log` and little else — so that loading it cannot
/// touch the dataset or depend on what happens to be there. The functions
/// it registers are then called with everything a script has. Both have to
/// be the same environment, since the functions are closures made while the
/// library loaded: so the environment is an empty table that reads through
/// to one table while a library loads, and to the globals the rest of the
/// time. Nothing is ever written through it.
fn function_environment(lua: &Lua) -> LuaResult<(LuaTable, LuaTable, LuaTable)> {
    const ENV: &str = "__kividb_fn_env";
    const META: &str = "__kividb_fn_env_meta";
    const LOADING: &str = "__kividb_fn_loading";
    if let Ok(env) = lua.named_registry_value::<LuaTable>(ENV) {
        return Ok((
            env,
            lua.named_registry_value(META)?,
            lua.named_registry_value(LOADING)?,
        ));
    }

    let missing = lua.create_function(|_, (_, key): (LuaValue, LuaValue)| -> LuaResult<()> {
        let key = match &key {
            LuaValue::String(key) => key.to_string_lossy(),
            other => format!("{other:?}"),
        };
        lua_runtime_error(&format!(
            "Script attempted to access nonexistent global variable '{key}'"
        ))
    })?;
    let read_only = lua.create_function(|_, _: LuaMultiValue| -> LuaResult<()> {
        lua_runtime_error("Attempt to modify a readonly table")
    })?;
    let guarded = |table: &LuaTable| -> LuaResult<()> {
        let meta = lua.create_table()?;
        meta.raw_set("__index", missing.clone())?;
        meta.raw_set("__newindex", read_only.clone())?;
        table.set_metatable(Some(meta));
        Ok(())
    };

    let everything: LuaTable = lua.named_registry_value("__kividb_redis_inner")?;
    let api = lua.create_table()?;
    for key in [
        "log",
        "LOG_DEBUG",
        "LOG_VERBOSE",
        "LOG_NOTICE",
        "LOG_WARNING",
        "REDIS_VERSION",
        "REDIS_VERSION_NUM",
    ] {
        let value: LuaValue = everything.raw_get(key)?;
        if !value.is_nil() {
            api.raw_set(key, value)?;
        }
    }
    api.raw_set("register_function", lua.create_function(register_function)?)?;
    guarded(&api)?;
    // What a library is given is a face of this table, as a script's
    // `redis` is one (see `new_lua_vm`): a library cannot change what
    // the next one loaded finds.
    let protect = ReadOnly::of(lua)?.protect.clone();
    let api: LuaTable = protect.call(api)?;
    let loading = lua.create_table()?;
    // `server` is the same table as `redis`, as in Valkey.
    loading.raw_set("server", api.clone())?;
    loading.raw_set("redis", api)?;
    guarded(&loading)?;

    let meta = lua.create_table()?;
    meta.raw_set("__index", lua.globals())?;
    meta.raw_set("__newindex", read_only)?;
    let env = lua.create_table()?;
    env.set_metatable(Some(meta.clone()));
    // `_ENV` names this table in a function: `rawset` and `setmetatable`
    // refuse it, and `getmetatable` gives nothing for it.
    protect.call::<()>((lua.globals(), env.clone()))?;

    lua.set_named_registry_value(ENV, env.clone())?;
    lua.set_named_registry_value(META, meta.clone())?;
    lua.set_named_registry_value(LOADING, loading.clone())?;
    Ok((env, meta, loading))
}

/// Run a library's code (its shebang line emptied). As in Redis, it is
/// `user_function`, so that an error names `user_function:<line>`, counted
/// from the shebang line (#1054).
fn run_library_code(lua: &Lua, code: &str) -> LuaResult<()> {
    let (env, meta, loading) = function_environment(lua)?;
    meta.raw_set("__index", loading)?;
    let code = &*with_numeric_loops(lua, code);
    let code = &*super::lua_arg::with_implicit_arg(code);
    let result = table_errors(
        lua.load(code)
            .set_name("=user_function")
            .set_environment(env)
            .exec(),
    );
    meta.raw_set("__index", lua.globals())?;
    result
}

/// [`super::lua_arg::with_numeric_loops`], if the text it gives compiles: if not,
/// the script runs, or is refused, as it was written.
fn with_numeric_loops<'a>(lua: &Lua, source: &'a str) -> std::borrow::Cow<'a, str> {
    use std::borrow::Cow;
    let changed = super::lua_arg::with_numeric_loops(source);
    let compiles = |text: String| lua.load(text).into_function().is_ok();
    match changed {
        Cow::Owned(text) if compiles(text.clone()) || compiles(format!("return {text}")) => {
            Cow::Owned(text)
        }
        _ => Cow::Borrowed(source),
    }
}

/// What a Lua error says, without the traceback and the wrapping.
fn lua_error_message(error: &LuaError) -> String {
    let message = match error {
        LuaError::CallbackError { cause, .. } => return lua_error_message(cause),
        LuaError::RuntimeError(message) => message.clone(),
        LuaError::SyntaxError { message, .. } => message.clone(),
        other => other.to_string(),
    };
    // A table's `err`, or what `error` raised kept with its place
    // (`remember_error_place`): its message. `error` is not there while a
    // library loads, as in Redis, but nothing marked is let out if that
    // changes.
    for mark in [TABLE_ERROR_MARK, PLACE_ERROR_MARK] {
        if let Some((_, _, msg)) = marked_error(&message, mark) {
            return msg.to_string();
        }
    }
    message
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// A step of the collector every [`GC_LOADS`] loads, as Redis's `luaGC`
/// takes one. A load leaves the chunk it ran behind, and the collector left
/// to itself lets a run of loads pile that up: 50,000 small functions held
/// 18.7 MB, of which 14.3 MB was live (what a full collection leaves).
/// Redis steps 50 KB, but a step of Lua 5.4's is of a debt in allocation,
/// not 5.1's: 50 KB left 16.3 MB, [`GC_STEP_KB`] leaves 14.4 MB.
fn gc_after_load(lua: &Lua) {
    if LOADS_SINCE_GC_STEP.fetch_add(1, Ordering::Relaxed) + 1 >= GC_LOADS {
        LOADS_SINCE_GC_STEP.store(0, Ordering::Relaxed);
        let _ = lua.gc_step_kbytes(GC_STEP_KB);
    }
}

/// Loads since the collector was last stepped (see [`gc_after_load`]). Counted
/// from 0 again for a new functions VM: what a VM holds after a run of loads
/// does not depend on how many the VM before it had seen.
static LOADS_SINCE_GC_STEP: AtomicU32 = AtomicU32::new(0);
const GC_LOADS: u32 = 50;
const GC_STEP_KB: i32 = 1000;

/// Run a library as `FUNCTION LOAD` runs it, and return what it registered.
/// The functions are not callable yet: [`commit_registered`] makes them so,
/// [`discard_registered`] forgets them.
fn load_library_code(
    lua: &Lua,
    body: &str,
    time_limit: Option<std::time::Duration>,
) -> Result<Vec<Registered>, String> {
    REGISTER_PENDING.with(|cell| cell.borrow_mut().clear());
    IN_FUNCTION_LOAD.with(|c| *c.borrow_mut() = true);
    if let Some(limit) = time_limit {
        // Loading registers functions; it has no business taking long, and
        // while it runs nothing else does.
        let started = std::time::Instant::now();
        lua.set_hook(
            HookTriggers::new().every_nth_instruction(1000),
            move |_, _| {
                if started.elapsed() > limit {
                    return lua_runtime_error("FUNCTION LOAD timeout");
                }
                Ok(VmState::Continue)
            },
        );
    }
    let result = run_library_code(lua, &strip_shebang_for_lua(body));
    if time_limit.is_some() {
        lua.remove_hook();
        // A VM has one hook: the next script installs its own again.
        lua.remove_app_data::<KillHookInstalled>();
    }
    IN_FUNCTION_LOAD.with(|c| *c.borrow_mut() = false);
    let registered = REGISTER_PENDING.with(|cell| std::mem::take(&mut *cell.borrow_mut()));

    if let Err(error) = result {
        discard_registered(lua, &registered);
        let what = match &error {
            LuaError::SyntaxError { .. } => "Error compiling function",
            _ => "Error registering functions",
        };
        return Err(format!("ERR {what}: {}", lua_error_message(&error)));
    }
    if registered.is_empty() {
        return Err("ERR No functions registered".into());
    }
    Ok(registered)
}

fn discard_registered(lua: &Lua, registered: &[Registered]) {
    for function in registered {
        let _ = lua.unset_named_registry_value(&pending_function_key(&function.name));
    }
}

/// Make the functions a library registered callable, and forget the ones
/// in `replaced` that it did not register again.
fn commit_registered(lua: &Lua, registered: &[Registered], replaced: &[String]) -> LuaResult<()> {
    for old in replaced {
        lua.unset_named_registry_value(&function_key(old))?;
    }
    for function in registered {
        let pending = pending_function_key(&function.name);
        let callback: LuaFunction = lua.named_registry_value(&pending)?;
        lua.set_named_registry_value(&function_key(&function.name), callback)?;
        lua.unset_named_registry_value(&pending)?;
    }
    let mut no_writes = NO_WRITES_FUNCTIONS.write();
    let no_writes = no_writes.get_or_insert_with(Default::default);
    for old in replaced {
        no_writes.remove(old);
    }
    for function in registered {
        if function.flags.iter().any(|flag| flag == "no-writes") {
            no_writes.insert(function.name.clone());
        } else {
            no_writes.remove(&function.name);
        }
    }
    Ok(())
}

/// The `err` of `redis.error_reply(s)`, as Redis's `luaPushErrorBuff` makes
/// it: `-CODE msg` and `CODE msg` keep their code, a message with no space
/// in it (so no code) is given `ERR`, and line breaks at the ends go.
fn error_reply_message(s: &str) -> String {
    let s = s.strip_prefix('-').unwrap_or(s);
    // Empty must still classify as an ERR reply (Tcl `errorrstat ERR`).
    if s.is_empty() {
        return "ERR".to_string();
    }
    match s.split_once(' ') {
        Some((code, msg)) => format!("{code} {}", msg.trim_matches(['\r', '\n'])),
        None => format!("ERR {}", s.trim_matches(['\r', '\n'])),
    }
}

fn sha1_hex(source: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(source.as_bytes());
    format!("{:x}", hasher.finalize())
}

thread_local! {
    /// With the [`Vm::generation`] it was made in: a flush after that
    /// makes it stale, and it is made again when next wanted.
    static LUA: RefCell<Option<(u64, Lua)>> = const { RefCell::new(None) };
    /// This thread's own VM for functions, beside [`LUA`] for scripts.
    static LUA_FUNCTIONS: RefCell<Option<(u64, Lua)>> = const { RefCell::new(None) };
}

/// Clears script evaluation context when leaving `EVAL` / `FCALL`.
struct ClearScriptEval<'a> {
    lua: &'a Lua,
    /// Whether the script's `KEYS` and `ARGV` are big enough to be worth
    /// letting go of now ([`arguments_worth_releasing`]).
    release_arguments: bool,
}

/// Arguments of more than this many bytes are let go of when their script
/// ends; smaller ones stay in `KEYS` and `ARGV` until the next script
/// replaces them, unseen by anyone (#901: replacing them after every script
/// was a tenth of what `return 1` cost).
const RELEASE_ARGUMENTS_BYTES: usize = 4096;

fn arguments_worth_releasing<A: AsRef<[u8]>>(keys: &[A], argv: &[A]) -> bool {
    keys.len() + argv.len() > 64
        || keys
            .iter()
            .chain(argv)
            .map(|a| a.as_ref().len())
            .sum::<usize>()
            > RELEASE_ARGUMENTS_BYTES
}

impl Drop for ClearScriptEval<'_> {
    fn drop(&mut self) {
        REFUSES_WRITES.with(|refuses| refuses.set(false));
        SCRIPT_EVAL.with(|c| {
            *c.borrow_mut() = None;
        });
        put_collector_back(self.lua);
        if !self.release_arguments {
            return;
        }
        // The arguments are let go of. What stands in for them until the
        // next script sets its own is one empty table kept with the VM (in
        // its registry): no script sees it, each being given new tables
        // before it runs. On Lua's stack, in one protected call: through
        // mlua's tables it was a twentieth of what a short script cost.
        //
        // SAFETY: the closure leaves the stack empty, and runs protected.
        let _ = unsafe {
            self.lua.exec_raw::<()>((), |state| {
                use mlua::ffi;
                ffi::lua_checkstack(state, 4);
                ffi::lua_rawgeti(state, ffi::LUA_REGISTRYINDEX, ffi::LUA_RIDX_GLOBALS);
                if ffi::lua_getfield(state, ffi::LUA_REGISTRYINDEX, NO_ARGUMENTS.as_ptr())
                    != ffi::LUA_TTABLE
                {
                    ffi::lua_pop(state, 1);
                    ffi::lua_createtable(state, 0, 0);
                    ffi::lua_pushvalue(state, -1);
                    ffi::lua_setfield(state, ffi::LUA_REGISTRYINDEX, NO_ARGUMENTS.as_ptr());
                }
                for name in [c"KEYS", c"ARGV"] {
                    ffi::lua_pushstring(state, name.as_ptr());
                    ffi::lua_pushvalue(state, -2);
                    // Raw: past the `__newindex` that protects the globals.
                    ffi::lua_rawset(state, -4);
                }
                ffi::lua_settop(state, 0);
            })
        };
    }
}

/// Where in a VM's registry the empty table stands in for `KEYS` and `ARGV`
/// between scripts (see [`ClearScriptEval`]'s `drop`).
const NO_ARGUMENTS: &std::ffi::CStr = c"__kividb_no_arguments";

struct ScriptEval {
    /// Opaque `*mut Ctx` — stored as integer to avoid naming `Ctx`'s lifetime on this struct.
    ctx_addr: usize,
    read_only: bool,
    /// Virtual RESP for nested `redis.call` replies (`redis.setresp`), default 2.
    script_resp: u8,
    /// After a successful mutating `redis.call`, SCRIPT KILL is rejected (UNKILLABLE).
    wrote: bool,
    /// `#!lua flags=allow-oom` — skip maxmemory gate inside `redis.call` (`no-writes` implies this).
    allow_oom: bool,
    /// Source began with `#!` — subject to `min-replicas-to-write` on `redis.call` even for reads.
    had_shebang: bool,
    /// `#!lua flags=no-writes` — exempt from NOREPLICAS on read-only `redis.call`.
    no_writes_flag: bool,
    /// `allow-cross-slot-keys`: in a cluster, `redis.call` may use keys of
    /// other slots than the script's, as long as this node serves them.
    allow_cross_slot: bool,
    /// In a cluster, the slot the script works in: its first key's, from
    /// `KEYS`, or else the first key a `redis.call` used.
    slot: Option<u16>,
    /// The script's `KEYS`, routed with the command that runs it.
    declared: DeclaredKeys,
}

/// Where a running script's `KEYS` are: the arguments of the command that
/// runs it, which outlive its [`ScriptEval`] (cleared by
/// [`ClearScriptEval`] before they go). Kept as a pointer and a length, as
/// `ScriptEval::ctx_addr` is, so that a script pays nothing to keep them;
/// read only by [`script_declares`].
#[derive(Clone, Copy)]
enum DeclaredKeys {
    /// `EVAL`'s and `EVALSHA`'s.
    Borrowed(*const &'static [u8], usize),
    /// `FCALL`'s.
    Owned(*const Vec<u8>, usize),
}

impl DeclaredKeys {
    fn of_eval(keys: &[&[u8]]) -> Self {
        Self::Borrowed(keys.as_ptr().cast(), keys.len())
    }

    fn of_function(keys: &[Vec<u8>]) -> Self {
        Self::Owned(keys.as_ptr(), keys.len())
    }

    fn contains(self, key: &[u8]) -> bool {
        // SAFETY: the keys are alive while the `ScriptEval` that holds this
        // is (see the type).
        match self {
            Self::Borrowed(ptr, len) => {
                unsafe { std::slice::from_raw_parts::<&[u8]>(ptr.cast(), len) }.contains(&key)
            }
            Self::Owned(ptr, len) => unsafe { std::slice::from_raw_parts(ptr, len) }
                .iter()
                .any(|declared| declared.as_slice() == key),
        }
    }
}

thread_local! {
    static SCRIPT_EVAL: RefCell<Option<ScriptEval>> = const { RefCell::new(None) };
    /// The protocol of the client a script command on this thread was sent
    /// by, when its `Ctx` says RESP2 for the commands the script calls
    /// (`lua_vm_blocking`); 0 when the `Ctx`'s own `resp` is the client's.
    static CLIENT_RESP: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// `redis.call`s and `redis.pcall`s made on this thread, ever: what a
    /// script ran is the difference (see [`count_script_commands`]).
    static SCRIPT_CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Run a script for `ctx`'s client, and count the commands it ran as the
/// client's, as Redis counts them (`CLIENT INFO`'s `tot-cmds`): once, when it
/// is over, and only if it ran any.
fn count_script_commands(
    registry: &crate::client_registry::ClientRegistry,
    client_id: u64,
    run: impl FnOnce() -> Vec<u8>,
) -> Vec<u8> {
    let before = SCRIPT_CALLS.get();
    let reply = run();
    let ran = SCRIPT_CALLS.get().wrapping_sub(before);
    if ran > 0 {
        registry.add_commands(client_id, ran);
    }
    reply
}

/// Run `run` (a script command) for a client that speaks `resp`: what the
/// script returns is written in it. The connection loops know the protocol,
/// so the reply needs no lookup in the client registry.
pub(crate) fn with_client_resp<R>(resp: u8, run: impl FnOnce() -> R) -> R {
    struct Restore(u8);
    impl Drop for Restore {
        fn drop(&mut self) {
            CLIENT_RESP.set(self.0);
        }
    }
    let _restore = Restore(CLIENT_RESP.replace(resp));
    run()
}

/// When present, `redis.setresp` overrides [`crate::commands::handler::effective_resp_for_reply`].
pub(crate) fn script_eval_script_resp() -> Option<u8> {
    SCRIPT_EVAL.with(|c| c.borrow().as_ref().map(|s| s.script_resp))
}

#[inline]
pub(crate) fn script_allow_oom() -> bool {
    SCRIPT_EVAL.with(|c| c.borrow().as_ref().is_some_and(|s| s.allow_oom))
}

/// The running script's slot, and whether it may use keys of other slots
/// (see [`ScriptEval::slot`]); `None` outside a script.
pub(crate) fn script_slot() -> Option<(Option<u16>, bool)> {
    SCRIPT_EVAL.with(|c| c.borrow().as_ref().map(|s| (s.slot, s.allow_cross_slot)))
}

/// Whether `key` is one of the running script's `KEYS`; `false` outside a
/// script.
pub(crate) fn script_declares(key: &[u8]) -> bool {
    SCRIPT_EVAL.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|s| s.declared.contains(key))
    })
}

/// Make `slot` the running script's slot, if it has none yet.
pub(crate) fn script_settle_slot(slot: u16) {
    SCRIPT_EVAL.with(|c| {
        if let Some(s) = c.borrow_mut().as_mut() {
            s.slot.get_or_insert(slot);
        }
    });
}

/// The slot of a script's first key, in a cluster: where the command that
/// runs it was routed.
fn first_key_slot(ctx: &Ctx, first_key: Option<&[u8]>) -> Option<u16> {
    if !ctx.cluster.enabled {
        return None;
    }
    first_key.map(crate::cluster::slot::key_hash_slot)
}

/// Redis `min-slaves-to-write` / `min-replicas-to-write` gate for nested `redis.call`.
pub(crate) fn script_min_replicas_gate(ctx: &Ctx<'_>, cmd0: &[u8]) -> Option<Vec<u8>> {
    if ctx.apply_replication || !ctx.repl_state.lacks_good_replicas() {
        return None;
    }
    SCRIPT_EVAL.with(|c| {
        let b = c.borrow();
        let Some(s) = b.as_ref() else {
            return Some(resp_error(replication::NOREPLICAS));
        };
        // A write only by argument (GEORADIUS ... STORE, MIGRATE) counts as a
        // write for the min-replicas gate too, judged by the whole command;
        // `SELECT` does not (`refused_without_replicas`).
        let mut upper = [0u8; 32];
        let name = if cmd0.len() <= 32 {
            for (i, &b) in cmd0.iter().enumerate() {
                upper[i] = b.to_ascii_uppercase();
            }
            std::str::from_utf8(&upper[..cmd0.len()]).unwrap_or("")
        } else {
            ""
        };
        let is_write = replication::refused_without_replicas(name, ctx.cmd.as_slice());
        let block = if s.had_shebang && !s.no_writes_flag {
            true
        } else {
            is_write
        };
        if block {
            Some(resp_error(replication::NOREPLICAS))
        } else {
            None
        }
    })
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LuaVmBusy;

fn try_with_lua<F, R>(vm: Vm, f: F) -> Result<R, LuaVmBusy>
where
    F: FnOnce(&Lua) -> R,
{
    // Same-thread recursion (e.g. redis.call → EVAL): outer hold keeps `EXEC_LUA` set.
    if let Some(p) = EXEC_LUA.with(|c| *c.borrow()) {
        let prev = LUA_HOLD_DEPTH.fetch_add(1, Ordering::SeqCst);
        struct NestedDepth;
        impl Drop for NestedDepth {
            fn drop(&mut self) {
                LUA_HOLD_DEPTH.fetch_sub(1, Ordering::SeqCst);
                // Do not touch [`SCRIPT_BUSY`] here — only the outermost guard in this
                // thread drops it when the Lua VM is truly released (Redis CMD_ALLOW_BUSY relies on
                // other connections still seeing `-BUSY` while nested `redis.call` unwinds).
            }
        }
        let _nested_depth = NestedDepth;
        debug_assert!(prev > 0 || crate::tag_locks::beside_others());
        return Ok(unsafe { f(p.as_ref()) });
    }

    // A script under its tag's lock runs on this thread's own VM, beside the
    // scripts of other threads. The shared VM below is for the scripts that
    // run alone, one at a time, and the functions' VM beside it.
    if crate::tag_locks::beside_others() {
        return Ok(with_this_threads_vm(vm, f));
    }

    // Wait for the script that is running, if one is: scripts take turns.
    let mut guard = loop {
        if let Some(guard) = LUA_VM.try_lock_for(VM_WAIT_SLICE) {
            break guard;
        }
        if running_script_is_over_its_time_limit() {
            return Err(LuaVmBusy);
        }
    };
    let prev = LUA_HOLD_DEPTH.fetch_add(1, Ordering::SeqCst);
    if prev == 0 {
        LUA_SCRIPT_STARTED_MS.store(crate::replication::unix_ms(), Ordering::Relaxed);
        LUA_HOLDER_WROTE.store(false, Ordering::SeqCst);
        SCRIPT_BUSY.fetch_or(VM_HELD, Ordering::SeqCst);
    }
    struct OuterDepth;
    impl Drop for OuterDepth {
        fn drop(&mut self) {
            let p = LUA_HOLD_DEPTH.fetch_sub(1, Ordering::SeqCst);
            if p == 1 {
                SCRIPT_BUSY.fetch_and(!VM_HELD, Ordering::SeqCst);
            }
        }
    }
    let _outer_depth = OuterDepth;

    // A `SCRIPT FLUSH` that found the VM busy left it to be let go of here.
    drop(take_flushed_eval_vm(&mut guard));
    let lua = guard.of(vm).get_or_insert_with(new_lua_vm);
    let nn = std::ptr::NonNull::from(&mut *lua);
    EXEC_LUA.with(|c| {
        *c.borrow_mut() = Some(nn);
    });
    struct ClearExecLua;
    impl Drop for ClearExecLua {
        fn drop(&mut self) {
            EXEC_LUA.with(|c| {
                *c.borrow_mut() = None;
            });
        }
    }
    let _clear_exec = ClearExecLua;

    let started = std::time::Instant::now();
    VM_RUN_STARTED.with(|c| c.set(Some(started)));
    let out = f(lua);
    VM_RUN_STARTED.with(|c| c.set(None));
    LAST_VM_RUN_US.with(|c| c.set(started.elapsed().as_micros() as u64));
    vm.bytes()
        .store(lua.used_memory() as u64, Ordering::Relaxed);
    // Flushed while this script ran: the VM goes now that it has ended, and
    // the next script is given a new one.
    drop(_clear_exec);
    let flushed = take_flushed_eval_vm(&mut guard);
    drop(_outer_depth);
    drop(guard);
    drop(flushed);
    Ok(out)
}

/// `SCRIPT FLUSH`'s part in the VMs: the `EVAL` VM is taken out, for the
/// caller to drop. With a script holding the lock it cannot be: each thread's
/// own VM is then made again when next wanted all the same, and the shared
/// one is let go of when that script ends ([`EVAL_VM_FLUSHED`]).
fn flush_eval_vm() -> Vec<Lua> {
    lua_vms_renew_for_admin(&[Vm::Eval]).unwrap_or_else(|LuaVmBusy| {
        Vm::Eval.generation().fetch_add(1, Ordering::Release);
        EVAL_VM_FLUSHED.store(true, Ordering::Release);
        Vec::new()
    })
}

/// Set by a `SCRIPT FLUSH` that could not take the `EVAL` VM out because a
/// script held the lock: whoever holds the lock next lets go of it.
static EVAL_VM_FLUSHED: AtomicBool = AtomicBool::new(false);

/// The `EVAL` VM, taken out if a flush is owed (see [`EVAL_VM_FLUSHED`]), for
/// the caller to drop.
fn take_flushed_eval_vm(vms: &mut Vms) -> Option<Lua> {
    if !EVAL_VM_FLUSHED.swap(false, Ordering::AcqRel) {
        return None;
    }
    EVAL_VM_BYTES.store(0, Ordering::Relaxed);
    vms.eval.take()
}

/// Scripts running on a VM of their thread's own (`with_this_threads_vm`):
/// for `SCRIPT KILL`, which is told there is nothing to kill otherwise.
static TAG_SCRIPTS_RUNNING: AtomicUsize = AtomicUsize::new(0);

/// Run `f` on this thread's own VM, made the first time it is wanted.
///
/// To a script it is the same VM as any other: the globals and the library
/// tables are read-only to it (see `new_lua_vm`), so it cannot change what
/// the next script on this thread finds, and what it compiles to is kept by
/// each VM for itself. What a script sets through a library's functions stays
/// with the VM for the scripts after it, as in Redis, and here that VM is one
/// thread's: `cjson`'s settings (`encode_max_depth`, `decode_max_depth`,
/// `encode_invalid_numbers`, `decode_array_with_array_mt`) and the state of
/// `math.random`. What it changes of the collector (`collectgarbage`) is put
/// back when it ends ([`put_collector_back`]).
fn with_this_threads_vm<F, R>(vm: Vm, f: F) -> R
where
    F: FnOnce(&Lua) -> R,
{
    // Read before it is counted: a `SCRIPT KILL` that counts it comes after.
    BESIDE_KILL_FROM.with(|from| from.set(Some(BESIDE_KILLS.load(Ordering::SeqCst))));
    TAG_SCRIPTS_RUNNING.fetch_add(1, Ordering::SeqCst);
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            if BESIDE_WROTE.with(|w| w.replace(false)) {
                TAG_SCRIPTS_WROTE.fetch_sub(1, Ordering::SeqCst);
            }
            let slot = MY_BESIDE_SLOT.with(|s| s.0);
            let counted = if slot != NO_SLOT {
                BESIDE_STARTED[slot].swap(0, Ordering::SeqCst) & OVER_MARK != 0
            } else {
                BESIDE_OVER.with(|o| o.replace(false))
            };
            if counted {
                SCRIPT_BUSY.fetch_sub(BESIDE_OVER_LIMIT, Ordering::SeqCst);
            }
            TAG_SCRIPTS_RUNNING.fetch_sub(1, Ordering::SeqCst);
            BESIDE_KILL_FROM.with(|from| from.set(None));
        }
    }
    let _running = Running;

    let which = match vm {
        Vm::Eval => &LUA,
        Vm::Functions => &LUA_FUNCTIONS,
    };
    which.with(|mine| {
        let mut mine = mine.borrow_mut();
        // Made again after `SCRIPT FLUSH` or `FUNCTION FLUSH`, as the shared
        // VMs are: this thread's is let go of when next wanted.
        let generation = vm.generation().load(Ordering::Acquire);
        if mine.as_ref().is_none_or(|(made, _)| *made != generation) {
            *mine = Some((generation, new_lua_vm()));
        }
        let (_, lua) = mine.as_mut().expect("made above");
        // For a script the script calls (`redis.call('EVALSHA', …)`).
        let nn = std::ptr::NonNull::from(&mut *lua);
        EXEC_LUA.with(|c| {
            *c.borrow_mut() = Some(nn);
        });
        struct ClearExecLua;
        impl Drop for ClearExecLua {
            fn drop(&mut self) {
                EXEC_LUA.with(|c| {
                    *c.borrow_mut() = None;
                });
            }
        }
        let _clear_exec = ClearExecLua;

        let started = std::time::Instant::now();
        // For whoever waits for scripts to find it past its time limit
        // without its hook.
        let slot = MY_BESIDE_SLOT.with(|s| s.0);
        if slot != NO_SLOT {
            BESIDE_STARTED[slot].store(beside_ms(started) + 1, Ordering::SeqCst);
        }
        VM_RUN_STARTED.with(|c| c.set(Some(started)));
        let out = f(lua);
        VM_RUN_STARTED.with(|c| c.set(None));
        LAST_VM_RUN_US.with(|c| c.set(started.elapsed().as_micros() as u64));
        out
    })
}

thread_local! {
    /// How long the last script this thread ran spent in the VM, in µs.
    static LAST_VM_RUN_US: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// When the script this thread is running started, while it runs.
    static VM_RUN_STARTED: std::cell::Cell<Option<std::time::Instant>> =
        const { std::cell::Cell::new(None) };
    /// When [`keep_the_runtime_listening`] may next wake a worker.
    static NEXT_NUDGE: std::cell::Cell<Option<std::time::Instant>> =
        const { std::cell::Cell::new(None) };
}

/// A script that has run this long on a tokio worker has other connections
/// waiting on it (see [`keep_the_runtime_listening`]).
const NUDGE_AFTER: std::time::Duration = std::time::Duration::from_millis(5);
/// How often, after that, another worker is woken.
const NUDGE_EVERY: std::time::Duration = std::time::Duration::from_millis(10);

/// Called from the script hook. A script that has shown itself quick runs on
/// the tokio worker that read it (`lua_vm_blocking`), and one that turns out
/// not to be holds that worker. If the worker had last been the one waiting
/// on the sockets, nobody is any more: the other workers sleep until they are
/// woken, and every connection goes unanswered — not told `BUSY`, not able to
/// `SCRIPT KILL` the script — until it ends, however long that is. So while
/// a script runs long, another worker is woken now and then, by a task sent
/// from outside the workers (sent from here, it would wait behind the script
/// on this worker's own queue); woken, it takes over the sockets. io_uring
/// workers each run on their own and have nothing to hand over.
fn keep_the_runtime_listening() {
    let Some(started) = VM_RUN_STARTED.with(|c| c.get()) else {
        return;
    };
    let now = std::time::Instant::now();
    if now.duration_since(started) < NUDGE_AFTER
        || NEXT_NUDGE.with(|c| c.get()).is_some_and(|next| now < next)
    {
        return;
    }
    NEXT_NUDGE.with(|c| c.set(Some(now + NUDGE_EVERY)));
    if let Ok(handle) = tokio::runtime::Handle::try_current()
        && handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
    {
        let remote = handle.clone();
        crate::cpus::spawn_blocking_on(&handle, move || {
            remote.spawn(async {});
        });
    }
}

/// How long the script this thread has just run spent running — not waiting
/// for its turn, the gate or the VM — and zero if it never reached the VM.
/// Read once: it is cleared.
pub(crate) fn take_last_vm_run_us() -> u64 {
    LAST_VM_RUN_US.with(|c| c.replace(0))
}

pub(crate) fn lua_time_limit_ms() -> u64 {
    LUA_TIME_LIMIT_MS.load(Ordering::Relaxed)
}

pub(crate) fn lua_time_limit_ms_set(ms: u64) {
    LUA_TIME_LIMIT_MS.store(ms, Ordering::Relaxed);
}

/// Whether the running script's writes are refused for memory: it started
/// with memory over the limit and has had none let through yet.
#[inline]
pub(crate) fn script_refuses_writes() -> bool {
    REFUSES_WRITES.with(std::cell::Cell::get)
}

thread_local! {
    /// The running script's writes are refused for memory: memory was over
    /// the limit, room made, when it started (`eviction::oom_at_start`), and
    /// no write of it has been let through yet (Redis's `SCRIPT_WRITE_DIRTY`
    /// unset). Set as the script starts, cleared at its first write let
    /// through and when it ends.
    static REFUSES_WRITES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The running script's write was let through (see
/// [`script_refuses_writes`]).
#[inline]
pub(crate) fn script_mark_write_dirty() {
    REFUSES_WRITES.with(|refuses| refuses.set(false));
}

/// The refusal of a script that may write, started with memory over the
/// limit (`eviction::oom_at_start`). As Redis answers it: with the plain
/// OOM error where the script is the command, refused before it runs; with
/// the flag named inside a transaction, where it is not.
fn refused_for_memory() -> String {
    crate::eviction::refused_in_script(
        crate::RUNTIME_MAXMEMORY.load(std::sync::atomic::Ordering::Relaxed),
    );
    if !crate::lazyfree::in_exec() {
        "OOM command not allowed when used memory > 'maxmemory'.".into()
    } else {
        "OOM allow-oom flag is not set on the script, can not run it when used memory > 'maxmemory'"
            .into()
    }
}

/// Called after a successful mutating command executed from `redis.call`.
pub(crate) fn script_note_successful_write() {
    SCRIPT_EVAL.with(|c| {
        if let Some(ref mut se) = *c.borrow_mut() {
            se.wrote = true;
        }
    });
    // For `SCRIPT KILL`, from elsewhere: the script holding the shared VM,
    // or one running beside others on its thread's own.
    if EXEC_LUA.with(|c| c.borrow().is_some()) {
        if BESIDE_KILL_FROM.with(std::cell::Cell::get).is_some() {
            if !BESIDE_WROTE.with(|w| w.replace(true)) {
                TAG_SCRIPTS_WROTE.fetch_add(1, Ordering::SeqCst);
            }
        } else {
            LUA_HOLDER_WROTE.store(true, Ordering::SeqCst);
        }
    }
}

/// Commands that run or compile the Lua VM for long stretches — must not block a Tokio worker
/// (see `crate::lua_vm_blocking`).
#[cfg(feature = "lua")]
pub(crate) fn lua_command_runs_long_sync_vm(cmd: &[&[u8]]) -> bool {
    if cmd.is_empty() {
        return false;
    }
    let name = cmd[0];
    if name.eq_ignore_ascii_case(b"EVAL")
        || name.eq_ignore_ascii_case(b"EVALSHA")
        || name.eq_ignore_ascii_case(b"EVAL_RO")
        || name.eq_ignore_ascii_case(b"EVALSHA_RO")
    {
        return true;
    }
    if name.eq_ignore_ascii_case(b"FCALL") || name.eq_ignore_ascii_case(b"FCALL_RO") {
        return true;
    }
    name.eq_ignore_ascii_case(b"FUNCTION") && cmd.len() >= 2 && cmd[1].eq_ignore_ascii_case(b"LOAD")
}

/// Called before every command. While another client's script holds the
/// shared VM, this waits for it to finish — a script is one step, as far as
/// everybody else is concerned — and returns false. It returns true,
/// meaning "reply `-BUSY`", once a script has been running for longer than
/// `lua-time-limit`: that one, or one running beside others (which nothing
/// waits for here: a command waits for it only if it needs its keys, or the
/// gate alone).
///
/// With no script running past its limit or holding the shared VM —
/// nearly always — it is one atomic load.
pub(crate) fn lua_server_busy_for_command(cmd: &[&[u8]]) -> bool {
    // Pair with SeqCst stores in `try_with_lua`: Relaxed loads could miss the busy transition on weak memory models.
    if SCRIPT_BUSY.load(Ordering::Acquire) == 0 {
        return false;
    }
    // The script's own `redis.call`s, on the thread that is running it.
    if SCRIPT_EVAL.with(|c| c.borrow().is_some()) || EXEC_LUA.with(|c| c.borrow().is_some()) {
        return false;
    }
    // A command on a thread that holds the command gate already is part of
    // what holds it: a transaction's, or a turn of the master's stream on a
    // replica, which applies its writes beside the read-only scripts of the
    // replica's clients that run beside others, whatever their time.
    if !crate::command_gate::closes_here() {
        return false;
    }
    if lua_command_allowed_while_busy(cmd) {
        return false;
    }
    // The VM's lock is released exactly when the script ends, so waiting for
    // it — and letting go of it at once — is waiting for the script.
    loop {
        if running_script_is_over_its_time_limit() {
            return true;
        }
        if SCRIPT_BUSY.load(Ordering::Acquire) & VM_HELD == 0 {
            return false;
        }
        if LUA_VM.try_lock_for(VM_WAIT_SLICE).is_some() {
            return false;
        }
    }
}

fn lua_command_allowed_while_busy(cmd: &[&[u8]]) -> bool {
    if cmd.is_empty() {
        return false;
    }
    let name = cmd[0];
    if name.eq_ignore_ascii_case(b"SCRIPT")
        && cmd.len() >= 2
        && cmd[1].eq_ignore_ascii_case(b"KILL")
    {
        return true;
    }
    // Redis functions path: `FUNCTION KILL` / `FUNCTION STATS` use CMD_ALLOW_BUSY (see Redis commands.def).
    if name.eq_ignore_ascii_case(b"FUNCTION")
        && cmd.len() >= 2
        && (cmd[1].eq_ignore_ascii_case(b"KILL") || cmd[1].eq_ignore_ascii_case(b"STATS"))
    {
        return true;
    }
    if name.eq_ignore_ascii_case(b"SHUTDOWN") {
        return true;
    }
    false
}

/// Shared by `SCRIPT KILL` and `FUNCTION KILL`.
/// The function that is running, if one is: its name and the command that
/// called it. (A script run with `EVAL` is not one.)
static RUNNING_FUNCTION: parking_lot::Mutex<Option<(String, Vec<Vec<u8>>)>> =
    parking_lot::Mutex::new(None);

const BUSY_WITH_SCRIPT: &str =
    "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.";
const BUSY_WITH_FUNCTION: &str =
    "BUSY Redis is busy running a script. You can only call FUNCTION KILL or SHUTDOWN NOSAVE.";
/// `SCRIPT KILL` or `FUNCTION KILL` with nothing running.
const NOT_BUSY: &str = "NOTBUSY No scripts in execution right now.";
/// `SCRIPT KILL` of a script that has written.
const UNKILLABLE: &str =
    "UNKILLABLE Sorry the script already executed write commands against the dataset.";

/// The `BUSY` reply to a command refused while a script runs: it names the
/// command that stops what is running, `FUNCTION KILL` for a function and
/// `SCRIPT KILL` for a script, as Redis's does.
pub(crate) fn busy_reply() -> Vec<u8> {
    if RUNNING_FUNCTION.lock().is_some() {
        resp_error(BUSY_WITH_FUNCTION)
    } else {
        resp_error(BUSY_WITH_SCRIPT)
    }
}

/// Whether `source` compiles, as `SCRIPT LOAD` asks before it keeps a
/// script: Redis compiles it there and refuses one that does not. Checked
/// in a VM of its own, so that a script running in the shared one is not
/// waited for. As `EVAL` runs it: an expression (`1 + 1`) is taken too.
fn script_compiles(source: &str) -> Result<(), String> {
    let (body, _) = preprocess_eval_script(source).map_err(|e| format!("ERR {e}"))?;
    let lua = Lua::new();
    let body = &*with_numeric_loops(&lua, body);
    let body = &*super::lua_arg::with_implicit_arg(body);
    if lua
        .load(format!("return {body}"))
        .set_name("=user_script")
        .into_function()
        .is_ok()
    {
        return Ok(());
    }
    match lua.load(body).set_name("=user_script").into_function() {
        Ok(_) => Ok(()),
        Err(LuaError::SyntaxError { message, .. }) => Err(format!(
            "ERR Error compiling script (new function): {message}"
        )),
        Err(e) => Err(format!("ERR Error compiling script (new function): {e}")),
    }
}

/// `SCRIPT KILL` (`function == false`) or `FUNCTION KILL`: each stops what
/// its own kind of call started, and is refused while the other kind runs.
fn kill_running(function: bool) -> Vec<u8> {
    // Scripts running under a tag's lock, each on its thread's VM, are all
    // told: there is no saying which of them the caller means. Those that
    // have written carry on, as ever; if every one has, nothing is killed,
    // and the answer says so, as for a script that runs alone.
    if !function
        && LUA_HOLD_DEPTH.load(Ordering::SeqCst) == 0
        && TAG_SCRIPTS_RUNNING.load(Ordering::SeqCst) > 0
    {
        if TAG_SCRIPTS_RUNNING.load(Ordering::SeqCst) <= TAG_SCRIPTS_WROTE.load(Ordering::SeqCst) {
            return resp_error(UNKILLABLE);
        }
        BESIDE_KILLS.fetch_add(1, Ordering::SeqCst);
        return resp_simple("OK");
    }
    if LUA_HOLD_DEPTH.load(Ordering::SeqCst) == 0 {
        return resp_error(NOT_BUSY);
    }
    match (function, RUNNING_FUNCTION.lock().is_some()) {
        (false, true) => resp_error(BUSY_WITH_FUNCTION),
        (true, false) => resp_error(BUSY_WITH_SCRIPT),
        _ => dispatch_lua_script_kill(),
    }
}

fn dispatch_lua_script_kill() -> Vec<u8> {
    if LUA_HOLD_DEPTH.load(Ordering::SeqCst) == 0 {
        return resp_error(NOT_BUSY);
    }
    if LUA_HOLDER_WROTE.load(Ordering::SeqCst) {
        return resp_error(UNKILLABLE);
    }
    LUA_SCRIPT_KILL_REQUESTED.store(true, Ordering::SeqCst);
    resp_simple("OK")
}

// ─────────────────────────── MessagePack helpers ────────────────────────────

/// Encode a single Lua value as MessagePack bytes appended to `buf`.
/// `depth` limits TABLE nesting to 16 levels (circular reference safety).
/// Scalars are always serialised regardless of depth.
fn msgpack_encode(val: &LuaValue, buf: &mut Vec<u8>, depth: u32) {
    match val {
        LuaNil => buf.push(0xc0),
        LuaValue::Boolean(false) => buf.push(0xc2),
        LuaValue::Boolean(true) => buf.push(0xc3),
        LuaValue::Integer(n) => msgpack_encode_int(*n, buf),
        // As Redis's cmsgpack (#747): a number with an integer value is
        // written as an integer (`10 / 2` is 5, not 5.0), and a float a
        // 32-bit one holds exactly as one.
        LuaValue::Number(f) if (-TWO_TO_63..TWO_TO_63).contains(f) && f.trunc() == *f => {
            msgpack_encode_int(*f as i64, buf)
        }
        LuaValue::Number(f) if f64::from(*f as f32) == *f => {
            buf.push(0xca);
            buf.extend_from_slice(&(*f as f32).to_bits().to_be_bytes());
        }
        LuaValue::Number(f) => {
            buf.push(0xcb);
            buf.extend_from_slice(&f.to_bits().to_be_bytes());
        }
        LuaValue::String(s) => msgpack_encode_str(s.as_bytes().as_ref(), buf),
        LuaValue::Table(t) => {
            if depth >= 16 {
                buf.push(0xc0); // depth limit reached: encode as nil
            } else {
                msgpack_encode_table(t, buf, depth);
            }
        }
        _ => buf.push(0xc0),
    }
}

fn msgpack_encode_int(n: i64, buf: &mut Vec<u8>) {
    if n >= 0 {
        let u = n as u64;
        if u <= 127 {
            buf.push(u as u8);
        } else if u <= 0xFF {
            buf.extend_from_slice(&[0xcc, u as u8]);
        } else if u <= 0xFFFF {
            buf.push(0xcd);
            buf.extend_from_slice(&(u as u16).to_be_bytes());
        } else if u <= 0xFFFF_FFFF {
            buf.push(0xce);
            buf.extend_from_slice(&(u as u32).to_be_bytes());
        } else {
            buf.push(0xcf);
            buf.extend_from_slice(&u.to_be_bytes());
        }
    } else {
        if n >= -32 {
            buf.push((0x100u32 as i64 + n) as u8); // negative fixint
        } else if n >= -128 {
            buf.extend_from_slice(&[0xd0, n as i8 as u8]);
        } else if n >= -32768 {
            buf.push(0xd1);
            buf.extend_from_slice(&(n as i16).to_be_bytes());
        } else if n >= -2_147_483_648 {
            buf.push(0xd2);
            buf.extend_from_slice(&(n as i32).to_be_bytes());
        } else {
            buf.push(0xd3);
            buf.extend_from_slice(&n.to_be_bytes());
        }
    }
}

fn cmp_msgpack_map_key(a: &LuaValue, b: &LuaValue) -> std::cmp::Ordering {
    use LuaValue::*;
    match (a, b) {
        (Integer(i), Integer(j)) => i.cmp(j),
        (Integer(_), _) => std::cmp::Ordering::Less,
        (_, Integer(_)) => std::cmp::Ordering::Greater,
        // LuaJIT's cmsgpack encodes map keys in hash-table order; reverse lexicographic
        // matches the Redis reference output for typical `{x=..., y=...}` tables.
        (String(sa), String(sb)) => sb.as_bytes().cmp(&sa.as_bytes()),
        (String(_), _) => std::cmp::Ordering::Less,
        (_, String(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    }
}

fn msgpack_encode_str(s: &[u8], buf: &mut Vec<u8>) {
    let len = s.len();
    if len <= 31 {
        buf.push(0xa0 | len as u8);
    } else if len <= 0xFF {
        buf.extend_from_slice(&[0xd9, len as u8]);
    } else if len <= 0xFFFF {
        buf.push(0xda);
        buf.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        buf.push(0xdb);
        buf.extend_from_slice(&(len as u32).to_be_bytes());
    }
    buf.extend_from_slice(s);
}

fn msgpack_encode_table(t: &LuaTable, buf: &mut Vec<u8>, depth: u32) {
    let seq_len = t.raw_len();
    // Collect all key-value pairs.
    let mut pairs: Vec<(LuaValue, LuaValue)> = t
        .clone()
        .pairs::<LuaValue, LuaValue>()
        .filter_map(|r| r.ok())
        .collect();
    pairs.sort_by(|(k1, _), (k2, _)| cmp_msgpack_map_key(k1, k2));
    let total = pairs.len();

    // Treat table as array if all keys are consecutive integers 1..seq_len.
    let is_array = seq_len > 0
        && total == seq_len
        && pairs
            .iter()
            .all(|(k, _)| matches!(k, LuaValue::Integer(n) if *n >= 1 && *n as usize <= seq_len));

    if is_array {
        if seq_len <= 15 {
            buf.push(0x90 | seq_len as u8);
        } else if seq_len <= 0xFFFF {
            buf.push(0xdc);
            buf.extend_from_slice(&(seq_len as u16).to_be_bytes());
        } else {
            buf.push(0xdd);
            buf.extend_from_slice(&(seq_len as u32).to_be_bytes());
        }
        for i in 1..=seq_len {
            let v = t.get::<LuaValue>(i as i64).unwrap_or(LuaNil);
            msgpack_encode(&v, buf, depth + 1);
        }
    } else {
        if total <= 15 {
            buf.push(0x80 | total as u8);
        } else if total <= 0xFFFF {
            buf.push(0xde);
            buf.extend_from_slice(&(total as u16).to_be_bytes());
        } else {
            buf.push(0xdf);
            buf.extend_from_slice(&(total as u32).to_be_bytes());
        }
        for (k, v) in &pairs {
            msgpack_encode(k, buf, depth + 1);
            msgpack_encode(v, buf, depth + 1);
        }
    }
}

/// How deep a MessagePack value may nest to be decoded.
const MSGPACK_DECODE_DEPTH_MAX: u32 = 256;

/// Decode one MessagePack value from `buf` starting at index 0.
/// Returns `(LuaValue, bytes_consumed)`.
fn msgpack_decode(lua: &Lua, buf: &[u8], depth: u32) -> LuaResult<(LuaValue, usize)> {
    // Each level is a call: without a limit, a string of nested one-element
    // arrays runs the thread out of stack, which takes the server down.
    if depth >= MSGPACK_DECODE_DEPTH_MAX {
        return Err(LuaError::RuntimeError("msgpack: nested too deeply".into()));
    }
    if buf.is_empty() {
        return Err(LuaError::RuntimeError(
            "msgpack: unexpected end of data".into(),
        ));
    }
    let b = buf[0];
    match b {
        // positive fixint
        0x00..=0x7f => Ok((LuaValue::Integer(b as i64), 1)),
        // fixmap
        0x80..=0x8f => {
            let count = (b & 0x0f) as usize;
            msgpack_decode_map(lua, buf, 1, count, depth)
        }
        // fixarray
        0x90..=0x9f => {
            let count = (b & 0x0f) as usize;
            msgpack_decode_array(lua, buf, 1, count, depth)
        }
        // fixstr
        0xa0..=0xbf => {
            let len = (b & 0x1f) as usize;
            let end = 1 + len;
            if buf.len() < end {
                return Err(LuaError::RuntimeError("msgpack: truncated string".into()));
            }
            Ok((LuaValue::String(lua.create_string(&buf[1..end])?), end))
        }
        0xc0 => Ok((LuaNil, 1)),
        0xc2 => Ok((LuaValue::Boolean(false), 1)),
        0xc3 => Ok((LuaValue::Boolean(true), 1)),
        // float32
        0xca => {
            if buf.len() < 5 {
                return Err(LuaError::RuntimeError("msgpack: truncated float32".into()));
            }
            let bits = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]);
            Ok((LuaValue::Number(f32::from_bits(bits) as f64), 5))
        }
        // float64
        0xcb => {
            if buf.len() < 9 {
                return Err(LuaError::RuntimeError("msgpack: truncated float64".into()));
            }
            let bits = u64::from_be_bytes([
                buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7], buf[8],
            ]);
            Ok((LuaValue::Number(f64::from_bits(bits)), 9))
        }
        // uint8
        0xcc => {
            if buf.len() < 2 {
                return Err(LuaError::RuntimeError("msgpack: truncated uint8".into()));
            }
            Ok((LuaValue::Integer(buf[1] as i64), 2))
        }
        // uint16
        0xcd => {
            if buf.len() < 3 {
                return Err(LuaError::RuntimeError("msgpack: truncated uint16".into()));
            }
            Ok((
                LuaValue::Integer(u16::from_be_bytes([buf[1], buf[2]]) as i64),
                3,
            ))
        }
        // uint32
        0xce => {
            if buf.len() < 5 {
                return Err(LuaError::RuntimeError("msgpack: truncated uint32".into()));
            }
            Ok((
                LuaValue::Integer(u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as i64),
                5,
            ))
        }
        // uint64
        0xcf => {
            if buf.len() < 9 {
                return Err(LuaError::RuntimeError("msgpack: truncated uint64".into()));
            }
            let v = u64::from_be_bytes([
                buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7], buf[8],
            ]);
            Ok((LuaValue::Integer(v as i64), 9))
        }
        // int8
        0xd0 => {
            if buf.len() < 2 {
                return Err(LuaError::RuntimeError("msgpack: truncated int8".into()));
            }
            Ok((LuaValue::Integer(buf[1] as i8 as i64), 2))
        }
        // int16
        0xd1 => {
            if buf.len() < 3 {
                return Err(LuaError::RuntimeError("msgpack: truncated int16".into()));
            }
            Ok((
                LuaValue::Integer(i16::from_be_bytes([buf[1], buf[2]]) as i64),
                3,
            ))
        }
        // int32
        0xd2 => {
            if buf.len() < 5 {
                return Err(LuaError::RuntimeError("msgpack: truncated int32".into()));
            }
            Ok((
                LuaValue::Integer(i32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as i64),
                5,
            ))
        }
        // int64
        0xd3 => {
            if buf.len() < 9 {
                return Err(LuaError::RuntimeError("msgpack: truncated int64".into()));
            }
            Ok((
                LuaValue::Integer(i64::from_be_bytes([
                    buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7], buf[8],
                ])),
                9,
            ))
        }
        // str8
        0xd9 => {
            if buf.len() < 2 {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated str8 header".into(),
                ));
            }
            let len = buf[1] as usize;
            let end = 2 + len;
            if buf.len() < end {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated str8 body".into(),
                ));
            }
            Ok((LuaValue::String(lua.create_string(&buf[2..end])?), end))
        }
        // str16
        0xda => {
            if buf.len() < 3 {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated str16 header".into(),
                ));
            }
            let len = u16::from_be_bytes([buf[1], buf[2]]) as usize;
            let end = 3 + len;
            if buf.len() < end {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated str16 body".into(),
                ));
            }
            Ok((LuaValue::String(lua.create_string(&buf[3..end])?), end))
        }
        // str32
        0xdb => {
            if buf.len() < 5 {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated str32 header".into(),
                ));
            }
            let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
            let end = 5 + len;
            if buf.len() < end {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated str32 body".into(),
                ));
            }
            Ok((LuaValue::String(lua.create_string(&buf[5..end])?), end))
        }
        // array16
        0xdc => {
            if buf.len() < 3 {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated array16 header".into(),
                ));
            }
            let count = u16::from_be_bytes([buf[1], buf[2]]) as usize;
            msgpack_decode_array(lua, buf, 3, count, depth)
        }
        // array32
        0xdd => {
            if buf.len() < 5 {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated array32 header".into(),
                ));
            }
            let count = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
            msgpack_decode_array(lua, buf, 5, count, depth)
        }
        // map16
        0xde => {
            if buf.len() < 3 {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated map16 header".into(),
                ));
            }
            let count = u16::from_be_bytes([buf[1], buf[2]]) as usize;
            msgpack_decode_map(lua, buf, 3, count, depth)
        }
        // map32
        0xdf => {
            if buf.len() < 5 {
                return Err(LuaError::RuntimeError(
                    "msgpack: truncated map32 header".into(),
                ));
            }
            let count = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
            msgpack_decode_map(lua, buf, 5, count, depth)
        }
        // negative fixint
        0xe0..=0xff => Ok((LuaValue::Integer(b as i8 as i64), 1)),
        _ => Err(LuaError::RuntimeError(format!(
            "msgpack: unknown type byte 0x{b:02x}"
        ))),
    }
}

fn msgpack_decode_array(
    lua: &Lua,
    buf: &[u8],
    mut pos: usize,
    count: usize,
    depth: u32,
) -> LuaResult<(LuaValue, usize)> {
    let t = lua.create_table()?;
    for i in 1..=count {
        let (v, consumed) = msgpack_decode(lua, &buf[pos..], depth + 1)?;
        t.set(i, v)?;
        pos += consumed;
    }
    Ok((LuaValue::Table(t), pos))
}

fn msgpack_decode_map(
    lua: &Lua,
    buf: &[u8],
    mut pos: usize,
    count: usize,
    depth: u32,
) -> LuaResult<(LuaValue, usize)> {
    let t = lua.create_table()?;
    for _ in 0..count {
        let (k, kc) = msgpack_decode(lua, &buf[pos..], depth + 1)?;
        pos += kc;
        let (v, vc) = msgpack_decode(lua, &buf[pos..], depth + 1)?;
        pos += vc;
        match k {
            LuaNil => {} // skip nil keys
            _ => t.set(k, v)?,
        }
    }
    Ok((LuaValue::Table(t), pos))
}

fn lua_value_to_bytes(val: &LuaValue) -> LuaResult<Vec<u8>> {
    match val {
        LuaValue::String(s) => Ok(s.as_bytes().to_vec()),
        _ => Err(LuaError::RuntimeError(
            "cmsgpack: expected binary string".into(),
        )),
    }
}

// ─────────────────────────────────────────────────────────────────────────────

fn new_lua_vm() -> Lua {
    let lua = Lua::new();

    let redis_table = lua.create_table().unwrap();

    let status_reply = lua
        .create_function(|lua, s: String| {
            let t = lua.create_table()?;
            t.set("ok", s)?;
            Ok(LuaValue::Table(t))
        })
        .unwrap();
    redis_table.set("status_reply", status_reply).unwrap();

    let error_reply = lua
        .create_function(|lua, s: String| {
            let t = lua.create_table()?;
            t.set("err", error_reply_message(&s))?;
            Ok(LuaValue::Table(t))
        })
        .unwrap();
    redis_table.set("error_reply", error_reply).unwrap();

    redis_table.set("LOG_DEBUG", 0i64).unwrap();
    redis_table.set("LOG_VERBOSE", 1i64).unwrap();
    redis_table.set("LOG_NOTICE", 2i64).unwrap();
    redis_table.set("LOG_WARNING", 3i64).unwrap();
    // The version `INFO` reports, as a string and as 0x00MMmmpp.
    redis_table.set("REDIS_VERSION", "8.10.0").unwrap();
    redis_table
        .set("REDIS_VERSION_NUM", (8i64 << 16) | (10 << 8))
        .unwrap();

    // To the server's log, at Redis's level for it; it did nothing (#154).
    let log_fn = lua
        .create_function(|_, args: LuaMultiValue| {
            let mut args = args.into_iter();
            let (Some(level), Some(first)) = (args.next(), args.next()) else {
                return Err(LuaError::RuntimeError(
                    "redis.log() requires two arguments or more.".into(),
                ));
            };
            let level = match level {
                LuaValue::Integer(0) => crate::loglevel::DEBUG,
                LuaValue::Integer(1) => crate::loglevel::VERBOSE,
                LuaValue::Integer(2) => crate::loglevel::INFO,
                LuaValue::Integer(3) => crate::loglevel::WARN,
                LuaValue::Number(n) if n.fract() == 0.0 && (0.0..=3.0).contains(&n) => [
                    crate::loglevel::DEBUG,
                    crate::loglevel::VERBOSE,
                    crate::loglevel::INFO,
                    crate::loglevel::WARN,
                ][n as usize],
                _ => return Err(LuaError::RuntimeError("Invalid debug level.".into())),
            };
            if !crate::loglevel::enabled(level) {
                return Ok(());
            }
            // The arguments joined by spaces, as Redis writes them.
            let text = |value: LuaValue| match value {
                LuaValue::String(s) => s.to_string_lossy().to_string(),
                LuaValue::Integer(n) => n.to_string(),
                LuaValue::Number(n) => n.to_string(),
                LuaValue::Boolean(b) => b.to_string(),
                LuaValue::Nil => "nil".into(),
                other => other.type_name().to_string(),
            };
            let line: Vec<String> = std::iter::once(first).chain(args).map(text).collect();
            crate::log_at!(level, "{}", line.join(" "));
            Ok(())
        })
        .unwrap();
    redis_table.set("log", log_fn).unwrap();

    // Before Redis 7, how a script asked to be replicated as its effects:
    // here every script is, so it is true, as in Redis 7 (#154). A script
    // that opens with it failed before doing anything.
    let replicate_commands = lua.create_function(|_, _: LuaMultiValue| Ok(true)).unwrap();
    redis_table
        .set("replicate_commands", replicate_commands)
        .unwrap();
    redis_table.set("REPL_NONE", 0i64).unwrap();
    redis_table.set("REPL_AOF", 1i64).unwrap();
    redis_table.set("REPL_SLAVE", 2i64).unwrap();
    redis_table.set("REPL_REPLICA", 2i64).unwrap();
    redis_table.set("REPL_ALL", 3i64).unwrap();
    // What a script's writes go to: everything, which is what KiviDB does.
    // Keeping them from the AOF or the replicas is not supported, and is
    // refused rather than ignored.
    let set_repl = lua
        .create_function(|_, flags: LuaValue| match flags {
            LuaValue::Integer(3) => Ok(()),
            LuaValue::Number(3.0) => Ok(()),
            LuaValue::Integer(0..=2) | LuaValue::Number(_) => Err(LuaError::RuntimeError(
                "redis.set_repl() other than REDIS.REPL_ALL is not supported by KiviDB".into(),
            )),
            _ => Err(LuaError::RuntimeError(
                "Invalid replication flags. Use REPL_AOF, REPL_REPLICA, REPL_ALL or REPL_NONE."
                    .into(),
            )),
        })
        .unwrap();
    redis_table.set("set_repl", set_repl).unwrap();

    let placeholder = lua
        .create_function(|_, _: LuaMultiValue| {
            Err::<LuaValue, _>(LuaError::RuntimeError(
                "redis.call called outside EVAL context".into(),
            ))
        })
        .unwrap();
    redis_table.set("call", placeholder.clone()).unwrap();
    redis_table.set("pcall", placeholder).unwrap();

    // Valkey's scripts say `server` for what Redis's say `redis`: the same
    // table under both names, so that what is installed in one later
    // (`call`, `pcall`, `sha1hex`, ...) is in the other. The name and
    // version constants are Redis's: this is not Valkey.
    lua.globals().set("server", redis_table.clone()).unwrap();
    lua.globals().set("redis", redis_table).unwrap();

    lua.globals().set("io", LuaNil).unwrap();
    // Base library still registers print/loadfile/dofile; stripped after sandbox (see end of
    // `new_lua_vm`). package/require: leave alone unless Tcl requires removal.

    let os_table: LuaTable = lua.globals().get("os").unwrap();
    let safe_os = lua.create_table().unwrap();
    safe_os
        .set("clock", os_table.get::<LuaFunction>("clock").unwrap())
        .unwrap();
    safe_os
        .set("time", os_table.get::<LuaFunction>("time").unwrap())
        .unwrap();
    safe_os
        .set("date", os_table.get::<LuaFunction>("date").unwrap())
        .unwrap();
    safe_os
        .set("difftime", os_table.get::<LuaFunction>("difftime").unwrap())
        .unwrap();
    lua.globals().set("os", safe_os).unwrap();

    let sha1_fn = lua
        .create_function(|lua, args: LuaMultiValue| {
            let args: Vec<_> = args.into_iter().collect();
            if args.len() != 1 {
                return Err(LuaError::RuntimeError(
                    "ERR wrong number of arguments for redis.sha1hex()".into(),
                ));
            }
            let s = match &args[0] {
                LuaValue::String(ls) => ls.clone(),
                LuaValue::Integer(n) => lua.create_string(n.to_string())?,
                LuaValue::Number(n) => lua.create_string((*n as i64).to_string())?,
                _ => {
                    return Err(LuaError::RuntimeError(
                        "ERR wrong number of arguments for redis.sha1hex()".into(),
                    ));
                }
            };
            let mut hasher = Sha1::new();
            hasher.update(s.as_bytes());
            let hex = format!("{:x}", hasher.finalize());
            Ok(LuaValue::String(lua.create_string(hex.as_str())?))
        })
        .unwrap();
    let redis_table: LuaTable = lua.globals().get("redis").unwrap();
    redis_table.set("sha1hex", sha1_fn).unwrap();

    let setresp_fn = lua
        .create_function(|_, args: LuaMultiValue| {
            let args: Vec<_> = args.into_iter().collect();
            if args.len() != 1 {
                return Err(LuaError::RuntimeError(
                    "ERR redis.setresp() requires one argument.".into(),
                ));
            }
            let n = match &args[0] {
                LuaValue::Integer(i) => *i,
                LuaValue::Number(f) => *f as i64,
                _ => {
                    return Err(LuaError::RuntimeError(
                        "ERR RESP version must be 2 or 3.".into(),
                    ));
                }
            };
            if n != 2 && n != 3 {
                return Err(LuaError::RuntimeError(
                    "ERR RESP version must be 2 or 3.".into(),
                ));
            }
            SCRIPT_EVAL.with(|c| {
                let mut b = c.borrow_mut();
                let Some(ref mut se) = *b else {
                    return Err(LuaError::RuntimeError(
                        "ERR redis.setresp outside script".into(),
                    ));
                };
                se.script_resp = n as u8;
                Ok(())
            })?;
            Ok(())
        })
        .unwrap();
    redis_table.set("setresp", setresp_fn).unwrap();

    let acl_check_cmd_fn = lua
        .create_function(|_, args: LuaMultiValue| {
            let addr = SCRIPT_EVAL.with(|c| {
                c.borrow().as_ref().map(|s| s.ctx_addr).ok_or_else(|| {
                    LuaError::RuntimeError("redis.acl_check_cmd outside script".into())
                })
            })?;
            let ctx = unsafe { &mut *(addr as *mut Ctx) };

            let mut parts: Vec<Vec<u8>> = Vec::with_capacity(args.len());
            for arg in args.into_iter() {
                match arg {
                    LuaValue::String(s) => parts.push(s.as_bytes().as_ref().to_vec()),
                    LuaValue::Integer(n) => parts.push(n.to_string().into_bytes()),
                    LuaValue::Number(n) => parts.push(lua_float_redis_arg(n)),
                    LuaValue::Boolean(true) => parts.push(b"1".to_vec()),
                    LuaValue::Boolean(false) => parts.push(b"0".to_vec()),
                    _ => {
                        return Err(LuaError::RuntimeError(
                            "ERR Lua redis.acl_check_cmd arguments must be strings, numbers, or booleans".into(),
                        ));
                    }
                }
            }
            if parts.is_empty() {
                return Err(LuaError::RuntimeError(
                    "ERR wrong number of arguments for redis.acl_check_cmd()".into(),
                ));
            }

            let cmd_upper = String::from_utf8_lossy(&parts[0]).to_ascii_uppercase();
            if !crate::commands::server::is_registered_command(&cmd_upper) {
                return Err(LuaError::RuntimeError(
                    "ERR Invalid command passed to redis.acl_check_cmd()".into(),
                ));
            }
            let words: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
            if crate::commands::arity::check(&cmd_upper, &words).is_some() {
                return Err(LuaError::RuntimeError(
                    "ERR Wrong number of args for redis.acl_check_cmd()".into(),
                ));
            }

            let store = ctx.acl_store.read();
            let Some(user) = store.get(ctx.authenticated_user) else {
                return Ok(LuaValue::Boolean(false));
            };
            Ok(LuaValue::Boolean(
                crate::acl::check_permission(user, &cmd_upper, &parts).is_ok(),
            ))
        })
        .unwrap();
    redis_table.set("acl_check_cmd", acl_check_cmd_fn).unwrap();

    // `redis.register_function` is for a library's code while it loads
    // (`function_environment`). A script, or a function that is running, has
    // no such thing — in the words Redis's Lua has for calling what is not
    // there.
    let register_fn = lua
        .create_function(|_, _: LuaMultiValue| -> LuaResult<()> {
            lua_runtime_error("attempt to call field 'register_function' (a nil value)")
        })
        .unwrap();
    redis_table.set("register_function", register_fn).unwrap();

    lua.set_named_registry_value("__kividb_redis_inner", redis_table.clone())
        .expect("redis inner registry");

    let array_mt = lua.create_table().unwrap();
    array_mt.raw_set("__is_cjson_array", true).unwrap();
    lua.set_app_data(CjsonSettings {
        array_mt: array_mt.clone(),
        tag_arrays: Cell::new(false),
        encode_max_depth: Cell::new(1000),
        decode_max_depth: Cell::new(1000),
        encode_invalid_numbers: Cell::new(false),
    });

    let cjson = lua.create_table().unwrap();
    let encode_fn = lua
        .create_function(|lua, val: LuaValue| {
            let json = lua_to_json_value(lua, &val, 0)?;
            let s =
                serde_json::to_string(&json).map_err(|e| LuaError::RuntimeError(e.to_string()))?;
            Ok(LuaValue::String(lua.create_string(s)?))
        })
        .unwrap();
    let decode_fn = lua
        .create_function(|lua, s: String| {
            let val: serde_json::Value =
                serde_json::from_str(&s).map_err(|e| LuaError::RuntimeError(e.to_string()))?;
            let (max_depth, array_mt) = {
                let settings = CjsonSettings::of(lua)?;
                let array_mt = settings.tag_arrays.get().then(|| settings.array_mt.clone());
                (settings.decode_max_depth.get(), array_mt)
            };
            json_depth_check(&val, 0, max_depth).map_err(LuaError::RuntimeError)?;
            json_to_lua(lua, &val, array_mt.as_ref())
        })
        .unwrap();
    cjson.set("encode", encode_fn).unwrap();
    cjson.set("decode", decode_fn).unwrap();

    let cmsgpack = lua.create_table().unwrap();

    let pack_fn = lua
        .create_function(|lua, args: LuaMultiValue| {
            let mut buf = Vec::new();
            for val in args.iter() {
                msgpack_encode(val, &mut buf, 0);
            }
            Ok(LuaValue::String(lua.create_string(&buf)?))
        })
        .unwrap();

    let unpack_fn = lua
        .create_function(|lua, data: LuaValue| {
            let bytes = lua_value_to_bytes(&data)?;
            let (val, _) = msgpack_decode(lua, &bytes, 0)?;
            Ok(val)
        })
        .unwrap();

    // unpack_one(data, offset) → (next_offset, value); next_offset == -1 when exhausted.
    let unpack_one_fn = lua
        .create_function(|lua, (data, offset): (LuaValue, usize)| {
            let bytes = lua_value_to_bytes(&data)?;
            if offset >= bytes.len() {
                return Ok(LuaMultiValue::from_vec(vec![LuaValue::Integer(-1), LuaNil]));
            }
            let (val, next) = msgpack_decode(lua, &bytes[offset..], 0)?;
            let next_abs = offset + next;
            let next_out = if next_abs >= bytes.len() {
                -1i64
            } else {
                next_abs as i64
            };
            Ok(LuaMultiValue::from_vec(vec![
                LuaValue::Integer(next_out),
                val,
            ]))
        })
        .unwrap();

    // unpack_limit(data, count, offset) → (next_offset, value); count values decoded.
    let unpack_limit_fn = lua
        .create_function(|lua, (data, count, offset): (LuaValue, usize, usize)| {
            let bytes = lua_value_to_bytes(&data)?;
            let mut pos = offset;
            let mut results = Vec::new();
            for _ in 0..count {
                if pos >= bytes.len() {
                    break;
                }
                let (val, consumed) = msgpack_decode(lua, &bytes[pos..], 0)?;
                pos += consumed;
                results.push(val);
            }
            let next_out = if pos >= bytes.len() {
                -1i64
            } else {
                pos as i64
            };
            let mut out = vec![LuaValue::Integer(next_out)];
            out.extend(results);
            Ok(LuaMultiValue::from_vec(out))
        })
        .unwrap();

    cmsgpack.set("pack", pack_fn).unwrap();
    cmsgpack.set("unpack", unpack_fn).unwrap();
    cmsgpack.set("unpack_one", unpack_one_fn).unwrap();
    cmsgpack.set("unpack_limit", unpack_limit_fn).unwrap();

    // `decode_array_with_array_mt`: when true, decoded JSON arrays receive a special metatable
    // that makes the encoder treat them as arrays even when empty.
    let arr_mt_fn = lua
        .create_function(|lua, enabled: bool| {
            CjsonSettings::of(lua)?.tag_arrays.set(enabled);
            Ok(())
        })
        .unwrap();
    cjson.set("decode_array_with_array_mt", arr_mt_fn).unwrap();

    // `encode_keep_buffer` is a cjson performance hint; stub it out as a no-op.
    let noop_fn = lua.create_function(|_, _: LuaMultiValue| Ok(())).unwrap();
    cjson.set("encode_keep_buffer", noop_fn).unwrap();

    let enc_depth_fn = lua
        .create_function(|lua, n: i64| {
            CjsonSettings::of(lua)?.encode_max_depth.set(n);
            Ok(())
        })
        .unwrap();
    cjson.set("encode_max_depth", enc_depth_fn).unwrap();

    let dec_depth_fn = lua
        .create_function(|lua, n: i64| {
            CjsonSettings::of(lua)?.decode_max_depth.set(n);
            Ok(())
        })
        .unwrap();
    cjson.set("decode_max_depth", dec_depth_fn).unwrap();

    let enc_invalid_fn = lua
        .create_function(|lua, enabled: bool| {
            CjsonSettings::of(lua)?.encode_invalid_numbers.set(enabled);
            Ok(())
        })
        .unwrap();
    cjson.set("encode_invalid_numbers", enc_invalid_fn).unwrap();

    // The two that a job queue calls for every job, made faster.
    super::lua_codec::install(&lua, &cjson, &cmsgpack).unwrap();

    lua.globals().set("cjson", cjson).unwrap();
    lua.globals().set("cmsgpack", cmsgpack).unwrap();

    // Redis's `struct` library and LuaJIT's `bit`: see [`STRUCT_LIBRARY`] and
    // [`BIT_LIBRARY`]. Each is compiled into a VM the first time a script
    // there reaches for it: every VM made `struct` up front, and the
    // functions VM held a third of a megabyte more.
    for (name, source) in [("struct", STRUCT_LIBRARY), ("bit", BIT_LIBRARY)] {
        let stub = lua.create_table().unwrap();
        let meta = lua.create_table().unwrap();
        meta.set(
            "__index",
            lua.create_function(move |lua, (stub, key): (LuaTable, LuaValue)| {
                let library: LuaTable = lua.load(source).set_name(format!("={name}")).eval()?;
                for pair in library.pairs::<LuaValue, LuaValue>() {
                    let (name, value) = pair?;
                    stub.raw_set(name, value)?;
                }
                stub.set_metatable(None);
                stub.raw_get::<LuaValue>(key)
            })
            .unwrap(),
        )
        .unwrap();
        stub.set_metatable(Some(meta));
        lua.globals().set(name, stub).unwrap();
    }

    // Lua 5.1 compat: `unpack` was a global; in 5.2+ it moved to `table.unpack`.
    // Redis's scripting environment re-exports it as a global, so scripts can use either form.
    lua.load("unpack = table.unpack").exec().unwrap();

    // Lua 5.1's `table.getn`, `math.mod`, `gcinfo` and the rest Redis keeps (#898),
    // made when a script first names one. The globals' `__index` asks for
    // `gcinfo` through `__kividb_compat51`, which the final setup below takes.
    let compat51 = super::lua_compat51::prepare(&lua).unwrap();
    lua.globals().set("__kividb_compat51", compat51).unwrap();

    // `string.format` with Lua 5.1's integer conversions, as Redis's
    // scripts have them (#747): a patched copy of the library's own
    // `str_format` (#771), see [`super::lua_format`].
    // SAFETY: the state has the `string` library, and the closure leaves
    // the stack as it found it.
    unsafe {
        lua.exec_raw::<()>((), |state| super::lua_format::install(state))
            .unwrap();
    }

    // A table raised by `error` is kept with its `err` and the line, as
    // Redis's error handler reads one: see [`remember_error_table`]. `pcall`
    // and `assert` are Redis's (#90).
    // SAFETY: C functions that do what Lua's own `error`, Lua 5.1's `assert`
    // and Redis's `pcall` do.
    unsafe {
        let globals = lua.globals();
        globals
            .set("error", lua.create_c_function(script_error).unwrap())
            .unwrap();
        globals
            .set("assert", lua.create_c_function(script_assert).unwrap())
            .unwrap();
        globals
            .set("pcall", lua.create_c_function(script_pcall).unwrap())
            .unwrap();
        let math: LuaTable = globals.get("math").unwrap();
        math.set("min", lua.create_c_function(script_min).unwrap())
            .unwrap();
        math.set("max", lua.create_c_function(script_max).unwrap())
            .unwrap();
        // `collectgarbage` is Lua's, and what it changes of the collector is
        // the script's own: see `put_collector_back`.
        lua.exec_raw::<()>((), |state| {
            mlua::ffi::lua_getglobal(state, c"collectgarbage".as_ptr());
            if let Some(function) = mlua::ffi::lua_tocfunction(state, -1) {
                let _ = LUA_COLLECTGARBAGE.set(function);
            }
            mlua::ffi::lua_settop(state, 0);
        })
        .unwrap();
        globals
            .set(
                "collectgarbage",
                lua.create_c_function(script_collectgarbage).unwrap(),
            )
            .unwrap();
    }

    // Final setup: os sandbox, pre-declared globals, and then everything a script can reach
    // made read-only. Must run LAST.
    lua.load(
        r#"
-- The function that makes the Lua 5.1 library functions (see lua_compat51.rs).
local _compat51 = __kividb_compat51
__kividb_compat51 = nil

-- The metatable of cjson's decoded arrays (`CjsonSettings`).
local _array_mt = ...

local READ_ONLY = "Attempt to modify a readonly table"
local function refuse()
    error(READ_ONLY, 2)
end

local _setmetatable = setmetatable

-- Sandbox: only `clock` is a real field so pairs(os) sees exactly one entry (Redis test).
local _clock = os.clock
local _deny = { execute = true, exit = true, getenv = true, remove = true, rename = true, setlocale = true, tmpname = true }
os = { clock = _clock }
_setmetatable(os, {
    __index = function(t, k)
        if k == "clock" then return _clock end
        local v = rawget(t, k)
        if v ~= nil then return v end
        if _deny[k] then
            return function()
                error("ERR attempt to call field '" .. k .. "'", 2)
            end
        end
        return nil
    end,
})

-- Nothing that reaches outside the sandbox. `package.loaded` still held the
-- real `io` and `os` (and so `os.execute`, `io.popen`) after the globals were
-- replaced: a script could run programs on the host. `require`, `loadfile`
-- and `dofile` read files; `string.dump` and binary chunks given to `load`
-- are bytecode, which Lua does not check and which can corrupt memory. As
-- in Redis, `load` takes source text only.
package = nil
require = nil
loadfile = nil
dofile = nil
debug = nil
string.dump = nil

-- Pre-declare KEYS and ARGV so set_global_keys_argv can raw-assign them after protection.
KEYS = {}
ARGV = {}

-- From here on, what a script can reach of the VM is read-only, as in Redis 7
-- and later. Lua 5.4 has no read-only tables, and an assignment to a key a
-- table has runs no metamethod, so a script is never given a table of the
-- server's: it is given a face of it, an empty table that reads through to
-- the table behind (`__index`) and refuses every write (`__newindex`, which
-- runs for a key the table lacks: for a face, every key). The globals are
-- one such table too: a script's environment is the face of the globals.
-- What could write past a metamethod (`rawset`, `setmetatable`) refuses a
-- face, and `getmetatable` gives no metatable of the server's but as a
-- face of it.
local _G_ref = _G
local _getmetatable, _rawset, _rawget, _next, _type, _load = getmetatable, rawset, rawget, next, type, load
-- hidden[face] is the table behind a face. public[t], for a table of the
-- server's, is its face; or the name of a library no script has named yet,
-- whose face is made when one does (a VM whose scripts name none holds
-- none: the size of a new VM is measured, see lua_compat51.rs); or false
-- for a metatable, whose face is made when one is asked for.
local hidden, public = {}, {}
local view, library, VIEW
-- A table that is two globals (`redis` and `server`) is known by one name,
-- and `alias_of` gives that name for the other; `aliases` is the other way.
local alias_of, aliases = {}, {}

-- What a script is given for `v`, found where a table of the server's
-- could be.
local function shown(v)
    local face = public[v]
    if face == nil then
        return v
    end
    if face == false then
        return view(v)
    end
    if _type(face) == "string" then
        return library(face)
    end
    return face
end

-- [`shown`] for `v` found in the table behind `face`. All that a metatable
-- of the server's holds is the server's: a table in one that is not known
-- yet is given as a face of it too.
local function shown_in(face, v)
    if _type(v) == "table" and _getmetatable(face) == VIEW
        and public[v] == nil and hidden[v] == nil then
        return view(v)
    end
    return shown(v)
end

local function face_pairs(face)
    local behind, k = hidden[face], nil
    if behind == _G_ref then
        -- The libraries not named yet are globals too.
        local names = {}
        for _, name in _next, public do
            if _type(name) == "string" then
                names[#names + 1] = name
            end
        end
        for i = 1, #names do
            library(names[i])
        end
    end
    return function()
        local v
        k, v = _next(behind, k)
        return k, shown_in(face, v)
    end
end

-- The face of a metatable (see `shown_in`).
function view(behind)
    if VIEW == nil then
        VIEW = {
            __index = function(face, k)
                return shown_in(face, hidden[face][k])
            end,
            __newindex = refuse,
            __pairs = face_pairs,
        }
    end
    local face = _setmetatable({}, VIEW)
    hidden[face] = behind
    public[behind] = face
    return face
end

-- The face of a library: what it holds is functions and numbers, so the
-- table itself is the `__index`, and a lookup costs no call. Given a face
-- the server made itself (the functions' environment), it is told of it.
local function protect(behind, face)
    if face ~= nil then
        hidden[face] = behind
        return face
    end
    face = _setmetatable({}, { __index = behind, __newindex = refuse, __pairs = face_pairs })
    hidden[face] = behind
    public[behind] = face
    for k, v in _next, behind do
        if _type(v) == "table" and hidden[v] == nil then
            local inner = shown(v)
            _rawset(behind, k, inner ~= v and inner or protect(v))
        end
    end
    return face
end

-- The face of the library `name`, made now if no script had named it; nil
-- if there is no such library.
function library(name)
    if _type(name) ~= "string" then
        return nil
    end
    name = alias_of[name] or name
    for behind, known in _next, public do
        if known == name then
            local face = protect(behind)
            _rawset(_G_ref, name, face)
            local others = aliases[name]
            if others ~= nil then
                for i = 1, #others do
                    _rawset(_G_ref, others[i], face)
                end
            end
            return face
        end
    end
    return nil
end

public[_array_mt] = false

for k, v in _next, _G_ref do
    if _type(v) == "table" and v ~= _G_ref and k ~= "KEYS" and k ~= "ARGV" then
        local known = public[v]
        if _type(known) == "string" then
            alias_of[k] = known
            local others = aliases[known]
            if others == nil then
                others = {}
                aliases[known] = others
            end
            others[#others + 1] = k
        else
            public[v] = k
        end
    end
end
for _, name in _next, public do
    _rawset(_G_ref, name, nil)
end
for name in _next, alias_of do
    _rawset(_G_ref, name, nil)
end

-- The globals: a name they lack is a library not yet named, or `gcinfo`,
-- which is made when first asked for, or an error.
local function undeclared(t, k)
    local face = library(k)
    if face ~= nil then
        return face
    end
    if k == "gcinfo" then
        return _compat51()
    end
    error("Script attempted to access nonexistent global variable '" .. k .. "'", 2)
end
_setmetatable(_G_ref, { __index = undeclared })

-- A script's environment, and its `_G`.
local _env = _setmetatable({}, { __index = _G_ref, __newindex = refuse, __pairs = face_pairs })
hidden[_env] = _G_ref
public[_G_ref] = _env
_rawset(_G_ref, "_G", _env)

_rawset(_G_ref, "setmetatable", function(t, mt)
    if hidden[t] ~= nil or public[t] ~= nil then
        error(READ_ONLY, 0)
    end
    return _setmetatable(t, mt)
end)

-- A face has no metatable that a script can see, as a library has none in
-- Redis; but for the globals, whose metatable is read-only and has the
-- function for an undeclared name as its `__index`, as there. The metatable of
-- a value that is not a table (a string's) is the server's, and is given as
-- a face of it: a script cannot have set one.
local _env_meta
_rawset(_G_ref, "getmetatable", function(t)
    if hidden[t] ~= nil then
        if t ~= _env then
            return nil
        end
        if _env_meta == nil then
            _env_meta = protect({ __index = undeclared, __newindex = refuse })
        end
        return _env_meta
    end
    local mt = _getmetatable(t)
    if public[mt] == nil and _type(mt) == "table" and _type(t) ~= "table" then
        public[mt] = false
    end
    return shown(mt)
end)

_rawset(_G_ref, "rawset", function(t, k, v)
    if hidden[t] ~= nil or public[t] ~= nil then
        error(READ_ONLY, 0)
    end
    return _rawset(t, k, v)
end)

-- `rawget(_G, name)` asks whether a global is there without the error for
-- one that is not: it is answered from the table behind.
_rawset(_G_ref, "rawget", function(t, k)
    local behind = hidden[t]
    if behind == nil then
        return _rawget(t, k)
    end
    local v = _rawget(behind, k)
    if v == nil and behind == _G_ref then
        return library(k)
    end
    return shown_in(t, v)
end)

-- Source text only (see above), and in a script's environment unless it
-- gives one: the default would be the globals themselves.
_rawset(_G_ref, "load", function(chunk, name, mode, ...)
    if select('#', ...) > 0 then
        return _load(chunk, name, "t", ...)
    end
    return _load(chunk, name, "t", _env)
end)

return _env, protect
"#,
    )
    .call::<(LuaTable, LuaFunction)>(array_mt)
    .map(|(env, protect)| lua.set_app_data(ReadOnly { env, protect }))
    .unwrap();

    let loadstring_nil_call = lua
        .create_function(|_, _: LuaMultiValue| -> LuaResult<LuaMultiValue> {
            Err(LuaError::RuntimeError("attempt to call a nil value".into()))
        })
        .unwrap();
    lua.globals()
        .raw_set("loadstring", loadstring_nil_call)
        .unwrap();

    // Standard Lua base library registers these; remove so `_G.__index` reports undeclared globals
    // (Redis tests/unit/scripting.tcl: loadfile / dofile / print).
    for name in ["print", "loadfile", "dofile"] {
        lua.globals().raw_set(name, LuaNil).unwrap();
    }

    lua
}

/// A map key or set member must be something Lua accepts as a table index:
/// anything but nil (a double arrives as the table `{double=...}`, so there
/// is no NaN). It is Lua's own error, here as a clean one.
fn table_key_check(key: &LuaValue, what: &str) -> LuaResult<()> {
    if matches!(key, LuaValue::Nil) {
        return Err(LuaError::RuntimeError(format!(
            "RESP parse: {what} must not be nil"
        )));
    }
    Ok(())
}

/// Find `\r\n` starting from `start`; returns index of `\r`.
fn find_crlf(buf: &[u8], start: usize) -> Option<usize> {
    buf[start..]
        .windows(2)
        .position(|w| w == b"\r\n")
        .map(|p| p + start)
}

/// Parse one RESP value from `buf` at `pos`. Returns `(value, new_pos)`.
fn parse_resp_value(lua: &Lua, buf: &[u8], pos: usize) -> LuaResult<(LuaValue, usize)> {
    if pos >= buf.len() {
        return Err(LuaError::RuntimeError("RESP parse: empty buffer".into()));
    }

    match buf[pos] {
        b'+' => {
            let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                LuaError::RuntimeError("RESP parse: unterminated simple string".into())
            })?;
            let s = std::str::from_utf8(&buf[pos + 1..end])
                .map_err(|e| LuaError::RuntimeError(e.to_string()))?;
            // Every status reply is a table `{ok = "..."}` in Lua, as in
            // Redis — not only `+OK`. Scripts rely on it: BullMQ reads
            // `redis.call("TYPE", key)["ok"]`, and when that was nil its
            // removeOrphanedJobs found no job in any state and deleted live
            // ones.
            let t = lua.create_table()?;
            t.set("ok", s)?;
            Ok((LuaValue::Table(t), end + 2))
        }

        b'-' => {
            let end = find_crlf(buf, pos + 1)
                .ok_or_else(|| LuaError::RuntimeError("RESP parse: unterminated error".into()))?;
            let msg = std::str::from_utf8(&buf[pos + 1..end]).unwrap_or("ERR");
            Err(LuaError::RuntimeError(msg.to_string()))
        }

        b':' => {
            let end = find_crlf(buf, pos + 1)
                .ok_or_else(|| LuaError::RuntimeError("RESP parse: unterminated integer".into()))?;
            let n: i64 = std::str::from_utf8(&buf[pos + 1..end])
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            Ok((LuaValue::Integer(n), end + 2))
        }

        b'$' => {
            let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                LuaError::RuntimeError("RESP parse: unterminated bulk length".into())
            })?;
            let len_str = std::str::from_utf8(&buf[pos + 1..end]).unwrap_or("-1");
            let len: i64 = len_str.parse().unwrap_or(-1);
            if len == -1 {
                // Redis nil bulk → Lua false (not nil). See Redis Lua type conversion rules.
                return Ok((LuaValue::Boolean(false), end + 2));
            }
            let len = len as usize;
            let data_start = end + 2;
            let data_end = data_start + len;
            if data_end + 2 > buf.len() {
                return Err(LuaError::RuntimeError(
                    "RESP parse: bulk data truncated".into(),
                ));
            }
            let val = LuaValue::String(lua.create_string(&buf[data_start..data_end])?);
            Ok((val, data_end + 2))
        }

        b'*' => {
            let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                LuaError::RuntimeError("RESP parse: unterminated array length".into())
            })?;
            let count_str = std::str::from_utf8(&buf[pos + 1..end]).unwrap_or("-1");
            let count: i64 = count_str.parse().unwrap_or(-1);
            if count == -1 {
                return Ok((LuaValue::Boolean(false), end + 2));
            }
            if count < 0 {
                return Err(LuaError::RuntimeError(
                    "RESP parse: invalid array count".into(),
                ));
            }
            let t = lua.create_table()?;
            let mut cur = end + 2;
            for i in 1..=(count as usize) {
                let (item, next) = parse_resp_value(lua, buf, cur)?;
                t.set(i, item)?;
                cur = next;
            }
            Ok((LuaValue::Table(t), cur))
        }

        b'%' => {
            let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                LuaError::RuntimeError("RESP parse: unterminated map length".into())
            })?;
            let count_str = std::str::from_utf8(&buf[pos + 1..end]).unwrap_or("0");
            let count: usize = count_str
                .parse()
                .map_err(|_| LuaError::RuntimeError("RESP parse: bad map length".into()))?;
            let inner = lua.create_table()?;
            let mut cur = end + 2;
            for _ in 0..count {
                let (k, next_k) = parse_resp_value(lua, buf, cur)?;
                let (v, next_v) = parse_resp_value(lua, buf, next_k)?;
                // Any converted value is a key, as in Redis (`lua_settable`): a
                // status reply is the table `{ok=...}`, used by identity.
                table_key_check(&k, "map key")?;
                inner.set(k, v)?;
                cur = next_v;
            }
            let outer = lua.create_table()?;
            outer.set("map", inner)?;
            Ok((LuaValue::Table(outer), cur))
        }

        b',' => {
            let end = find_crlf(buf, pos + 1)
                .ok_or_else(|| LuaError::RuntimeError("RESP parse: unterminated double".into()))?;
            let s = std::str::from_utf8(&buf[pos + 1..end])
                .map_err(|e| LuaError::RuntimeError(e.to_string()))?;
            let f: f64 = s
                .parse()
                .map_err(|_| LuaError::RuntimeError("RESP parse: bad double".into()))?;
            let t = lua.create_table()?;
            t.set("double", f)?;
            Ok((LuaValue::Table(t), end + 2))
        }

        b'_' => {
            let end = find_crlf(buf, pos + 1)
                .ok_or_else(|| LuaError::RuntimeError("RESP parse: unterminated null".into()))?;
            if end != pos + 1 {
                return Err(LuaError::RuntimeError("RESP parse: malformed null".into()));
            }
            Ok((LuaNil, end + 2))
        }

        b'#' => {
            if pos + 4 > buf.len() {
                return Err(LuaError::RuntimeError("RESP parse: truncated bool".into()));
            }
            let (bval, next) = match &buf[pos..pos + 4] {
                b"#t\r\n" => (true, pos + 4),
                b"#f\r\n" => (false, pos + 4),
                _ => {
                    return Err(LuaError::RuntimeError(
                        "RESP parse: malformed boolean".into(),
                    ));
                }
            };
            Ok((LuaValue::Boolean(bval), next))
        }

        b'(' => {
            let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                LuaError::RuntimeError("RESP parse: unterminated big number".into())
            })?;
            let s = std::str::from_utf8(&buf[pos + 1..end])
                .map_err(|e| LuaError::RuntimeError(e.to_string()))?;
            let t = lua.create_table()?;
            t.set("big_number", s)?;
            Ok((LuaValue::Table(t), end + 2))
        }

        b'=' => {
            let hdr_end = find_crlf(buf, pos + 1).ok_or_else(|| {
                LuaError::RuntimeError("RESP parse: unterminated verbatim header".into())
            })?;
            let n: usize = std::str::from_utf8(&buf[pos + 1..hdr_end])
                .map_err(|e| LuaError::RuntimeError(e.to_string()))?
                .parse()
                .map_err(|_| LuaError::RuntimeError("RESP parse: bad verbatim length".into()))?;
            let body_start = hdr_end + 2;
            let body_end = body_start + n;
            if body_end + 2 > buf.len() {
                return Err(LuaError::RuntimeError(
                    "RESP parse: verbatim payload truncated".into(),
                ));
            }
            let body = &buf[body_start..body_end];
            if body.len() < 4 || body[3] != b':' {
                return Err(LuaError::RuntimeError(
                    "RESP parse: bad verbatim body".into(),
                ));
            }
            let ext = std::str::from_utf8(&body[..3])
                .map_err(|e| LuaError::RuntimeError(e.to_string()))?;
            let payload = std::str::from_utf8(&body[4..])
                .map_err(|e| LuaError::RuntimeError(e.to_string()))?;
            let inner = lua.create_table()?;
            inner.set("string", payload)?;
            inner.set("format", ext)?;
            let outer = lua.create_table()?;
            outer.set("verbatim_string", inner)?;
            Ok((LuaValue::Table(outer), body_end + 2))
        }

        b'~' => {
            let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                LuaError::RuntimeError("RESP parse: unterminated set length".into())
            })?;
            let count: usize = std::str::from_utf8(&buf[pos + 1..end])
                .map_err(|e| LuaError::RuntimeError(e.to_string()))?
                .parse()
                .map_err(|_| LuaError::RuntimeError("RESP parse: bad set length".into()))?;
            let inner = lua.create_table()?;
            let mut cur = end + 2;
            for _ in 0..count {
                let (elem, next) = parse_resp_value(lua, buf, cur)?;
                table_key_check(&elem, "set member")?;
                inner.set(elem, true)?;
                cur = next;
            }
            let outer = lua.create_table()?;
            outer.set("set", inner)?;
            Ok((LuaValue::Table(outer), cur))
        }

        byte => Err(LuaError::RuntimeError(format!(
            "RESP parse: unknown type byte 0x{byte:02x}"
        ))),
    }
}

/// Strip RESP3 push / attribute prefixes (Redis does not expose them to Lua).
fn skip_resp3_push_and_attrib(lua: &Lua, buf: &[u8], mut pos: usize) -> LuaResult<usize> {
    loop {
        if pos >= buf.len() {
            return Ok(pos);
        }
        match buf[pos] {
            b'|' => {
                let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                    LuaError::RuntimeError("RESP parse: unterminated attribute header".into())
                })?;
                let n: usize = std::str::from_utf8(&buf[pos + 1..end])
                    .map_err(|e| LuaError::RuntimeError(e.to_string()))?
                    .parse()
                    .map_err(|_| {
                        LuaError::RuntimeError("RESP parse: bad attribute count".into())
                    })?;
                pos = end + 2;
                for _ in 0..n {
                    let (_, p2) = parse_resp_value(lua, buf, pos)?;
                    let (_, p3) = parse_resp_value(lua, buf, p2)?;
                    pos = p3;
                }
            }
            b'>' => {
                let end = find_crlf(buf, pos + 1).ok_or_else(|| {
                    LuaError::RuntimeError("RESP parse: unterminated push header".into())
                })?;
                let n: usize = std::str::from_utf8(&buf[pos + 1..end])
                    .map_err(|e| LuaError::RuntimeError(e.to_string()))?
                    .parse()
                    .map_err(|_| LuaError::RuntimeError("RESP parse: bad push count".into()))?;
                pos = end + 2;
                for _ in 0..n {
                    let (_, p2) = parse_resp_value(lua, buf, pos)?;
                    pos = p2;
                }
            }
            _ => return Ok(pos),
        }
    }
}

fn resp_to_lua(lua: &Lua, buf: &[u8]) -> LuaResult<LuaValue> {
    if buf.is_empty() {
        return Ok(LuaNil);
    }
    let pos0 = skip_resp3_push_and_attrib(lua, buf, 0)?;
    let (val, mut rest_pos) = parse_resp_value(lua, buf, pos0)?;
    while rest_pos < buf.len() && matches!(buf[rest_pos], b'\r' | b'\n' | b' ' | b'\t') {
        rest_pos += 1;
    }
    if rest_pos != buf.len() {
        return Err(LuaError::RuntimeError(
            "RESP parse: trailing garbage after value".into(),
        ));
    }
    Ok(val)
}

/// Encode a Lua value to JSON. Returns a LuaError for invalid key types, NaN (when not
/// enabled), or excessive nesting depth (depth is only counted for container tables).
fn lua_to_json_value(lua: &Lua, val: &LuaValue, depth: i64) -> LuaResult<serde_json::Value> {
    match val {
        LuaNil => Ok(serde_json::Value::Null),
        LuaValue::Boolean(b) => Ok(serde_json::Value::Bool(*b)),
        LuaValue::Integer(n) => Ok(serde_json::Value::Number((*n).into())),
        LuaValue::Number(n) => {
            if (n.is_nan() || n.is_infinite())
                && !CjsonSettings::of(lua)?.encode_invalid_numbers.get()
            {
                return Err(LuaError::RuntimeError(
                    "Cannot serialise number: NaN/Inf".into(),
                ));
            }
            // As Redis's cjson writes a number, with 14 significant digits
            // (#747): `1/3` is 0.33333333333333, and `10 / 2` is 5, not
            // 5.0. (What `%.14g` writes with an exponent, as `1e+20`, is
            // written here as serde_json writes it, `1e20`: the same number.)
            let n: f64 = format!("{n:.13e}").parse().unwrap_or(*n);
            if n.trunc() == n && n.abs() < 1e14 {
                return Ok(serde_json::Value::Number((n as i64).into()));
            }
            Ok(serde_json::Number::from_f64(n)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null))
        }
        LuaValue::String(s) => Ok(serde_json::Value::String(
            String::from_utf8_lossy(s.as_bytes().as_ref()).into_owned(),
        )),
        LuaValue::Table(t) => {
            // Only tables (containers) count toward the depth limit.
            let max_depth = CjsonSettings::of(lua)?.encode_max_depth.get();
            if depth >= max_depth {
                return Err(LuaError::RuntimeError(
                    "Cannot serialise, excessive nesting".into(),
                ));
            }
            // When decode_array_with_array_mt(true) is active, decoded arrays carry a
            // metatable that says __is_cjson_array. Read with `get`, not `raw_get`: a script
            // that puts that metatable on a table of its own puts a face of it there.
            let is_array_tagged = t
                .metatable()
                .map(|mt| {
                    matches!(
                        mt.get::<LuaValue>("__is_cjson_array"),
                        Ok(LuaValue::Boolean(true))
                    )
                })
                .unwrap_or(false);

            if is_array_tagged {
                // Force array encoding regardless of content (including empty tables).
                let mut arr = Vec::new();
                let mut i = 1i64;
                loop {
                    match t.get::<LuaValue>(i) {
                        Ok(LuaNil) | Err(_) => break,
                        Ok(v) => arr.push(lua_to_json_value(lua, &v, depth + 1)?),
                    }
                    i += 1;
                }
                return Ok(serde_json::Value::Array(arr));
            }

            // Inspect all key-value pairs to decide: pure integer-keyed array vs object.
            // A table is encoded as a JSON array only when all keys are consecutive integers
            // starting from 1 with no string/other keys mixed in (matching Redis cjson).
            let mut max_int_key = 0i64;
            let mut total_keys = 0i64;
            let mut has_string_key = false;

            for pair in t.clone().pairs::<LuaValue, LuaValue>() {
                let Ok((k, _)) = pair else {
                    continue;
                };
                total_keys += 1;
                match &k {
                    LuaValue::String(_) => has_string_key = true,
                    LuaValue::Integer(n) if *n >= 1 => {
                        if *n > max_int_key {
                            max_int_key = *n;
                        }
                    }
                    LuaValue::Integer(_) | LuaValue::Number(_) => has_string_key = true,
                    _ => {
                        return Err(LuaError::RuntimeError(
                            "Cannot serialise boolean: invalid table key".into(),
                        ));
                    }
                }
            }

            // Pure sequential array: all keys are integers 1..n, no string keys, no gaps.
            let is_pure_array = !has_string_key && max_int_key == total_keys && total_keys > 0;

            if is_pure_array {
                let mut arr = Vec::new();
                let mut i = 1i64;
                loop {
                    match t.get::<LuaValue>(i) {
                        Ok(LuaNil) | Err(_) => break,
                        Ok(v) => arr.push(lua_to_json_value(lua, &v, depth + 1)?),
                    }
                    i += 1;
                }
                Ok(serde_json::Value::Array(arr))
            } else {
                let mut map = serde_json::Map::new();
                for pair in t.clone().pairs::<LuaValue, LuaValue>() {
                    let Ok((k, v)) = pair else {
                        continue;
                    };
                    let key = match &k {
                        LuaValue::String(s) => {
                            String::from_utf8_lossy(s.as_bytes().as_ref()).into_owned()
                        }
                        LuaValue::Integer(n) => n.to_string(),
                        LuaValue::Number(n) => format!("{}", *n as i64),
                        _ => {
                            return Err(LuaError::RuntimeError(
                                "Cannot serialise boolean: invalid table key".into(),
                            ));
                        }
                    };
                    map.insert(key, lua_to_json_value(lua, &v, depth + 1)?);
                }
                Ok(serde_json::Value::Object(map))
            }
        }
        _ => Ok(serde_json::Value::Null),
    }
}

/// Walk a parsed JSON value and return an error if the nesting depth exceeds `max_depth`.
fn json_depth_check(val: &serde_json::Value, depth: i64, max_depth: i64) -> Result<(), String> {
    if depth >= max_depth {
        return Err("Cannot parse, excessive nesting".into());
    }
    match val {
        serde_json::Value::Array(arr) => {
            for v in arr {
                json_depth_check(v, depth + 1, max_depth)?;
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                json_depth_check(v, depth + 1, max_depth)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn json_to_lua(
    lua: &Lua,
    val: &serde_json::Value,
    array_mt: Option<&LuaTable>,
) -> LuaResult<LuaValue> {
    match val {
        serde_json::Value::Null => Ok(LuaNil),
        serde_json::Value::Bool(b) => Ok(LuaValue::Boolean(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(LuaValue::Integer(i))
            } else if let Some(f) = n.as_f64() {
                // Redis cjson: numbers with no fractional part (0.0, -5e3, 0e10) decode as
                // integers so that `table.concat` and Lua arithmetic produce integer output.
                if f.is_finite() && f.fract() == 0.0 {
                    let i = f as i64;
                    if i as f64 == f {
                        return Ok(LuaValue::Integer(i));
                    }
                }
                Ok(LuaValue::Number(f))
            } else {
                Ok(LuaValue::Number(0.0))
            }
        }
        serde_json::Value::String(s) => Ok(LuaValue::String(lua.create_string(s.as_str())?)),
        serde_json::Value::Array(arr) => {
            let t = lua.create_table()?;
            for (i, v) in arr.iter().enumerate() {
                t.set(i + 1, json_to_lua(lua, v, array_mt)?)?;
            }
            // When decode_array_with_array_mt(true) is active, tag this array table with the
            // special metatable so the encoder can distinguish it from an empty object.
            if let Some(mt) = array_mt {
                t.set_metatable(Some(mt.clone()));
            }
            Ok(LuaValue::Table(t))
        }
        serde_json::Value::Object(map) => {
            let t = lua.create_table()?;
            for (k, v) in map {
                t.set(k.as_str(), json_to_lua(lua, v, array_mt)?)?;
            }
            Ok(LuaValue::Table(t))
        }
    }
}

fn lua_value_to_resp(lua: &Lua, val: LuaValue) -> LuaResult<Vec<u8>> {
    reply_to_resp(lua, val, ReplyProtocol::current())
}

/// [`lua_value_to_resp`] for `protocol`.
fn reply_to_resp(lua: &Lua, val: LuaValue, protocol: ReplyProtocol) -> LuaResult<Vec<u8>> {
    // A table, which is what most scripts return, is written where it lies,
    // on Lua's stack, into one buffer (#901). What `write_reply` does not
    // write itself it leaves, and the whole reply is written as before.
    if let LuaValue::Table(table) = &val
        && let Some(out) = fast_table_reply(lua, table, protocol)
    {
        return Ok(out);
    }
    lua_to_resp_inner(lua, val, 0, protocol)
}

/// What `write_reply` writes for `table`, or `None` for a reply it leaves
/// to `lua_to_resp_inner`.
fn fast_table_reply(lua: &Lua, table: &LuaTable, protocol: ReplyProtocol) -> Option<Vec<u8>> {
    // Room for a short reply, which most are, without growing.
    let mut out = Vec::with_capacity(128);
    let mut written = false;
    // SAFETY: `write_reply` keeps to the stack it is given and raises no
    // Lua error (see there); the closure leaves the stack empty.
    let ran = unsafe {
        lua.exec_raw::<()>(table, |state| {
            written = write_reply(state, 1, &mut out, 0, protocol);
            mlua::ffi::lua_settop(state, 0);
        })
    };
    (ran.is_ok() && written).then_some(out)
}

/// How deep `write_reply` goes before it leaves a reply to
/// `lua_to_resp_inner`, which knows the limits a deeper one runs into
/// (`LUA_SCRIPT_RESP_ENCODE_MAX_DEPTH`, the chains of one-element tables).
const FAST_REPLY_MAX_DEPTH: u32 = 32;

/// Write the value at `idx` of Lua's stack as `lua_to_resp_inner` writes it,
/// for the shapes nearly every script returns: nil, booleans, numbers,
/// strings, `{ok = ...}`, `{err = ...}` (as the whole reply) and arrays of
/// those. False, with what was written to be thrown away, for anything else:
/// a table with `double`, `big_number`, `verbatim_string`, `set` or `map`,
/// an error inside an array, a reply deeper than [`FAST_REPLY_MAX_DEPTH`].
///
/// Nothing here raises a Lua error, so nothing here can be jumped over: the
/// table lookups are raw, the keys are C strings Lua keeps cached, and no
/// value is converted in place (`lua_tolstring` only of strings).
unsafe fn write_reply(
    state: *mut mlua::ffi::lua_State,
    idx: std::ffi::c_int,
    out: &mut Vec<u8>,
    depth: u32,
    protocol: ReplyProtocol,
) -> bool {
    use crate::resp::write::push_decimal;
    use mlua::ffi;
    let null = |out: &mut Vec<u8>| {
        out.extend_from_slice(if protocol.client >= 3 {
            b"_\r\n"
        } else {
            b"$-1\r\n"
        })
    };
    let integer = |out: &mut Vec<u8>, n: i64| {
        out.push(b':');
        if n < 0 {
            out.push(b'-');
        }
        push_decimal(out, n.unsigned_abs());
        out.extend_from_slice(b"\r\n");
    };
    unsafe {
        match ffi::lua_type(state, idx) {
            ffi::LUA_TBOOLEAN => {
                let b = ffi::lua_toboolean(state, idx) != 0;
                if protocol.script >= 3 {
                    if protocol.client >= 3 {
                        out.extend_from_slice(if b { b"#t\r\n" } else { b"#f\r\n" });
                    } else {
                        integer(out, i64::from(b));
                    }
                } else if b {
                    integer(out, 1);
                } else {
                    null(out);
                }
            }
            ffi::LUA_TNUMBER => {
                if ffi::lua_isinteger(state, idx) != 0 {
                    integer(out, ffi::lua_tointeger(state, idx));
                } else {
                    integer(out, lua_number_reply(ffi::lua_tonumber(state, idx)));
                }
            }
            ffi::LUA_TSTRING => {
                let mut len = 0usize;
                let ptr = ffi::lua_tolstring(state, idx, &mut len);
                crate::resp::write::push_header(out, b'$', len);
                out.extend_from_slice(std::slice::from_raw_parts(ptr.cast::<u8>(), len));
                out.extend_from_slice(b"\r\n");
            }
            ffi::LUA_TTABLE => {
                if depth >= FAST_REPLY_MAX_DEPTH || ffi::lua_checkstack(state, 3) == 0 {
                    return false;
                }
                // An array is written up to its first nil.
                let mut count: ffi::lua_Integer = 0;
                while ffi::lua_rawgeti(state, idx, count + 1) != ffi::LUA_TNIL {
                    ffi::lua_pop(state, 1);
                    count += 1;
                }
                ffi::lua_pop(state, 1);
                // A short table holding nothing but those has none of the
                // keys looked for below: walked, it is known to have no other
                // key at all, which costs less than asking for seven.
                if count > PLAIN_ARRAY_WALK || !holds_only(state, idx, count) {
                    ffi::lua_pushstring(state, c"ok".as_ptr());
                    if ffi::lua_rawget(state, idx) == ffi::LUA_TSTRING {
                        let mut len = 0usize;
                        let ptr = ffi::lua_tolstring(state, -1, &mut len);
                        let start = out.len();
                        out.push(b'+');
                        out.extend_from_slice(std::slice::from_raw_parts(ptr.cast::<u8>(), len));
                        ffi::lua_pop(state, 1);
                        for byte in &mut out[start + 1..] {
                            if matches!(*byte, b'\r' | b'\n') {
                                *byte = b' ';
                            }
                        }
                        out.extend_from_slice(b"\r\n");
                        return true;
                    }
                    ffi::lua_pop(state, 1);
                    // `{err = ...}`, as the whole reply only: an error reply is
                    // counted (`INFO errorstats`) as it is written, and one
                    // inside an array would be counted again if the rest of the
                    // array were then left to `lua_to_resp_inner`.
                    ffi::lua_pushstring(state, c"err".as_ptr());
                    if ffi::lua_rawget(state, idx) == ffi::LUA_TSTRING {
                        if depth > 0 {
                            ffi::lua_pop(state, 1);
                            return false;
                        }
                        let mut len = 0usize;
                        let ptr = ffi::lua_tolstring(state, -1, &mut len);
                        let text = String::from_utf8_lossy(std::slice::from_raw_parts(
                            ptr.cast::<u8>(),
                            len,
                        ))
                        .into_owned();
                        ffi::lua_pop(state, 1);
                        out.extend_from_slice(&resp_error(&text));
                        return true;
                    }
                    ffi::lua_pop(state, 1);
                    for key in [c"double", c"big_number", c"verbatim_string", c"set", c"map"] {
                        ffi::lua_pushstring(state, key.as_ptr());
                        let kind = ffi::lua_rawget(state, idx);
                        ffi::lua_pop(state, 1);
                        if kind != ffi::LUA_TNIL {
                            return false;
                        }
                    }
                }
                crate::resp::write::push_header(out, b'*', count as usize);
                for at in 1..=count {
                    ffi::lua_rawgeti(state, idx, at);
                    let item = ffi::lua_gettop(state);
                    let written = write_reply(state, item, out, depth + 1, protocol);
                    ffi::lua_pop(state, 1);
                    if !written {
                        return false;
                    }
                }
            }
            // Nil; and functions, coroutines and userdata: a null, as in Redis.
            _ => null(out),
        }
    }
    true
}

/// The longest array `write_reply` walks to see whether it holds anything
/// else: past this, asking for the seven keys is the cheaper.
const PLAIN_ARRAY_WALK: mlua::ffi::lua_Integer = 16;

/// Whether the table at `idx` holds exactly `count` entries (which are then
/// its keys 1 to `count`): walked with `lua_next`, which raises no error for
/// keys it gave itself.
unsafe fn holds_only(
    state: *mut mlua::ffi::lua_State,
    idx: std::ffi::c_int,
    count: mlua::ffi::lua_Integer,
) -> bool {
    use mlua::ffi;
    let mut entries: mlua::ffi::lua_Integer = 0;
    unsafe {
        ffi::lua_pushnil(state);
        while ffi::lua_next(state, idx) != 0 {
            ffi::lua_pop(state, 1);
            entries += 1;
            if entries > count {
                ffi::lua_pop(state, 1);
                return false;
            }
        }
    }
    entries == count
}

/// The protocols a script's reply is written in, as Redis's
/// `luaReplyToRedisReply` writes it. Every kind of reply is shaped for the
/// client's protocol: a null is `_` to a RESP3 client and `$-1` to a RESP2
/// one, and so are doubles, maps and sets. The script's own protocol
/// (`redis.setresp`) decides only what a Lua boolean is: under 2, `true` is
/// the integer 1 and `false` is a null (#431); under 3, they are booleans,
/// `#t`/`#f` to a RESP3 client and `:1`/`:0` to a RESP2 one.
#[derive(Clone, Copy)]
struct ReplyProtocol {
    client: u8,
    script: u8,
}

impl ReplyProtocol {
    /// The running script's: the client's protocol as its connection loop
    /// gave it (`with_client_resp`), or else the `Ctx`'s (a transaction's
    /// `EXEC` runs a script on the connection's own `Ctx`).
    fn current() -> Self {
        let given = CLIENT_RESP.get();
        SCRIPT_EVAL
            .with(|c| {
                c.borrow().as_ref().map(|se| {
                    let client = if given != 0 {
                        given
                    } else {
                        // SAFETY: `ctx_addr` is the running script's `Ctx`,
                        // which outlives the script and the conversion of
                        // its reply.
                        unsafe { &*(se.ctx_addr as *const Ctx<'_>) }.resp
                            & crate::commands::ctx::RESP_VERSION
                    };
                    Self {
                        client,
                        script: se.script_resp,
                    }
                })
            })
            .unwrap_or(Self {
                client: 2,
                script: 2,
            })
    }
}

/// Matches Redis `luaReplyToRedisReply` nesting limits (stack / safeguard); cyclic tables must not
/// blow the Rust stack or hang forever.
const LUA_SCRIPT_RESP_ENCODE_MAX_DEPTH: u32 = 64;
/// Singleton-array chains (`{ [1] = { ... } }`), including cycles — Redis streams `*1\r\n` until limit.
const LUA_SINGLETON_CHAIN_MAX_HOPS: u32 = 8000;

fn lua_table_key_is_one(k: &LuaValue) -> bool {
    match k {
        LuaValue::Integer(i) => *i == 1,
        LuaValue::Number(n) => *n == 1.0,
        _ => false,
    }
}

fn lua_table_is_pure_singleton_array(t: &LuaTable) -> LuaResult<bool> {
    let mut count = 0usize;
    let mut key_ok = false;
    for pair in t.clone().pairs::<LuaValue, LuaValue>() {
        let (k, _) = pair?;
        count += 1;
        if count > 1 {
            return Ok(false);
        }
        key_ok = lua_table_key_is_one(&k);
    }
    Ok(count == 1 && key_ok)
}

/// Fast path for nested `{ [1] = sub }` lists (and two-node cycles). Matches Redis `luaReplyToRedisReply`.
fn lua_try_encode_singleton_chain(
    lua: &Lua,
    start: LuaTable,
    depth: u32,
    protocol: ReplyProtocol,
) -> LuaResult<Option<Vec<u8>>> {
    if !lua_table_is_pure_singleton_array(&start)? {
        return Ok(None);
    }
    let mut out = Vec::new();
    let mut cur = start;
    let mut hops = 0u32;

    loop {
        let v1 = cur.raw_get::<LuaValue>(1)?;
        match v1 {
            LuaValue::Table(next) => {
                if !lua_table_is_pure_singleton_array(&cur)? {
                    return Ok(None);
                }
                out.extend_from_slice(b"*1\r\n");
                hops += 1;
                if hops >= LUA_SINGLETON_CHAIN_MAX_HOPS {
                    out.extend_from_slice(b"-ERR reached lua stack limit\r\n");
                    return Ok(Some(out));
                }
                cur = next;
            }
            leaf => {
                if !lua_table_is_pure_singleton_array(&cur)? {
                    return Ok(None);
                }
                out.extend_from_slice(b"*1\r\n");
                let encoded = lua_to_resp_inner(lua, leaf, depth.saturating_add(1), protocol)?;
                out.extend_from_slice(&encoded);
                return Ok(Some(out));
            }
        }
    }
}

#[allow(clippy::only_used_in_recursion)]
fn lua_to_resp_inner(
    lua: &Lua,
    val: LuaValue,
    depth: u32,
    protocol: ReplyProtocol,
) -> LuaResult<Vec<u8>> {
    if depth > LUA_SCRIPT_RESP_ENCODE_MAX_DEPTH {
        return Err(LuaError::RuntimeError("reached lua stack limit".into()));
    }
    let next_depth = depth.saturating_add(1);
    match val {
        LuaNil => Ok(resp_null_for(protocol.client)),
        LuaValue::Boolean(b) => Ok(if protocol.script >= 3 {
            if protocol.client >= 3 {
                resp_bool_resp3(b)
            } else {
                resp_integer(i64::from(b))
            }
        } else if b {
            resp_integer(1)
        } else {
            resp_null_for(protocol.client)
        }),
        LuaValue::Integer(n) => Ok(resp_integer(n)),
        LuaValue::Number(n) => Ok(resp_integer(lua_number_reply(n))),
        LuaValue::String(s) => Ok(resp_bulk(s.as_bytes().as_ref())),
        LuaValue::Table(t) => {
            let eff_resp = protocol.client;

            // Match Redis `luaReplyToRedisReply` in script_lua.c: status/error/array slots use
            // `lua_rawget`, and numeric indices use `lua_rawget` in a loop. Metamethods must not
            // run during RESP conversion (otherwise empty tables with __index would error or run
            // redis.call side effects). A status is looked for first: Redis
            // looks for an error first, which differs only for a table with
            // both, and costs every status reply a lookup more.
            if let Ok(LuaValue::String(ok_s)) = t.raw_get::<LuaValue>("ok") {
                // A status is one line: Redis sends its bytes as they are,
                // with line breaks made spaces.
                let text = ok_s.as_bytes();
                let mut out = Vec::with_capacity(text.len() + 3);
                out.push(b'+');
                out.extend_from_slice(&text);
                if memchr::memchr2(b'\r', b'\n', &out[1..]).is_some() {
                    for byte in &mut out[1..] {
                        if matches!(*byte, b'\r' | b'\n') {
                            *byte = b' ';
                        }
                    }
                }
                out.extend_from_slice(b"\r\n");
                return Ok(out);
            }
            if let Ok(LuaValue::String(err_s)) = t.raw_get::<LuaValue>("err") {
                let st = err_s.to_string_lossy();
                return Ok(resp_error(st.as_ref()));
            }
            if let Ok(v) = t.raw_get::<LuaValue>("double") {
                match v {
                    LuaValue::Number(f) => {
                        if eff_resp >= 3 {
                            return Ok(resp_double_resp3(f));
                        }
                        return Ok(resp_double_bulk(f));
                    }
                    LuaValue::Integer(n) => {
                        let f = n as f64;
                        if eff_resp >= 3 {
                            return Ok(resp_double_resp3(f));
                        }
                        return Ok(resp_double_bulk(f));
                    }
                    _ => {}
                }
            }
            if let Ok(LuaValue::String(bs)) = t.raw_get::<LuaValue>("big_number") {
                let mut s = bs.to_string_lossy().to_string();
                s = s.replace("\r\n", "  ");
                let s = s.trim().to_string();
                if eff_resp >= 3 {
                    return Ok(resp_bignum_resp3(&s));
                }
                return Ok(resp_bulk_str(&s));
            }
            if let Ok(LuaValue::Table(vs)) = t.raw_get::<LuaValue>("verbatim_string") {
                let fmt = match vs.raw_get::<LuaValue>("format")? {
                    LuaValue::String(fs) => fs.to_string_lossy().to_string(),
                    _ => {
                        return Err(LuaError::RuntimeError(
                            "ERR verbatim_string.format must be a string".into(),
                        ));
                    }
                };
                let body = match vs.raw_get::<LuaValue>("string")? {
                    LuaValue::String(ss) => ss.to_string_lossy().to_string(),
                    _ => {
                        return Err(LuaError::RuntimeError(
                            "ERR verbatim_string.string must be a string".into(),
                        ));
                    }
                };
                if eff_resp >= 3 {
                    return Ok(resp_verbatim_resp3(fmt.trim(), body.as_str()));
                }
                return Ok(resp_bulk_str(body.as_str()));
            }
            if let Some(streamed) = lua_try_encode_singleton_chain(lua, t.clone(), depth, protocol)?
            {
                return Ok(streamed);
            }
            if let Ok(LuaValue::Table(set_inner)) = t.raw_get::<LuaValue>("set") {
                let mut parts: Vec<Vec<u8>> = Vec::new();
                for pair in set_inner.clone().pairs::<LuaValue, LuaValue>() {
                    let (k, _) = pair?;
                    parts.push(lua_to_resp_inner(lua, k, next_depth, protocol)?);
                }
                if eff_resp >= 3 {
                    return Ok(resp_set_resp3(parts));
                }
                return Ok(resp_array(parts));
            }
            if let Ok(LuaValue::Table(map_inner)) = t.raw_get::<LuaValue>("map") {
                let mut chunks: Vec<Vec<u8>> = Vec::new();
                for pair in map_inner.clone().pairs::<LuaValue, LuaValue>() {
                    let (k, v) = pair?;
                    chunks.push(lua_to_resp_inner(lua, k, next_depth, protocol)?);
                    chunks.push(lua_to_resp_inner(lua, v, next_depth, protocol)?);
                }
                if eff_resp >= 3 {
                    return Ok(resp_map(chunks));
                }
                return Ok(resp_array(chunks));
            }
            let mut items: Vec<Vec<u8>> = Vec::new();
            let mut i = 1i64;
            loop {
                match t.raw_get::<LuaValue>(i) {
                    Ok(LuaNil) => break,
                    Ok(v) => items.push(lua_to_resp_inner(lua, v, next_depth, protocol)?),
                    Err(e) => return Err(e),
                }
                i += 1;
            }
            Ok(resp_array(items))
        }
        // Functions, coroutines and userdata: a null, as in Redis.
        _ => Ok(resp_null_for(protocol.client)),
    }
}

fn validate_library_name(name: &str) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(
            "ERR Library names can only contain letters, numbers, or underscores(_) and must be at least one character long".into(),
        );
    }
    Ok(())
}

fn parse_shebang(body: &str) -> Result<(String, String), String> {
    let first_line = body.lines().next().unwrap_or("").trim_end();
    let Some(shebang) = first_line.strip_prefix("#!") else {
        return Err("ERR Missing library metadata".into());
    };
    // `#!<engine> name=<library>`: the engine is what follows `#!` at once,
    // so `#! name=x` names no engine.
    let mut parts = shebang.split(' ');
    let engine = parts.next().unwrap_or("");
    if !engine.eq_ignore_ascii_case("lua") {
        return Err(format!("ERR Engine '{engine}' not found"));
    }
    let mut name = None;
    for part in parts.filter(|part| !part.is_empty()) {
        let Some(given) = part.strip_prefix("name=") else {
            return Err(format!("ERR Invalid metadata value given: {part}"));
        };
        if name.is_some() {
            return Err(
                "ERR Invalid metadata value, name argument was given multiple times".into(),
            );
        }
        name = Some(given.trim_matches('"').to_string());
    }
    let name = name.ok_or_else(|| "ERR Library name was not given".to_string())?;
    validate_library_name(&name)?;
    Ok(("LUA".into(), name))
}

fn strip_shebang_for_lua(body: &str) -> String {
    let t = body.trim_start();
    if t.starts_with("#!") {
        // From the line break on, as Redis gives Lua a library: the lines
        // keep their numbers, the shebang being line 1 (#1054).
        if let Some(nl) = body.find('\n') {
            body[nl..].to_string()
        } else {
            String::new()
        }
    } else {
        body.to_string()
    }
}

/// 2^63, as a float: where a float stops fitting in an `i64`.
const TWO_TO_63: f64 = 9_223_372_036_854_775_808.0;

/// A Lua float as `redis.call` passes it to a command, as Redis writes one
/// (#747): an integer within 2^62 in plain digits, and anything else as its
/// shortest round-trip digits, in plain notation while that stays short
/// (`1000000000000000.5`, `9223372036854776000`, `0.00001`) and in
/// exponent notation past that (`1e+20`, `1e-7`). `0.01` stays `0.01`, for
/// sub-second sleeps. (An integer, Lua 5.4's other kind of number, is
/// written in plain digits.)
fn lua_float_redis_arg(n: f64) -> Vec<u8> {
    const LIMIT: f64 = 4_611_686_018_427_387_904.0; // 2^62
    if (-LIMIT..=LIMIT).contains(&n) && n.trunc() == n {
        return (n as i64).to_string().into_bytes();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n.is_nan() {
        return format!("{sign}nan").into_bytes();
    }
    if n.is_infinite() {
        return format!("{sign}inf").into_bytes();
    }
    // The shortest digits that read back as `n`, and the power of ten of
    // the first: "1.5e300" is digits "15", exponent 300.
    let scientific = format!("{:e}", n.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let count = digits.len() as i32;
    // The power of ten of the last digit.
    let last = exponent - (count - 1);
    let magnitude = exponent.abs();
    let text = if last >= 0 && magnitude < count + 7 {
        format!("{digits}{}", "0".repeat(last as usize))
    } else if last < 0 && (last > -7 || magnitude < 4) {
        let point = count + last;
        if point <= 0 {
            format!("0.{}{digits}", "0".repeat((-point) as usize))
        } else {
            let (whole, fraction) = digits.split_at(point as usize);
            format!("{whole}.{fraction}")
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        format!("{first}{point}{rest}e{exponent_sign}{magnitude}")
    };
    format!("{sign}{text}").into_bytes()
}

/// A Lua float as an integer reply: cut toward zero, as Redis's
/// `(long long)` cast does on x86-64, which gives the lowest integer for
/// what does not fit (NaN, infinity, 1e30) (#747).
fn lua_number_reply(n: f64) -> i64 {
    if (-TWO_TO_63..TWO_TO_63).contains(&n) {
        n as i64
    } else {
        i64::MIN
    }
}

// ── redis.call ──────────────────────────────────────────────────────────────
//
// A script calls `redis.call` ten or twenty times, and what each call cost
// around the command it ran was more than the command: a wrapper that takes
// every argument out of Lua as a value with a reference of its own, hands
// them over as a list, and takes the result back the same way. So
// `redis.call` is a C function, as Lua means them: it reads its arguments
// where they are on Lua's stack, runs the command, and puts the reply on the
// stack as the Lua values it becomes.
//
// It makes the replies nearly every command gives — an integer, a string,
// nil, a status, a list of those — and nothing else. An error, a reply of
// RESP3's kinds, an argument that is not a string or a number: for those it
// sets what it has aside and calls what `redis.call` used to be, which
// raises the error or builds the value exactly as before. Nothing about what
// a script sees is decided here that was not decided there.

/// What `bridge` leaves for `reply_set_aside`.
enum SetAside {
    /// The command ran; this is its reply.
    Reply(Vec<u8>),
    /// It did not: this is why.
    Refused(&'static str),
}

thread_local! {
    static SET_ASIDE: RefCell<Option<SetAside>> = const { RefCell::new(None) };
}

fn set_aside(what: SetAside) {
    SET_ASIDE.with(|aside| *aside.borrow_mut() = Some(what));
}

/// The names, in Lua's registry, of what finishes a call `bridge` does not.
const REST_OF_CALL: &str = "__kividb_rest_of_call";
const REST_OF_PCALL: &str = "__kividb_rest_of_pcall";

/// What `redis.call` returns or raises for what was set aside.
fn reply_set_aside(lua: &Lua) -> LuaResult<LuaValue> {
    match SET_ASIDE.with(|aside| aside.borrow_mut().take()) {
        Some(SetAside::Reply(resp)) => resp_to_lua(lua, &resp),
        Some(SetAside::Refused(why)) => Err(LuaError::RuntimeError(why.into())),
        None => Err(LuaError::RuntimeError(
            "redis.call outside EVAL/FCALL".into(),
        )),
    }
}

unsafe extern "C-unwind" fn redis_call(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    unsafe { bridge(state, c"__kividb_rest_of_call") }
}

unsafe extern "C-unwind" fn redis_pcall(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    unsafe { bridge(state, c"__kividb_rest_of_pcall") }
}

/// `redis.call` and `redis.pcall`: run the command, and return its reply or
/// leave it to `rest`.
///
/// A Lua error leaves a C function by a jump past everything in it, so
/// nothing of Rust's that needs dropping may be alive when one can be
/// raised. All of it lives inside `run_and_push`; by the time `rest` is
/// called, which is the only thing here that raises, there is nothing.
unsafe fn bridge(state: *mut mlua::ffi::lua_State, rest: &std::ffi::CStr) -> std::ffi::c_int {
    use mlua::ffi;
    SCRIPT_CALLS.set(SCRIPT_CALLS.get().wrapping_add(1));
    // A panic must not travel through Lua's frames.
    let pushed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        run_and_push(state)
    }))
    .unwrap_or_else(|_| {
        set_aside(SetAside::Refused("ERR the command failed unexpectedly"));
        false
    });
    if pushed {
        return 1;
    }
    unsafe {
        ffi::lua_settop(state, 0);
        ffi::lua_getfield(state, ffi::LUA_REGISTRYINDEX, rest.as_ptr());
        ffi::lua_call(state, 0, 1);
    }
    1
}

/// Run the command on Lua's stack. True if its reply is now on the stack;
/// false if it, or the reason it was not run, has been set aside.
unsafe fn run_and_push(state: *mut mlua::ffi::lua_State) -> bool {
    use mlua::ffi;
    let Some((addr, read_only, resp)) = SCRIPT_EVAL.with(|c| {
        c.borrow()
            .as_ref()
            .map(|s| (s.ctx_addr, s.read_only, s.script_resp))
    }) else {
        set_aside(SetAside::Refused("redis.call outside EVAL/FCALL"));
        return false;
    };

    let count = unsafe { ffi::lua_gettop(state) };
    if count == 0 {
        set_aside(SetAside::Refused(
            "ERR Please specify at least one argument for redis.call()",
        ));
        return false;
    }
    // A string is used where Lua has it; a number is written out, into
    // `written`, and used where it was written: the bytes of each stay where
    // they are as `written` grows (#901: one list of arguments, not two).
    let mut written: Vec<Vec<u8>> = Vec::new();
    let mut cmd: Vec<&[u8]> = Vec::with_capacity(count as usize);
    for index in 1..=count {
        let bytes = match unsafe { ffi::lua_type(state, index) } {
            ffi::LUA_TSTRING => {
                let mut len = 0usize;
                let ptr = unsafe { ffi::lua_tolstring(state, index, &mut len) };
                // SAFETY: Lua keeps a string that is on its stack, and these
                // stay on it until this function returns.
                cmd.push(unsafe { std::slice::from_raw_parts(ptr.cast(), len) });
                continue;
            }
            ffi::LUA_TNUMBER => {
                if unsafe { ffi::lua_isinteger(state, index) } != 0 {
                    unsafe { ffi::lua_tointeger(state, index) }
                        .to_string()
                        .into_bytes()
                } else {
                    lua_float_redis_arg(unsafe { ffi::lua_tonumber(state, index) })
                }
            }
            ffi::LUA_TBOOLEAN => {
                if unsafe { ffi::lua_toboolean(state, index) } != 0 {
                    b"1".to_vec()
                } else {
                    b"0".to_vec()
                }
            }
            _ => {
                set_aside(SetAside::Refused(
                    "ERR Lua redis lib command arguments must be strings or integers",
                ));
                return false;
            }
        };
        // SAFETY: the bytes are on the heap, held by `written`, which keeps
        // them, unchanged and in place, until this function returns.
        cmd.push(unsafe { std::slice::from_raw_parts(bytes.as_ptr(), bytes.len()) });
        written.push(bytes);
    }

    let ctx = unsafe { &mut *(addr as *mut Ctx<'_>) };
    let reply = execute_command_from_script(ctx, cmd, read_only);
    // RESP3's kinds (`redis.setresp(3)`) are the old path's.
    if resp == 2 && unsafe { push_reply(state, &reply) } {
        return true;
    }
    // Under `redis.setresp(3)` the script is a RESP3 client: a command's
    // whole-reply null (`$-1`, `*-1`, which the dispatcher rewrites for a
    // RESP3 connection) is RESP3's `_`, and so a Lua nil, not false.
    let reply = if resp >= 3 {
        crate::resp::write::resp3_normalize_null(reply)
    } else {
        reply
    };
    set_aside(SetAside::Reply(reply));
    false
}

/// Put `reply` on Lua's stack as the value it is in Lua. False, with the
/// stack as it was, if it is not one of the kinds made here.
unsafe fn push_reply(state: *mut mlua::ffi::lua_State, reply: &[u8]) -> bool {
    use mlua::ffi;
    let top = unsafe { ffi::lua_gettop(state) };
    match unsafe { push_value(state, reply, 0, 0) } {
        Some(end) if end == reply.len() => true,
        _ => {
            unsafe { ffi::lua_settop(state, top) };
            false
        }
    }
}

/// One value of `buf`, from `pos`: where the next begins, or `None` for a
/// kind not made here (with whatever was pushed on the way left for the
/// caller to remove).
unsafe fn push_value(
    state: *mut mlua::ffi::lua_State,
    buf: &[u8],
    pos: usize,
    depth: u32,
) -> Option<usize> {
    use mlua::ffi;
    let kind = *buf.get(pos)?;
    let line_end = pos + 1 + memchr::memchr(b'\r', buf.get(pos + 1..)?)?;
    if buf.get(line_end + 1) != Some(&b'\n') {
        return None;
    }
    let line = &buf[pos + 1..line_end];
    let number = |line: &[u8]| std::str::from_utf8(line).ok()?.parse::<i64>().ok();
    // A table and the value going into it, for each level of nesting.
    if depth > 64 || unsafe { ffi::lua_checkstack(state, 4) } == 0 {
        return None;
    }
    match kind {
        b':' => {
            unsafe { ffi::lua_pushinteger(state, number(line)?) };
            Some(line_end + 2)
        }
        b'$' => {
            let len = number(line)?;
            if len == -1 {
                // A nil bulk is false in Lua, as in Redis.
                unsafe { ffi::lua_pushboolean(state, 0) };
                return Some(line_end + 2);
            }
            let start = line_end + 2;
            let end = start.checked_add(usize::try_from(len).ok()?)?;
            let data = buf.get(start..end)?;
            if buf.get(end..end + 2) != Some(b"\r\n") {
                return None;
            }
            unsafe { ffi::lua_pushlstring(state, data.as_ptr().cast(), data.len()) };
            Some(end + 2)
        }
        b'+' => {
            // Every status is a table `{ok = "..."}`, as in Redis.
            std::str::from_utf8(line).ok()?;
            unsafe {
                ffi::lua_createtable(state, 0, 1);
                ffi::lua_pushlstring(state, line.as_ptr().cast(), line.len());
                ffi::lua_setfield(state, -2, c"ok".as_ptr());
            }
            Some(line_end + 2)
        }
        b'*' => {
            let count = number(line)?;
            if count == -1 {
                unsafe { ffi::lua_pushboolean(state, 0) };
                return Some(line_end + 2);
            }
            let count = usize::try_from(count).ok()?;
            unsafe { ffi::lua_createtable(state, count.min(1 << 20) as std::ffi::c_int, 0) };
            let mut next = line_end + 2;
            for index in 1..=count {
                next = unsafe { push_value(state, buf, next, depth + 1) }?;
                unsafe { ffi::lua_rawseti(state, -2, index as ffi::lua_Integer) };
            }
            Some(next)
        }
        // An error, and everything of RESP3.
        _ => None,
    }
}

/// Marks a VM whose `redis.call` and `redis.pcall` are the real ones.
struct RedisHandlersInstalled;

fn install_redis_eval_handlers(lua: &Lua) -> Result<(), String> {
    // Once for a VM: the two functions capture nothing and nothing takes them
    // out again, and making them anew for every script was a twentieth of
    // the time a short script took.
    if lua.app_data_ref::<RedisHandlersInstalled>().is_some() {
        return Ok(());
    }
    // What a script calls is a C function of Lua's own (`bridge`). What that
    // leaves — an error, a reply in a shape it does not make itself — it
    // hands, already run, to one of these two, which are what `redis.call`
    // and `redis.pcall` used to be from that point on.
    let call_fn = lua
        .create_function(|lua, ()| reply_set_aside(lua))
        .map_err(|e| e.to_string())?;
    lua.set_named_registry_value(REST_OF_CALL, call_fn)
        .map_err(|e| e.to_string())?;

    let redis_table: LuaTable = lua
        .named_registry_value("__kividb_redis_inner")
        .map_err(|e| e.to_string())?;
    // SAFETY: `redis_call` keeps to the rules of a Lua C function: see `bridge`.
    let fast_call = unsafe { lua.create_c_function(redis_call) }.map_err(|e| e.to_string())?;
    redis_table
        .set("call", fast_call)
        .map_err(|e| e.to_string())?;

    // `redis.pcall` mirrors `redis.call` but catches Redis error replies and returns them as
    // `{err = bare_msg}` instead of raising a Lua error.  We call `execute_redis_from_lua`
    // directly (not through `call.call()`) so that mlua's `protect_lua!` traceback handler never
    // wraps the message — the `err` field must contain the bare Redis error string, matching Redis.
    let pcall_fn = lua
        .create_function(|lua, ()| match reply_set_aside(lua) {
            Ok(v) => Ok(v),
            Err(LuaError::RuntimeError(msg)) => {
                let t = lua.create_table()?;
                t.set("err", msg)?;
                Ok(LuaValue::Table(t))
            }
            Err(e) => Err(e),
        })
        .map_err(|e| e.to_string())?;
    lua.set_named_registry_value(REST_OF_PCALL, pcall_fn)
        .map_err(|e| e.to_string())?;
    // SAFETY: as `redis_call`.
    let fast_pcall = unsafe { lua.create_c_function(redis_pcall) }.map_err(|e| e.to_string())?;
    redis_table
        .set("pcall", fast_pcall)
        .map_err(|e| e.to_string())?;
    lua.set_app_data(RedisHandlersInstalled);
    Ok(())
}

fn set_global_keys_argv<A: AsRef<[u8]>>(lua: &Lua, keys: &[A], argv: &[A]) -> Result<(), String> {
    // Both tables are made on Lua's own stack, in one protected call: the
    // strings go from the command straight into the tables, with no value
    // of mlua's made for any of them on the way.
    //
    // SAFETY: the closure leaves the stack as it found it, and runs
    // protected, so that Lua running out of memory is an error returned and
    // not a jump out of here.
    unsafe {
        lua.exec_raw::<()>((), |state| {
            use mlua::ffi;
            ffi::lua_checkstack(state, 8);
            ffi::lua_rawgeti(state, ffi::LUA_REGISTRYINDEX, ffi::LUA_RIDX_GLOBALS);
            let globals = ffi::lua_gettop(state);
            // The two names are looked up once, and copied where wanted.
            ffi::lua_pushstring(state, c"KEYS".as_ptr());
            ffi::lua_pushstring(state, c"ARGV".as_ptr());
            let (keys_name, argv_name) = (globals + 1, globals + 2);
            // KEYS and ARGV are unset before the next call's are built: what
            // runs while they are (a collection can) does not see the last
            // call's. Both keys are in the table already, so this allocates
            // nothing.
            for name in [keys_name, argv_name] {
                ffi::lua_pushvalue(state, name);
                ffi::lua_pushnil(state);
                ffi::lua_rawset(state, globals);
            }
            for (name, items) in [(keys_name, keys), (argv_name, argv)] {
                ffi::lua_pushvalue(state, name);
                ffi::lua_createtable(state, items.len() as std::ffi::c_int, 0);
                for (at, item) in items.iter().enumerate() {
                    let item = item.as_ref();
                    ffi::lua_pushlstring(state, item.as_ptr().cast(), item.len());
                    ffi::lua_rawseti(state, -2, (at + 1) as ffi::lua_Integer);
                }
                // Raw: past the `__newindex` that protects the globals.
                ffi::lua_rawset(state, globals);
            }
            ffi::lua_settop(state, globals - 1);
        })
    }
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn handle(ctx: &mut Ctx, name: &str) -> Option<Vec<u8>> {
    match name {
        "EVAL" => Some(eval(ctx, false, false)),
        "EVALSHA" => Some(eval(ctx, true, false)),
        "EVAL_RO" => Some(eval(ctx, false, true)),
        "EVALSHA_RO" => Some(eval(ctx, true, true)),
        "SCRIPT" => Some(script_cmd(ctx)),
        "FUNCTION" => Some(redis_function_dispatch(ctx)),
        "FCALL" => Some(fcall(ctx, false)),
        "FCALL_RO" => Some(fcall(ctx, true)),
        _ => None,
    }
}

fn eval(ctx: &mut Ctx, use_sha: bool, read_only: bool) -> Vec<u8> {
    if ctx.cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'eval' command");
    }

    let source: Arc<str> = if use_sha {
        let sha = match std::str::from_utf8(ctx.cmd[1]) {
            Ok(s) => s,
            Err(_) => return resp_error("ERR invalid SHA1"),
        };
        // As clients send it, nearly always: lower case already. All of it
        // is looked at, with no end at the first capital: that is done many
        // bytes at a time.
        let lowered;
        let sha = if sha
            .bytes()
            .fold(false, |any, b| any | b.is_ascii_uppercase())
        {
            lowered = sha.to_lowercase();
            lowered.as_str()
        } else {
            sha
        };
        let found = script_store().read().get(sha).cloned();
        match found {
            Some(src) => {
                eval_script_used(sha);
                src
            }
            None => return resp_error("NOSCRIPT No matching script. Please use EVAL."),
        }
    } else {
        let source = match std::str::from_utf8(ctx.cmd[1]) {
            Ok(s) => s,
            Err(_) => return resp_error("ERR script is not valid UTF-8"),
        };
        // The stored copy, so that a script sent again and again is the one
        // already compiled (see `compiled_script`).
        let sha = sha1_hex(source);
        let stored = script_store().read().get(&sha).cloned();
        if let Some(stored) = stored {
            eval_script_used(&sha);
            stored
        } else {
            let mut added = false;
            let stored = script_store()
                .write()
                .entry(sha.clone())
                .or_insert_with(|| {
                    added = true;
                    Arc::from(source)
                })
                .clone();
            if added {
                eval_script_added(&sha);
            }
            stored
        }
    };

    let numkeys_raw: i64 = match crate::commands::helpers::integer_arg(
        ctx.cmd[2],
        crate::commands::helpers::applying_stream(ctx),
    ) {
        Some(n) => n,
        None => return resp_error("ERR value is not an integer or out of range"),
    };
    if numkeys_raw < 0 {
        return resp_error("ERR Number of keys can't be negative");
    }
    let numkeys = numkeys_raw as usize;

    if ctx.cmd.len() < 3 + numkeys {
        return resp_error("ERR wrong number of arguments for 'eval' command");
    }

    // A script that keeps to its keys, none of them with a hash tag, here
    // with the command gate alone: from now on a command locks keys without
    // a tag too, and the next such script runs beside others under its keys'
    // locks (`tag_locks::lock_untagged_keys_for`). With the gate alone, no
    // command is between its look at whether to lock its keys and its end.
    // Any other script run alone: if none such has run for a while, they
    // stop being locked (`tag_locks::maybe_clear_untagged`).
    if !ctx.apply_replication && crate::command_gate::alone_on_this_thread() {
        if crate::tag_locks::untagged_keys_locked() {
            crate::tag_locks::maybe_clear_untagged();
        } else if crate::tag_locks::parallel_scripts() {
            crate::tag_locks::lock_untagged_keys_for(&ctx.cmd);
        }
    }

    // The arguments where they are, not copies: they are copied once, into
    // the Lua strings the script sees. (What they point at is the caller's
    // and outlives the script; `ctx.cmd` itself is swapped by each
    // `redis.call`, which is why these are taken out of it first.) One
    // list, the keys first.
    let args: Vec<&[u8]> = ctx.cmd[3..].to_vec();

    let ctx_ptr: *mut Ctx = ctx;

    let registry = ctx.client_registry;
    let client_id = ctx.client_id;
    count_script_commands(registry, client_id, || {
        match try_with_lua(Vm::Eval, |lua| {
            eval_script(lua, ctx_ptr, &source, &args, numkeys, read_only)
        }) {
            Ok(Ok(resp)) => resp,
            Ok(Err(e)) => script_error_to_resp(&e, &sha1_hex(&source)),
            Err(LuaVmBusy) => resp_error(
                "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.",
            ),
        }
    })
}

fn strip_after_line_colon(s: &str) -> Option<&str> {
    for (i, c) in s.char_indices() {
        if c == ':' {
            let rest = &s[i + 1..];
            let digit_len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            if digit_len == 0 {
                continue;
            }
            let after_digits = &rest[digit_len..];
            if let Some(rest) = after_digits.strip_prefix(':') {
                return Some(rest.trim_start());
            }
        }
    }
    None
}

/// Redis Tcl (`tests/unit/scripting.tcl`) matches `*attempt to index a nil value script*` — the
/// substring must appear contiguously after chunk-prefix stripping; Lua often emits only
/// `attempt to index a nil value` or adds `(field '…')` in the middle.
fn normalize_redis_eval_nil_index_error(s: String) -> String {
    let t = s.trim();
    if t.starts_with("attempt to index a nil value")
        && !t.contains("attempt to index a nil value script")
    {
        return "attempt to index a nil value script".to_string();
    }
    s
}

/// How Redis words an `EVAL`'d script that does not compile, before Lua's
/// message: as `SCRIPT LOAD` says it ([`script_compiles`]).
const SCRIPT_COMPILE_ERROR: &str = "ERR Error compiling script (new function): ";

/// The place Lua puts before a message from a script's code
/// (`user_script:3: `, `user_function:7: `): the chunk, the line and what
/// follows.
fn place_prefix(message: &str) -> Option<(&'static str, &str, &str)> {
    ["user_script", "user_function"]
        .into_iter()
        .find_map(|chunk| {
            let rest = message.strip_prefix(chunk)?.strip_prefix(':')?;
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                return None;
            }
            Some((chunk, &rest[..digits], rest[digits..].strip_prefix(": ")?))
        })
}

/// `attempt to index a nil value`, behind whatever places come before it,
/// without what Lua 5.4 adds after it (`(local 't')`, `(field 'x')`), as
/// [`normalize_redis_eval_nil_index_error`] has it: Redis's suite matches
/// `*attempt to index a nil value script*`. The same error reads the same,
/// raised where it happened or caught and raised again (#1055 review). Only
/// Lua's note is taken off ([`is_lua_variable_note`]): a message a script
/// wrote itself, `attempt to index a nil value: bad key x`, stays whole, as
/// Redis replies it (#1058 review).
fn index_nil_trimmed(message: &str) -> &str {
    const NIL_INDEX: &str = "attempt to index a nil value";
    let mut rest = message;
    while let Some((_, _, after)) = place_prefix(rest) {
        rest = after;
    }
    match rest.strip_prefix(NIL_INDEX) {
        Some(note) if note.is_empty() || is_lua_variable_note(note) => {
            &message[..message.len() - note.len()]
        }
        _ => message,
    }
}

/// What Lua 5.4 puts after a type error to name what it was used as, and
/// all that follows: ` (local 't')`, ` (global 'x')`, ` (field 'k')`,
/// ` (upvalue 'u')`, ` (method 'm')`, ` (constant 'c')`.
fn is_lua_variable_note(note: &str) -> bool {
    let Some(inner) = note.strip_prefix(" (").and_then(|n| n.strip_suffix("')")) else {
        return false;
    };
    ["local", "global", "field", "upvalue", "method", "constant"]
        .into_iter()
        .any(|kind| {
            inner
                .strip_prefix(kind)
                .is_some_and(|r| r.starts_with(" '"))
        })
}

/// A Lua error that says where in the script it happened (`user_script:3:
/// …`, `user_function:7: …`), kept with that place for the reply's tail,
/// the message as Lua gives it ([`index_nil_trimmed`]) (#1054).
fn placed_error(message: &str) -> Option<String> {
    let (chunk, line, _) = place_prefix(message)?;
    Some(format!(
        "{PLACE_ERROR_MARK}@{chunk}\u{1}{line}\u{1}{}",
        index_nil_trimmed(message)
    ))
}

/// Remove `[chunk]:line:` / `library:line:` prefixes so Tcl `assert_match ERR ...` matches.
fn strip_lua_chunk_prefix(mut s: &str) -> &str {
    loop {
        let next = if s.starts_with("[string ") {
            s.find("]:")
                .and_then(|idx| strip_after_line_colon(&s[idx + 2..]))
        } else {
            strip_after_line_colon(s)
        };
        match next {
            Some(rest) if rest.len() < s.len() => s = rest,
            _ => break,
        }
    }
    s
}

fn redis_simple_error_has_category_prefix(s: &str) -> bool {
    let first = s.split_whitespace().next().unwrap_or("");
    first.len() >= 2
        && first
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == '_' || c == '-')
}

/// What [`remember_error_table`] puts before a table's `err`, then the
/// source as Redis names it (`@user_script`, `@user_function`, `=[C]`) and
/// the line, each followed by a `\u{1}`. Not NUL: mlua reads an error's
/// message as a C string.
const TABLE_ERROR_MARK: &str = "\u{1}kividb-error\u{1}";

thread_local! {
    /// What [`remember_error_table`] kept of the table a script raised last
    /// on this thread: what `tostring` makes of it, then its message, marked.
    /// It lasts until the call it was raised in returns ([`table_errors`]),
    /// or until `error` raises another table, or a value that is not a
    /// string with the place before it. A finalizer's raise is not
    /// kept ([`in_finalizer`]).
    static RAISED_TABLE: RefCell<Option<Box<str>>> = const { RefCell::new(None) };
    /// What [`remember_error_place`] kept of the string a script raised last
    /// on this thread with `error`, and where it left the script from. It
    /// lasts as [`RAISED_TABLE`] does.
    static RAISED_PLACE: RefCell<Option<Box<str>>> = const { RefCell::new(None) };
    /// Whether [`RAISED_TABLE`] or [`RAISED_PLACE`] may hold anything: a call
    /// that succeeds reads this, which is one load, and not those.
    static ERROR_KEPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The source, the line and the message a mark (`TABLE_ERROR_MARK`,
/// `PLACE_ERROR_MARK`) puts in a Lua error's text, up to the traceback
/// after it.
fn marked_error<'s>(s: &'s str, mark: &str) -> Option<(&'s str, &'s str, &'s str)> {
    let at = s.find(mark)?;
    let rest = &s[at + mark.len()..];
    let rest = &rest[..rest.find('\n').unwrap_or(rest.len())];
    let mut parts = rest.splitn(3, '\u{1}');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(source), Some(line), Some(message)) => Some((source, line, message)),
        _ => Some(("@user_script", "1", rest)),
    }
}

/// `collectgarbage`: Lua's own, noting that the script changed the collector
/// when the option does.
unsafe extern "C-unwind" fn script_collectgarbage(
    state: *mut mlua::ffi::lua_State,
) -> std::ffi::c_int {
    use mlua::ffi;
    // SAFETY: Lua calls this with a valid state; the string is read before
    // anything can move it, and nothing here needs dropping should Lua's
    // function raise an error.
    unsafe {
        if ffi::lua_type(state, 1) == ffi::LUA_TSTRING {
            let option = std::ffi::CStr::from_ptr(ffi::lua_tostring(state, 1));
            let change = match option.to_bytes() {
                b"count" | b"collect" | b"step" | b"isrunning" => 0,
                b"generational" => COLLECTOR_SET | COLLECTOR_GENERATIONAL,
                _ => COLLECTOR_SET,
            };
            if change != 0 {
                COLLECTOR_CHANGED.with(|c| c.set(c.get() | change));
            }
        }
        match LUA_COLLECTGARBAGE.get() {
            Some(function) => function(state),
            None => 0,
        }
    }
}

/// Lua's own `collectgarbage`, which [`script_collectgarbage`] calls.
static LUA_COLLECTGARBAGE: OnceLock<mlua::ffi::lua_CFunction> = OnceLock::new();

/// A script changed the collector of its VM ...
const COLLECTOR_SET: u8 = 1;
/// ... and set its generational mode, which has parameters of its own.
const COLLECTOR_GENERATIONAL: u8 = 2;

thread_local! {
    /// What the script this thread runs has changed of its VM's collector.
    static COLLECTOR_CHANGED: Cell<u8> = const { Cell::new(0) };
}

/// The collector as a new VM has it, if the script that ends changed it:
/// running, incremental, with Lua's own parameters (lgc.h). A script that
/// did not costs a look at a flag.
fn put_collector_back(lua: &Lua) {
    const PAUSE: std::ffi::c_int = 200;
    const STEP_MULTIPLIER: std::ffi::c_int = 100;
    const STEP_SIZE: std::ffi::c_int = 13;
    const MINOR_MULTIPLIER: std::ffi::c_int = 20;
    const MAJOR_MULTIPLIER: std::ffi::c_int = 100;
    let changed = COLLECTOR_CHANGED.with(Cell::get);
    if changed == 0 {
        return;
    }
    COLLECTOR_CHANGED.with(|c| c.set(0));
    // SAFETY: `lua_gc` with the arguments each option takes; the closure
    // leaves the stack empty.
    let _ = unsafe {
        lua.exec_raw::<()>((), |state| {
            use mlua::ffi;
            if changed & COLLECTOR_GENERATIONAL != 0 {
                ffi::lua_gc(state, ffi::LUA_GCGEN, MINOR_MULTIPLIER, MAJOR_MULTIPLIER);
            }
            ffi::lua_gc(state, ffi::LUA_GCINC, PAUSE, STEP_MULTIPLIER, STEP_SIZE);
            ffi::lua_gc(state, ffi::LUA_GCRESTART, 0);
        })
    };
}

/// `error` in scripts: Lua's own (`luaB_error`), but a table it raises is
/// kept by [`remember_error_table`] first.
unsafe extern "C-unwind" fn script_error(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    unsafe {
        let level = mlua::ffi::luaL_optinteger(state, 2, 1) as std::ffi::c_int;
        mlua::ffi::lua_settop(state, 1);
        raise_script_error(state, level)
    }
}

/// `assert` in scripts: Lua 5.1's, which Redis has (#90). Its message is a
/// string or a number, given the place it was raised at, and
/// `assertion failed!` without one; a table is refused.
unsafe extern "C-unwind" fn script_assert(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    use mlua::ffi;
    unsafe {
        if ffi::lua_toboolean(state, 1) != 0 {
            return ffi::lua_gettop(state);
        }
        if ffi::lua_type(state, 1) == ffi::LUA_TNONE {
            return ffi::luaL_error(
                state,
                c"bad argument #1 to '%s' (value expected)".as_ptr(),
                called_as(state),
            );
        }
        if ffi::lua_type(state, 2) > ffi::LUA_TNIL && ffi::lua_isstring(state, 2) == 0 {
            return ffi::luaL_error(
                state,
                c"bad argument #2 to '%s' (string expected, got %s)".as_ptr(),
                called_as(state),
                ffi::luaL_typename(state, 2),
            );
        }
        let message = ffi::luaL_optstring(state, 2, c"assertion failed!".as_ptr());
        ffi::luaL_error(state, c"%s".as_ptr(), message)
    }
}

/// `math.min` in scripts: a string that reads as a number is one, as in Lua
/// 5.1 and in the other functions of `math`. 5.4's compares it as a string.
unsafe extern "C-unwind" fn script_min(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    unsafe {
        first_by(state, |state, a, b| {
            mlua::ffi::lua_compare(state, a, b, mlua::ffi::LUA_OPLT)
        })
    }
}

/// `math.max`, as [`script_min`].
unsafe extern "C-unwind" fn script_max(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    unsafe {
        first_by(state, |state, a, b| {
            mlua::ffi::lua_compare(state, b, a, mlua::ffi::LUA_OPLT)
        })
    }
}

/// The string at `at` as the number Lua 5.1 reads it for (`luaO_str2d`): what C's
/// `strtod` takes, with space after it or none. `None` for anything else.
unsafe fn lua51_text_number(state: *mut mlua::ffi::lua_State, at: std::ffi::c_int) -> Option<f64> {
    use mlua::ffi;
    unsafe {
        if ffi::lua_type(state, at) != ffi::LUA_TSTRING {
            return None;
        }
        // Lua's, with a NUL at its end, and there while it is on the stack.
        let text = ffi::lua_tostring(state, at);
        let mut end = std::ptr::null_mut();
        let number = libc::strtod(text, &mut end);
        if std::ptr::eq(end, text) {
            return None;
        }
        while (*end as u8).is_ascii_whitespace() || *end as u8 == 0x0b {
            end = end.add(1);
        }
        (*end == 0).then_some(number)
    }
}

/// The argument that comes `before` the others. A number is returned as it is
/// given, and a string as an integer if it has the value of one.
unsafe fn first_by(
    state: *mut mlua::ffi::lua_State,
    before: unsafe fn(
        *mut mlua::ffi::lua_State,
        std::ffi::c_int,
        std::ffi::c_int,
    ) -> std::ffi::c_int,
) -> std::ffi::c_int {
    use mlua::ffi;
    unsafe {
        let mut best = 1;
        for at in 1..=ffi::lua_gettop(state).max(1) {
            if ffi::lua_type(state, at) != ffi::LUA_TNUMBER {
                let Some(number) = lua51_text_number(state, at) else {
                    // No number: this raises the error that says so.
                    return ffi::luaL_checknumber(state, at) as std::ffi::c_int;
                };
                let mut whole = 0;
                let integer = ffi::lua_tointegerx(state, at, &mut whole);
                // Written in full it is exact; in hexadecimal it can wrap round.
                if whole != 0 && integer as f64 == number {
                    ffi::lua_pushinteger(state, integer);
                } else {
                    ffi::lua_pushnumber(state, number);
                }
                ffi::lua_replace(state, at);
            }
            if before(state, at, best) != 0 {
                best = at;
            }
        }
        ffi::lua_pushvalue(state, best);
        1
    }
}

/// The name the running C function was called by, as Lua 5.1 gives it in a
/// bad-argument error: `'?'` when the call gives none, as from `pcall` (5.4
/// would look for a global of that value).
unsafe fn called_as(state: *mut mlua::ffi::lua_State) -> *const std::ffi::c_char {
    use mlua::ffi;
    unsafe {
        let mut ar: ffi::lua_Debug = std::mem::zeroed();
        if ffi::lua_getstack(state, 0, &mut ar) != 0
            && ffi::lua_getinfo(state, c"n".as_ptr(), &mut ar) != 0
            && !ar.name.is_null()
        {
            ar.name
        } else {
            c"?".as_ptr()
        }
    }
}

/// `pcall` in scripts: Lua's own (`luaB_pcall`, so a coroutine can still
/// yield inside it), but what it catches is handed back as Redis's `pcall`
/// (`luaRedisPcall`) hands it back (#90): see [`caught_as_redis`].
unsafe extern "C-unwind" fn script_pcall(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    use mlua::ffi;
    unsafe {
        ffi::luaL_checkany(state, 1);
        ffi::lua_pushboolean(state, 1);
        ffi::lua_insert(state, 1);
        let status = ffi::lua_pcallk(
            state,
            ffi::lua_gettop(state) - 2,
            ffi::LUA_MULTRET,
            0,
            0,
            Some(finish_script_pcall),
        );
        finish_script_pcall(state, status, 0)
    }
}

/// The rest of [`script_pcall`], as `finishpcall` is of `luaB_pcall`.
unsafe extern "C-unwind" fn finish_script_pcall(
    state: *mut mlua::ffi::lua_State,
    status: std::ffi::c_int,
    extra: mlua::ffi::lua_KContext,
) -> std::ffi::c_int {
    use mlua::ffi;
    unsafe {
        if status != ffi::LUA_OK && status != ffi::LUA_YIELD {
            let caught = caught_as_redis(state);
            ffi::lua_pushboolean(state, 0);
            ffi::lua_rotate(state, -(caught + 1), 1);
            return caught + 1;
        }
        ffi::lua_gettop(state) - extra as std::ffi::c_int
    }
}

/// What a script's `pcall` hands back for the error at the top of the stack,
/// left at the top: how many values that is. A table whose `err` is a string
/// or a number is its `err`, as in Redis, where `redis.call` raises such a
/// table; a table with any other `err` is followed by it, as Redis leaves it.
/// An error from Rust (`redis.call`, `cjson`, ...) is mlua's object, whose
/// `tostring` is `runtime error: ` and the message, then a traceback: it is
/// the message, as Redis's is. Anything else is left as it is.
///
/// The bytes read are Lua's, on the stack until they are copied: a Lua error
/// here unwinds through no Rust value that needs dropping.
unsafe fn caught_as_redis(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    use mlua::ffi;
    unsafe {
        match ffi::lua_type(state, -1) {
            ffi::LUA_TTABLE => {
                ffi::lua_getfield(state, -1, c"err".as_ptr());
                if ffi::lua_isstring(state, -1) == 0 {
                    return 2;
                }
                ffi::lua_replace(state, -2);
            }
            ffi::LUA_TUSERDATA => {
                let mut len = 0;
                let text = ffi::luaL_tolstring(state, -1, &mut len);
                let text = std::slice::from_raw_parts(text.cast::<u8>(), len);
                let text =
                    memchr::memmem::find(text, b"\nstack traceback").map_or(text, |at| &text[..at]);
                let text = text.strip_prefix(b"runtime error: ").unwrap_or(text);
                let text = text.trim_ascii_end();
                ffi::lua_pushlstring(state, text.as_ptr().cast(), text.len());
                ffi::lua_replace(state, -3);
                ffi::lua_pop(state, 1);
            }
            _ => {}
        }
        1
    }
}

/// Raise the value at 1 as Lua 5.1's `luaB_error` does, for `error`: a
/// string or a number with the place at `level` before it (5.1 reads a
/// number as a string here, as Redis's Lua does; 5.4 would not), a table
/// kept. Anything else is kept with the place it leaves the script from.
unsafe fn raise_script_error(state: *mut mlua::ffi::lua_State, level: std::ffi::c_int) -> ! {
    use mlua::ffi;
    unsafe {
        let kind = ffi::lua_type(state, 1);
        if kind == ffi::LUA_TSTRING && level > 0 {
            ffi::luaL_where(state, level);
            ffi::lua_pushvalue(state, 1);
            ffi::lua_concat(state, 2);
        } else if kind == ffi::LUA_TNUMBER && level > 0 {
            // Written as 5.1 writes it (`error(10/2)` is `…: 5`), in a
            // buffer that needs no drop if a Lua call here fails.
            let mut buf = [0u8; LUA51_NUMBER_BUF];
            let written = lua51_number(ffi::lua_tonumber(state, 1), &mut buf);
            ffi::luaL_where(state, level);
            ffi::lua_pushlstring(state, written.as_ptr().cast(), written.len());
            ffi::lua_concat(state, 2);
        } else {
            remember_error_table(state);
        }
        remember_error_place(state);
        ffi::lua_error(state)
    }
}

/// Room for any number [`lua51_number`] writes, and its NUL.
const LUA51_NUMBER_BUF: usize = 64;

/// A number as Lua 5.1, and so Redis's Lua, writes it: `%.14g` of its
/// double (`10/2` is `5`, not 5.4's `5.0`; `-0.0` is `-0`).
fn lua51_number(n: f64, buf: &mut [u8; LUA51_NUMBER_BUF]) -> &[u8] {
    // SAFETY: `buf` is as long as said, and `%.14g` of a double needs far
    // less than it; what does not fit is cut, as `snprintf` cuts it.
    let written = unsafe {
        libc::snprintf(
            buf.as_mut_ptr().cast(),
            LUA51_NUMBER_BUF,
            c"%.14g".as_ptr(),
            n,
        )
    };
    &buf[..usize::try_from(written)
        .unwrap_or(0)
        .min(LUA51_NUMBER_BUF - 1)]
}

/// Where the `error` running was called from, as Redis's message handler
/// finds it: one frame past `error`, a C function, and no further. A Lua
/// chunk of the script gives `@user_script` or `@user_function` and its
/// line; a C function, as with `string.gsub(s, p, error)`, gives `=[C]` and
/// -1, as Redis's reply has it. A chunk of KiviDB's own gives `None`.
unsafe fn error_called_from(
    state: *mut mlua::ffi::lua_State,
) -> Option<(&'static str, std::ffi::c_int)> {
    use mlua::ffi;
    unsafe {
        let mut ar: ffi::lua_Debug = std::mem::zeroed();
        if ffi::lua_getstack(state, 1, &mut ar) == 0
            || ffi::lua_getinfo(state, c"Sl".as_ptr(), &mut ar) == 0
        {
            return None;
        }
        if std::ffi::CStr::from_ptr(ar.what).to_bytes() == b"C" {
            return Some(("=[C]", ar.currentline));
        }
        match std::ffi::CStr::from_ptr(ar.source).to_bytes() {
            b"=user_script" => Some(("@user_script", ar.currentline)),
            b"=user_function" => Some(("@user_function", ar.currentline)),
            _ => None,
        }
    }
}

/// What [`remember_error_place`] puts before where what `error` raised left
/// the script from: the source as Redis names it (`@user_script`,
/// `@user_function`, `=[C]`), the line and the message, each after a
/// `\u{1}`.
const PLACE_ERROR_MARK: &str = "\u{1}kividb-place\u{1}";

/// Keep what `error` is about to raise, the value at the top of the stack,
/// with where it leaves the script from (#1054): [`error_called_from`], the
/// place Redis puts in the reply's tail (`on @user_script:N.`). It is not
/// always the one in the message: `error(e, 0)` raises a message made
/// elsewhere, with no place of its own. [`table_errors`] puts it in place of
/// the message if the call fails with it; like a table, it costs nothing
/// until a script raises one.
///
/// A string is said as it is; a number as Lua 5.1 writes it, from a copy, so
/// that the number raised stays one (`pcall(error, 42, 0)`); `nil`, `true`
/// and `false` as Redis's `tostring` says them. Anything else (a userdata
/// or a function, whose `tostring` could run a script's `__tostring`) is
/// left to mlua, as before.
///
/// As in [`remember_error_table`], what can fail comes before any Rust value
/// is made.
unsafe fn remember_error_place(state: *mut mlua::ffi::lua_State) {
    use mlua::ffi;
    unsafe {
        // A finalizer runs in whatever call collects its value, another
        // script's too: what it raises is not that call's, and the place
        // that call kept stays (as in `remember_error_table`).
        if in_finalizer(state) {
            return;
        }
        let kind = ffi::lua_type(state, -1);
        let fixed: Option<&str> = match kind {
            ffi::LUA_TSTRING | ffi::LUA_TNUMBER => None,
            ffi::LUA_TNIL => Some("nil"),
            ffi::LUA_TBOOLEAN if ffi::lua_toboolean(state, -1) != 0 => Some("true"),
            ffi::LUA_TBOOLEAN => Some("false"),
            _ => {
                forget_raised_place();
                return;
            }
        };
        let Some((source, line)) = error_called_from(state) else {
            forget_raised_place();
            return;
        };
        // What mlua's message will start with (5.4's `tostring` of the
        // value) and what the reply says of it.
        let mut buf = [0u8; LUA51_NUMBER_BUF];
        let (message, said) = if let Some(fixed) = fixed {
            (std::borrow::Cow::Borrowed(fixed), fixed.to_string())
        } else {
            let number = kind == ffi::LUA_TNUMBER;
            if number {
                if ffi::lua_checkstack(state, 1) == 0 {
                    forget_raised_place();
                    return;
                }
                ffi::lua_pushvalue(state, -1);
            }
            let mut len = 0;
            let p = ffi::lua_tolstring(state, -1, &mut len);
            let message = String::from_utf8_lossy(std::slice::from_raw_parts(p.cast::<u8>(), len))
                .into_owned();
            let said = if number {
                ffi::lua_pop(state, 1);
                String::from_utf8_lossy(lua51_number(ffi::lua_tonumber(state, -1), &mut buf))
                    .into_owned()
            } else {
                index_nil_trimmed(&message).replace(['\r', '\n'], " ")
            };
            (std::borrow::Cow::Owned(message), said)
        };
        let kept = format!("{message}{PLACE_ERROR_MARK}{source}\u{1}{line}\u{1}{said}");
        if RAISED_PLACE
            .try_with(|cell| *cell.borrow_mut() = Some(kept.into()))
            .is_ok()
        {
            let _ = ERROR_KEPT.try_with(|kept| kept.set(true));
        }
    }
}

/// Forget what [`remember_error_place`] kept, if anything.
fn forget_raised_place() {
    if ERROR_KEPT.try_with(|kept| kept.get()).unwrap_or(false) {
        let _ = RAISED_PLACE.try_with(|kept| kept.take());
    }
}

/// Without this a table given to `error()` (`error({err = ...})`,
/// `error(redis.error_reply(...))`) comes back as `table: 0x…`: mlua makes
/// a string of any error that is not one, with `tostring`. So the table at 1
/// is kept in [`RAISED_TABLE`] as it is raised, while the line it is raised
/// on is known: what `tostring` makes of it, then its `err` (`ERR unknown
/// error` without one) and that line behind [`TABLE_ERROR_MARK`], with line
/// breaks made spaces as Redis's reply has them. [`table_errors`] puts that
/// in place of the `tostring` if the call fails with it.
///
/// Redis reads the table in a message handler its scripts are called under.
/// Here that cost every call about 2,400 instructions (an `EVALSHA` of a
/// `GET` 11% more) for the rare one that fails (#80); this costs nothing
/// until a table is raised. The table itself is left alone: a script that
/// catches it with `xpcall` has it as it made it.
///
/// The Lua calls that can fail (out of memory) come before any Rust value
/// is made, so a Lua error unwinds through none that needs dropping.
unsafe fn remember_error_table(state: *mut mlua::ffi::lua_State) {
    use mlua::ffi;
    unsafe {
        // A finalizer runs in whatever call collects its table, another
        // client's too: what it raises is not that call's.
        if in_finalizer(state) {
            return;
        }
        // A table raised before and caught is not what this fails with. A
        // string with the place before it is kept to: a `__tostring` of the
        // table's own that fails, while mlua makes the message, raises one.
        if ffi::lua_type(state, 1) != ffi::LUA_TTABLE || ffi::lua_checkstack(state, 4) == 0 {
            forget_raised_table();
            return;
        }
        // Where `error` was called from, as Redis's message handler finds
        // it ([`error_called_from`]): `@user_function` in a library (#1055
        // review). Called from a chunk of KiviDB's own, the script's line 1.
        let (source, line) = error_called_from(state).unwrap_or(("@user_script", 1));
        // As mlua will, with a `__tostring` of the table's own too. If that
        // fails, mlua's message is what it failed with.
        ffi::lua_pushcfunction(state, value_tostring);
        ffi::lua_pushvalue(state, 1);
        if ffi::lua_pcall(state, 1, 1, 0) != ffi::LUA_OK
            && ffi::lua_type(state, -1) != ffi::LUA_TSTRING
        {
            ffi::lua_settop(state, 1);
            forget_raised_table();
            return;
        }
        ffi::lua_pushstring(state, c"err".as_ptr());
        match ffi::lua_rawget(state, 1) {
            ffi::LUA_TSTRING => {}
            ffi::LUA_TNUMBER => {
                // As Lua 5.1 writes it, and so Redis (`lua51_number`): `-0`,
                // `1e+15`, `1.2345678901234e+14`, in a buffer that needs no
                // drop if the push fails (#1058 review).
                let mut buf = [0u8; LUA51_NUMBER_BUF];
                let written = lua51_number(ffi::lua_tonumber(state, -1), &mut buf);
                ffi::lua_pushlstring(state, written.as_ptr().cast(), written.len());
                ffi::lua_replace(state, -2);
            }
            _ => {
                ffi::lua_pop(state, 1);
                ffi::lua_pushstring(state, c"ERR unknown error".as_ptr());
            }
        }
        // Two strings now, that `lua_tolstring` reads as they are.
        let bytes = |index| {
            let mut len = 0;
            let p = ffi::lua_tolstring(state, index, &mut len);
            String::from_utf8_lossy(std::slice::from_raw_parts(p.cast::<u8>(), len))
        };
        // The `err` up to a NUL, as Redis reads it.
        let msg = bytes(-1);
        let msg = msg.split('\0').next().unwrap_or_default();
        let kept = format!(
            "{}{TABLE_ERROR_MARK}{source}\u{1}{line}\u{1}{}",
            bytes(-2),
            msg.replace(['\r', '\n'], " ")
        );
        if RAISED_TABLE
            .try_with(|cell| *cell.borrow_mut() = Some(kept.into()))
            .is_ok()
        {
            let _ = ERROR_KEPT.try_with(|kept| kept.set(true));
        }
        ffi::lua_settop(state, 1);
    }
}

/// Forget what [`remember_error_table`] kept, if anything. [`ERROR_KEPT`]
/// stays set for what [`remember_error_place`] may have kept; the call's end
/// clears both ([`with_kept_message`]).
fn forget_raised_table() {
    if ERROR_KEPT.try_with(|kept| kept.get()).unwrap_or(false) {
        let _ = RAISED_TABLE.try_with(|kept| kept.take());
    }
}

/// Whether a finalizer is running, on this thread or on a coroutine it
/// started (#1058 review). Lua 5.4 stops its collector while it runs one
/// (`GCSTPGC`, in lgc.c's `GCTM`), and `lua_gc` answers -1 to anything
/// then. A coroutine a finalizer made and a script calls after it is not
/// in it.
unsafe fn in_finalizer(state: *mut mlua::ffi::lua_State) -> bool {
    unsafe { mlua::ffi::lua_gc(state, mlua::ffi::LUA_GCISRUNNING) < 0 }
}

/// `tostring` of the value at 1, for [`remember_error_table`] to call protected.
unsafe extern "C-unwind" fn value_tostring(state: *mut mlua::ffi::lua_State) -> std::ffi::c_int {
    unsafe {
        mlua::ffi::luaL_tolstring(state, 1, std::ptr::null_mut());
    }
    1
}

/// mlua makes a string of an error that is not one with `tostring`, so a
/// table a script raised comes back as `table: 0x…`. If a call failed with
/// the one [`remember_error_table`] kept, its message is put in its place.
/// What was kept goes either way: it does not outlive the call.
#[inline]
fn table_errors<T>(result: LuaResult<T>) -> LuaResult<T> {
    if !ERROR_KEPT.with(|kept| kept.get()) {
        return result;
    }
    with_kept_message(result)
}

/// [`table_errors`], with something kept.
#[cold]
fn with_kept_message<T>(result: LuaResult<T>) -> LuaResult<T> {
    ERROR_KEPT.with(|kept| kept.set(false));
    let table = RAISED_TABLE.with(|kept| kept.take());
    let place = RAISED_PLACE.with(|kept| kept.take());
    let Err(LuaError::RuntimeError(text)) = &result else {
        return result;
    };
    // mlua's message is that `tostring` (or the string raised), then its
    // traceback on a new line.
    for (kept, mark) in [(table, TABLE_ERROR_MARK), (place, PLACE_ERROR_MARK)] {
        let Some(kept) = kept else {
            continue;
        };
        let Some(at) = kept.find(mark) else {
            continue;
        };
        if let Some(rest) = text.strip_prefix(&kept[..at])
            && (rest.is_empty() || rest.starts_with('\n'))
        {
            return Err(LuaError::RuntimeError(format!("{}{rest}", &kept[at..])));
        }
    }
    result
}

/// Shape Lua `error()` / runtime abort strings into Redis-style `user_script:… script:` messages.
fn redis_lua_runtime_abort_shape(stripped: &str) -> String {
    let t = stripped.trim();
    if t.is_empty() {
        return "unknown error script: ".to_string();
    }

    // What a read-only script was refused is reported as the script's error,
    // with where it happened.
    if t.starts_with("ERR Write commands are not allowed from read-only scripts") {
        return format!("{t} script: ");
    }

    // Match Redis `luaReplyToRedisReply` stack guard — must not get the `user_script:` wrapper.
    if t.contains("reached lua stack limit") {
        return "ERR reached lua stack limit".to_string();
    }

    if redis_simple_error_has_category_prefix(t)
        || t.starts_with("ERR ")
        || t.starts_with("Script killed")
        || t.starts_with("attempt to ")
        || t.contains("Script attempted")
        || t.starts_with("BUSY ")
        || t.starts_with("NOREPLICAS ")
        || t.starts_with("MASTERDOWN ")
        || t.starts_with("LOADING ")
        || t.starts_with("READONLY ")
    {
        return t.to_string();
    }

    if t.contains("ERR table error") || t == "ERR table error" {
        return "ERR table error script: ".to_string();
    }

    if t.contains("user_script:") && t.contains("script:") {
        return t.to_string();
    }

    format!("user_script:1: {} script: ", t)
}

/// `name` is the script's SHA1, or the function's name.
fn script_error_to_resp(cleaned: &str, name: &str) -> Vec<u8> {
    if cleaned.starts_with(TABLE_ERROR_MARK)
        && let Some((source, line, msg)) = marked_error(cleaned, TABLE_ERROR_MARK)
    {
        return resp_error(&format!("{msg} script: {name}, on {source}:{line}."));
    }
    // An error that says where it happened ([`placed_error`]) or was raised
    // ([`remember_error_place`]): Redis's message handler's form, `ERR`
    // before what Lua says, and the place it left the script from after.
    if cleaned.starts_with(PLACE_ERROR_MARK)
        && let Some((source, line, msg)) = marked_error(cleaned, PLACE_ERROR_MARK)
    {
        return resp_error(&format!("ERR {msg} script: {name}, on {source}:{line}."));
    }
    if cleaned.starts_with(SCRIPT_COMPILE_ERROR) {
        return resp_error(cleaned);
    }
    let stripped = strip_lua_chunk_prefix(cleaned.trim());
    let shaped = redis_lua_runtime_abort_shape(stripped);
    // Match Redis wire errors: `-OOM …`, `-READONLY …`, or `-ERR …`. Do not turn `OOM …` into
    // `ERR OOM …` (Tcl `assert_error` matches `OOM*` for deny-oom scripting tests).
    let mut body = if shaped.starts_with("ERR ") || redis_simple_error_has_category_prefix(&shaped)
    {
        shaped
    } else {
        format!("ERR {}", shaped)
    };
    // Tcl `assert_match … script: *` expects a literal space after `script:` before the glob tail.
    if body.contains("user_script:") && body.ends_with("script:") {
        body.push(' ');
    }
    if body.ends_with("script: ") {
        body.push_str(name);
        body.push_str(", on @user_script:1.");
    }
    // Avoid double-counting INFO errorstats: `redis.call` errors already hit `resp_error`, then
    // Lua re-wraps them here. Pure Lua/user_script errors must still increment stats once.
    let likely_redis_call_forward = !body.contains("user_script:")
        && !body.contains("attempt to index")
        && !body.contains("attempt to call")
        && !body.contains("Script attempted")
        && !body.contains("readonly table")
        && !body.contains("Modify a readonly");
    if likely_redis_call_forward {
        crate::resp::write::resp_error_wire(&body)
    } else {
        resp_error(&body)
    }
}

/// Strip Lua's "runtime error: " prefix and any stack traceback appended by mlua's
/// `protect_lua!` traceback handler.  The resulting string is safe to embed in a RESP simple
/// error (`-MSG\r\n`) which must not contain embedded newlines.
fn clean_lua_error(e: &LuaError) -> String {
    let raw = match e {
        LuaError::RuntimeError(msg) => msg.clone(),
        LuaError::CallbackError { cause, .. } => return clean_lua_error(cause),
        // The script did not compile: said as `SCRIPT LOAD` says it, with
        // the line Lua gives (#1054).
        LuaError::SyntaxError { message, .. } => {
            let message = message.lines().next().unwrap_or_default().trim();
            return format!("{SCRIPT_COMPILE_ERROR}{message}");
        }
        _ => e.to_string(),
    };
    let s = raw.strip_prefix("runtime error: ").unwrap_or(raw.as_str());
    // A table's `err` (see `remember_error_table`), or a string `error`
    // raised with where it was raised (`remember_error_place`): already one
    // line, up to the traceback mlua adds.
    for mark in [TABLE_ERROR_MARK, PLACE_ERROR_MARK] {
        if let Some(at) = s.find(mark) {
            let marked = &s[at..];
            return marked[..marked.find('\n').unwrap_or(marked.len())].to_string();
        }
    }
    // Truncate at the first newline so RESP framing is never broken by multi-line tracebacks.
    let one_line = if let Some(pos) = s.find('\n') {
        s[..pos].to_string()
    } else {
        s.to_string()
    };
    if let Some(placed) = placed_error(one_line.trim()) {
        return placed;
    }
    normalize_redis_eval_nil_index_error(strip_lua_chunk_prefix(one_line.trim()).to_string())
}

struct LuaHookGuard<'a>(&'a Lua);
impl Drop for LuaHookGuard<'_> {
    fn drop(&mut self) {
        // A kill of scripts beside others is no request to clear: each
        // compares the kills since it started (`kill_requested`).
        if BESIDE_KILL_FROM.with(std::cell::Cell::get).is_none() {
            LUA_SCRIPT_KILL_REQUESTED.store(false, Ordering::SeqCst);
        }
        // The hook stays for the next script, which wants the same one —
        // unless a kill replaced it with the one that fires on every line:
        // that one goes, and the next script installs the ordinary one.
        if KILL_HOOK_ESCALATED.with(|e| e.replace(false)) {
            self.0.remove_hook();
            self.0.remove_app_data::<KillHookInstalled>();
        }
    }
}

/// Marks a VM that has the hook `install_eval_timeout_hook` installs.
struct KillHookInstalled;

fn script_kill_hook_reply_if_requested() -> mlua::Result<VmState> {
    if kill_requested() {
        let may_kill = SCRIPT_EVAL.with(|c| c.borrow().as_ref().map(|s| !s.wrote).unwrap_or(true));
        if may_kill {
            return Err(LuaError::RuntimeError("Script killed by user".into()));
        }
    }
    Ok(VmState::Continue)
}

fn install_eval_timeout_hook(lua: &Lua) -> Result<(), String> {
    // Once for a VM: the hook holds nothing of the script that installed
    // it, and installing it boxes a closure each time.
    if lua.app_data_ref::<KillHookInstalled>().is_some() {
        return Ok(());
    }
    lua.set_app_data(KillHookInstalled);
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(2000),
        move |lua_vm, _dbg| {
            if kill_requested() {
                let may_kill =
                    SCRIPT_EVAL.with(|c| c.borrow().as_ref().map(|s| !s.wrote).unwrap_or(true));
                if may_kill {
                    // Redis `luaMaskCountHook`: reinstall so user code cannot catch with pcall and
                    // respin — clear kill only when eval unwinds (`LuaHookGuard::drop`).
                    if !KILL_HOOK_ESCALATED.with(|e| e.replace(true)) {
                        lua_vm.set_hook(HookTriggers::new().every_line(), move |_lua2, _dbg2| {
                            script_kill_hook_reply_if_requested()
                        });
                    }
                    return Err(LuaError::RuntimeError("Script killed by user".into()));
                }
            }
            keep_the_runtime_listening();
            // This script past its time limit: the one holding the shared
            // VM, or this thread's beside others.
            let over = if BESIDE_KILL_FROM.with(std::cell::Cell::get).is_some() {
                beside_script_over_its_time_limit(std::time::Instant::now())
            } else {
                running_script_is_over_its_time_limit()
            };
            if over {
                // As Redis's `scriptInterrupt` refreshing its cached time:
                // past the threshold `TIME` moves, so a script waiting for
                // it can end (#676).
                crate::script_clock::let_time_move();
                // And the scripts queued to run alone are answered `BUSY`,
                // as every other client's command is now, rather than left
                // waiting for the turn this script, or another, holds.
                crate::lua_vm_blocking::answer_queued_scripts_busy();
                // So are the scripts queued for a key's or a tag's turn.
                crate::tag_locks::answer_turn_queues_busy();
            }
            // Redis: exceeding lua-time-limit makes the server BUSY for other clients; the script
            // keeps running until SCRIPT KILL (read-only) — do not abort here on time alone.
            Ok(VmState::Continue)
        },
    );
    Ok(())
}

#[derive(Default)]
struct EvalShebangFlags {
    allow_oom: bool,
    no_writes: bool,
    allow_cross_slot: bool,
}

/// Redis `#lua` / `#!lua flags=…` first line — strip before `lua.load`, validate engine/options.
///
/// What is left to run is a part of `source`, not a copy of it.
fn preprocess_eval_script(source: &str) -> Result<(&str, EvalShebangFlags), String> {
    let mut flags = EvalShebangFlags::default();
    if !source.starts_with("#!") {
        return Ok((source, flags));
    }
    let nl = source
        .find('\n')
        .ok_or_else(|| "Invalid script shebang".to_string())?;
    let shebang_line = source[..nl].trim_end_matches('\r');
    let remainder = &source[nl..];

    let tokens: Vec<&str> = shebang_line.split_whitespace().collect();
    if tokens.is_empty() {
        return Err("Invalid engine in script shebang".into());
    }
    if tokens[0] != "#!lua" {
        return Err(format!(
            "Unexpected engine in script shebang: {}",
            tokens[0]
        ));
    }
    for tok in tokens.iter().skip(1) {
        if let Some(rest) = tok.strip_prefix("flags=") {
            for f in rest.split(',') {
                let f = f.trim();
                if f.is_empty() {
                    continue;
                }
                match f {
                    "allow-oom" => flags.allow_oom = true,
                    "no-writes" => flags.no_writes = true,
                    "allow-cross-slot-keys" => flags.allow_cross_slot = true,
                    "allow-stale" | "no-cluster" => {}
                    _ => return Err(format!("Unexpected flag in script shebang: {}", f)),
                }
            }
        } else {
            return Err(format!("Unknown lua shebang option: {}", tok));
        }
    }
    Ok((remainder, flags))
}

fn eval_script(
    lua: &Lua,
    ctx_ptr: *mut Ctx,
    source: &Arc<str>,
    args: &[&[u8]],
    numkeys: usize,
    read_only: bool,
) -> Result<Vec<u8>, String> {
    let ctx = unsafe { &mut *ctx_ptr };
    let (keys, argv) = args.split_at(numkeys);
    let saved_db = *ctx.selected_db;

    let had_shebang = source.starts_with("#!");
    let (lua_body, sb) = preprocess_eval_script(source)?;
    let effective_ro = read_only || sb.no_writes;
    let allow_oom = sb.allow_oom || sb.no_writes;

    // Redis `script.c`: shebang (non-compat) scripts must set allow-oom or
    // no-writes to run with memory over the limit when they start.
    let oom_at_start = crate::eviction::oom_at_start(ctx);
    if had_shebang && !allow_oom && oom_at_start {
        return Err(refused_for_memory());
    }

    let _script_clock_guard = crate::script_clock::freeze();

    let slot = first_key_slot(ctx, keys.first().copied());
    REFUSES_WRITES.with(|refuses| refuses.set(oom_at_start));
    SCRIPT_EVAL.with(|c| {
        *c.borrow_mut() = Some(ScriptEval {
            ctx_addr: ctx_ptr as usize,
            read_only: effective_ro,
            script_resp: 2,
            wrote: false,
            allow_oom,
            had_shebang,
            no_writes_flag: sb.no_writes,
            allow_cross_slot: sb.allow_cross_slot,
            slot,
            declared: DeclaredKeys::of_eval(keys),
        });
    });

    let _clear_eval = ClearScriptEval {
        lua,
        release_arguments: arguments_worth_releasing(keys, argv),
    };
    // What the script writes goes to replicas between a `MULTI` and an
    // `EXEC`, and to the AOF as one piece, when it ends (#172).
    let _propagation =
        crate::replication::PropagationGroup::begin(ctx.repl_state, ctx.hub_tx, ctx.aof_tx);

    install_redis_eval_handlers(lua)?;
    set_global_keys_argv(lua, keys, argv)?;

    install_eval_timeout_hook(lua)?;
    let _hook_guard = LuaHookGuard(lua);

    // The call and the reply made of it under one `table_errors`: nothing
    // kept while the reply is made outlives the call, and a call that
    // succeeds reads `ERROR_KEPT` once.
    let resp = match table_errors(
        compiled_script(lua, source, lua_body)
            .and_then(|f| f.call::<LuaValue>(()))
            .and_then(|v| lua_value_to_resp(lua, v)),
    ) {
        Ok(r) => r,
        Err(e) => {
            *ctx.selected_db = saved_db;
            return Err(clean_lua_error(&e));
        }
    };

    *ctx.selected_db = saved_db;
    drop(_clear_eval);
    Ok(resp)
}

/// Scripts already compiled, by their source: kept with the VM that compiled
/// them (its app data), and gone with it.
///
/// A script used to be compiled on every call — twice, as a rule: once as
/// an expression, which most are not, and once as written. For the scripts a
/// job queue runs by the thousand that was half of all the time spent on
/// them. Redis compiles a script once and keeps the function; so does this.
///
/// A script is known by where its text is and how long, which takes no
/// reading of the text: the entry keeps the source it is a part of, so the
/// address cannot come to mean another script while the entry is there.
#[derive(Default)]
struct CompiledScripts(ahash::AHashMap<(usize, usize), (Arc<str>, LuaFunction)>);

/// Scripts written out anew for every call (arguments pasted into the body)
/// would grow the cache without end: past this it starts again.
const COMPILED_SCRIPTS_MAX: usize = 4096;

/// The function `body` compiles to: what `Chunk::eval` would run, kept.
///
/// `body` is `source`, or the part of it after a shebang line.
fn compiled_script(lua: &Lua, source: &Arc<str>, body: &str) -> LuaResult<LuaFunction> {
    let key = (body.as_ptr() as usize, body.len());
    if let Some(cache) = lua.app_data_ref::<CompiledScripts>()
        && let Some((_, function)) = cache.0.get(&key)
    {
        return Ok(function.clone());
    }
    // The implicit `arg` of Lua 5.1's vararg functions, added to the text
    // (here, once, and not at each call: the function is kept).
    let body = &*with_numeric_loops(lua, body);
    let body = &*super::lua_arg::with_implicit_arg(body);
    // As `eval` does: an expression if it is one (`1 + 1`), else a chunk.
    //
    // `=user_script` avoids mlua's default `[string "path/to/rust.rs:LINE"]` chunk labels.
    // Those contain `[...]` which Tcl's Redis test client parses as nested commands and crashes.
    //
    // Its environment is the read-only face of the globals, not the globals
    // (see `new_lua_vm`): what a script assigns to a global is refused.
    let env = ReadOnly::of(lua)?.env.clone();
    let function = match lua
        .load(format!("return {body}"))
        .set_name("=user_script")
        .set_environment(env.clone())
        .into_function()
    {
        Ok(function) => function,
        Err(_) => lua
            .load(body)
            .set_name("=user_script")
            .set_environment(env)
            .into_function()?,
    };
    // The function's environment is its own, kept from run to run, and a
    // script that names it can put another in its place (`_ENV = {...}`):
    // such a script is compiled for each run.
    if body.contains("_ENV") {
        return Ok(function);
    }
    if lua.app_data_ref::<CompiledScripts>().is_none() {
        lua.set_app_data(CompiledScripts::default());
    }
    if let Some(mut cache) = lua.app_data_mut::<CompiledScripts>() {
        if cache.0.len() >= COMPILED_SCRIPTS_MAX {
            cache.0.clear();
        }
        cache.0.insert(key, (Arc::clone(source), function.clone()));
    }
    Ok(function)
}

fn eval_function_call(
    lua: &Lua,
    ctx_ptr: *mut Ctx,
    func: LuaFunction,
    keys: Vec<Vec<u8>>,
    argv: Vec<Vec<u8>>,
    run: FunctionRun,
) -> Result<Vec<u8>, String> {
    let ctx = unsafe { &mut *ctx_ptr };
    let saved_db = *ctx.selected_db;

    let _script_clock_guard = crate::script_clock::freeze();

    let slot = first_key_slot(ctx, keys.first().map(|k| k.as_slice()));
    REFUSES_WRITES.with(|refuses| refuses.set(run.oom_at_start));
    SCRIPT_EVAL.with(|c| {
        *c.borrow_mut() = Some(ScriptEval {
            ctx_addr: ctx_ptr as usize,
            read_only: run.read_only,
            script_resp: 2,
            wrote: false,
            allow_oom: run.allow_oom,
            // A function is held to what a script with a first line is.
            had_shebang: true,
            no_writes_flag: run.no_writes,
            allow_cross_slot: run.allow_cross_slot,
            slot,
            declared: DeclaredKeys::of_function(&keys),
        });
    });

    let _clear_eval = ClearScriptEval {
        lua,
        release_arguments: arguments_worth_releasing(&keys, &argv),
    };
    // What the script writes goes to replicas between a `MULTI` and an
    // `EXEC`, and to the AOF as one piece, when it ends (#172).
    let _propagation =
        crate::replication::PropagationGroup::begin(ctx.repl_state, ctx.hub_tx, ctx.aof_tx);

    install_redis_eval_handlers(lua)?;
    set_global_keys_argv(lua, &keys, &argv)?;

    install_eval_timeout_hook(lua)?;
    let _hook_guard = LuaHookGuard(lua);

    let keys_t: LuaTable = lua.globals().get("KEYS").map_err(|e| e.to_string())?;
    let argv_t: LuaTable = lua.globals().get("ARGV").map_err(|e| e.to_string())?;
    // As in `eval_script`: the call and its reply under one `table_errors`.
    let resp = match table_errors(
        func.call::<LuaValue>((LuaValue::Table(keys_t), LuaValue::Table(argv_t)))
            .and_then(|v| lua_value_to_resp(lua, v)),
    ) {
        Ok(r) => r,
        Err(e) => {
            *ctx.selected_db = saved_db;
            return Err(clean_lua_error(&e));
        }
    };

    *ctx.selected_db = saved_db;
    drop(_clear_eval);
    Ok(resp)
}

/// Redis resolves `FCALL` function names case-insensitively against registered names.
fn resolve_registered_function_name(requested: &str) -> Result<String, String> {
    let m = fn_name_to_library().read();
    if m.contains_key(requested) {
        return Ok(requested.to_string());
    }
    for fname in m.keys() {
        if fname.eq_ignore_ascii_case(requested) {
            return Ok(fname.clone());
        }
    }
    Err("ERR Function not found".into())
}

fn fcall_inner(
    lua: &Lua,
    ctx_ptr: *mut Ctx,
    fn_name: &str,
    keys: Vec<Vec<u8>>,
    argv: Vec<Vec<u8>>,
    read_only: bool,
) -> Result<Vec<u8>, String> {
    let canon_name = resolve_registered_function_name(fn_name)?;
    let registry_key = function_key(&canon_name);
    if lua
        .named_registry_value::<LuaFunction>(&registry_key)
        .is_err()
    {
        let lib_name = fn_name_to_library()
            .read()
            .get(&canon_name)
            .cloned()
            .ok_or_else(|| "ERR Function not found".to_string())?;
        let body = function_store()
            .read()
            .get(&lib_name)
            .map(|lib| lib.body.clone())
            .ok_or_else(|| "ERR Function not found".to_string())?;
        RERUNNING_LIBRARY.with(|rerun| rerun.set(true));
        let ran = run_library_code(lua, &strip_shebang_for_lua(&body));
        RERUNNING_LIBRARY.with(|rerun| rerun.set(false));
        ran.map_err(|e| {
            format!(
                "ERR could not load function library into this thread's VM: {}",
                lua_error_message(&e)
            )
        })?;
    }

    let func: LuaFunction = lua
        .named_registry_value(&registry_key)
        .map_err(|_| "ERR Function not found".to_string())?;

    // What the function was registered with decides what it may do, as a
    // script's first line does for a script.
    let flags: Vec<String> = fn_name_to_library()
        .read()
        .get(&canon_name)
        .and_then(|lib| {
            let store = function_store().read();
            let lib = store.get(lib)?;
            let function = lib.registered.iter().find(|f| f.name == canon_name)?;
            Some(function.flags.clone())
        })
        .unwrap_or_default();
    let has = |flag: &str| flags.iter().any(|given| given == flag);
    let no_writes = has("no-writes");
    if read_only && !no_writes {
        return Err("ERR Can not execute a script with write flag using *_ro command.".into());
    }
    let allow_oom = has("allow-oom") || no_writes;
    // What memory was as it started (see `eval_script`).
    let oom_at_start = crate::eviction::oom_at_start(unsafe { &*ctx_ptr });
    if !allow_oom && oom_at_start {
        return Err(refused_for_memory());
    }

    eval_function_call(
        lua,
        ctx_ptr,
        func,
        keys,
        argv,
        FunctionRun {
            read_only: read_only || no_writes,
            allow_oom,
            oom_at_start,
            no_writes,
            allow_cross_slot: has("allow-cross-slot-keys"),
        },
    )
}

/// What a function that is called may do.
struct FunctionRun {
    read_only: bool,
    allow_oom: bool,
    /// Memory was over the limit when it was called
    /// (`eviction::oom_at_start`).
    oom_at_start: bool,
    no_writes: bool,
    allow_cross_slot: bool,
}

fn fcall(ctx: &mut Ctx, read_only: bool) -> Vec<u8> {
    if ctx.cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'fcall' command");
    }

    let fn_name = match std::str::from_utf8(ctx.cmd[1]) {
        Ok(s) => s,
        Err(_) => return resp_error("ERR Function name is not valid UTF-8"),
    };

    // For `FUNCTION STATS`, and for which of the two KILLs applies.
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            *RUNNING_FUNCTION.lock() = None;
        }
    }
    *RUNNING_FUNCTION.lock() = Some((
        fn_name.to_string(),
        ctx.cmd.iter().map(|arg| arg.to_vec()).collect(),
    ));
    let _running = Running;

    let numkeys_raw: i64 = match crate::commands::helpers::integer_arg(
        ctx.cmd[2],
        crate::commands::helpers::applying_stream(ctx),
    ) {
        Some(n) => n,
        None => return resp_error("ERR Bad number of keys provided"),
    };
    if numkeys_raw < 0 {
        return resp_error("ERR Number of keys can't be negative");
    }
    let numkeys = numkeys_raw as usize;

    if ctx.cmd.len() < 3 + numkeys {
        return resp_error("ERR Number of keys can't be greater than number of args");
    }

    let keys: Vec<Vec<u8>> = ctx
        .cmd
        .iter()
        .skip(3)
        .take(numkeys)
        .map(|s| s.to_vec())
        .collect();
    let argv: Vec<Vec<u8>> = ctx
        .cmd
        .iter()
        .skip(3 + numkeys)
        .map(|s| s.to_vec())
        .collect();

    let ctx_ptr: *mut Ctx = ctx;

    let registry = ctx.client_registry;
    let client_id = ctx.client_id;
    count_script_commands(registry, client_id, || {
        match try_with_lua(Vm::Functions, |lua| {
            fcall_inner(lua, ctx_ptr, fn_name, keys, argv, read_only)
        }) {
            Ok(Ok(resp)) => resp,
            Ok(Err(e)) => script_error_to_resp(&e, fn_name),
            Err(LuaVmBusy) => resp_error(
                "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.",
            ),
        }
    })
}

fn function_load(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'function|load' command");
    }

    let body_idx = cmd.len() - 1;
    let mut replace = false;
    for tok in cmd.iter().take(body_idx).skip(2) {
        let tok = match std::str::from_utf8(tok) {
            Ok(s) => s,
            Err(_) => return resp_error("ERR Unknown option given"),
        };
        if tok.eq_ignore_ascii_case("REPLACE") {
            replace = true;
        } else {
            return resp_error("ERR Unknown option given");
        }
    }

    let body = match std::str::from_utf8(cmd[body_idx]) {
        Ok(s) => s.to_string(),
        Err(_) => return resp_error("ERR Library code not valid UTF-8"),
    };

    let (engine, lib_name) = match parse_shebang(&body) {
        Ok(p) => p,
        Err(e) => return resp_error(&e),
    };

    // A library's name is its name exactly, as in Redis: looked up, not
    // looked for. (It used to be compared with every library's, whatever the
    // case of the letters — so loading the ten-thousandth library took ten
    // thousand times as long as the first.)
    //
    // The library it replaces, if it does.
    let replaced: Vec<String> = match function_store().read().get(&lib_name) {
        Some(_) if !replace => {
            return resp_error(&format!(
                "ERR Library '{lib_name}' already exists. Use REPLACE to overwrite it."
            ));
        }
        Some(lib) => lib.functions.clone(),
        None => Vec::new(),
    };

    let loaded = try_with_lua(Vm::Functions, |lua| -> Result<Vec<Registered>, String> {
        let registered =
            load_library_code(lua, &body, Some(std::time::Duration::from_millis(500)))?;
        // A function's name is its own across libraries: one that another
        // library has is not taken from it.
        let taken = {
            let owners = fn_name_to_library().read();
            registered.iter().find_map(|function| {
                owners
                    .get(&function.name)
                    .filter(|owner| **owner != lib_name)
                    .map(|_| function.name.clone())
            })
        };
        if let Some(name) = taken {
            discard_registered(lua, &registered);
            return Err(format!("ERR Function {name} already exists"));
        }
        let gone: Vec<String> = replaced
            .iter()
            .filter(|old| !registered.iter().any(|new| new.name == **old))
            .cloned()
            .collect();
        commit_registered(lua, &registered, &gone)
            .map_err(|e| format!("ERR Error registering functions: {}", lua_error_message(&e)))?;
        gc_after_load(lua);
        Ok(registered)
    });
    let registered = match loaded {
        Ok(Ok(registered)) => registered,
        Ok(Err(e)) => return resp_error(&e),
        Err(LuaVmBusy) => {
            return resp_error(
                "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.",
            );
        }
    };
    let names: Vec<String> = registered.iter().map(|f| f.name.clone()).collect();

    let lib = FunctionLibrary {
        name: lib_name.clone(),
        engine,
        body,
        functions: names.clone(),
        registered,
    };

    function_store().write().insert(lib_name.clone(), lib);

    {
        let mut m = fn_name_to_library().write();
        for fname in &replaced {
            m.remove(fname);
        }
        for fname in &names {
            m.insert(fname.clone(), lib_name.clone());
        }
    }

    resp_bulk_str(&lib_name)
}

fn function_delete(ctx: &mut Ctx) -> Vec<u8> {
    if ctx.cmd.len() < 3 {
        return resp_error("ERR wrong number of arguments for 'function|delete' command");
    }
    let name = match std::str::from_utf8(ctx.cmd[2]) {
        Ok(s) => s.to_string(),
        Err(_) => return resp_error("ERR Library name is not valid UTF-8"),
    };
    let removed = function_store().write().remove(&name);
    if let Some(lib) = removed {
        let mut m = fn_name_to_library().write();
        for fname in &lib.functions {
            m.remove(fname);
        }
        return resp_simple("OK");
    }
    resp_error("ERR Library not found")
}

/// `FUNCTION LIST`, shaped for the client's protocol (#476). Under RESP3 as
/// Redis shapes it: each library and each function is a map, a missing
/// description is `_` and `flags` is a set of simple strings. Under RESP2 as
/// it was: flat arrays, `$-1` and each flag a bulk string.
fn function_list(ctx: &mut Ctx) -> Vec<u8> {
    let resp = crate::commands::handler::effective_resp_for_reply(ctx);
    let mut with_code = false;
    let mut lib_filter: Option<String> = None;
    let mut args = ctx.cmd.iter().skip(2);
    while let Some(arg) = args.next() {
        if arg.eq_ignore_ascii_case(b"WITHCODE") && !with_code {
            with_code = true;
        } else if arg.eq_ignore_ascii_case(b"LIBRARYNAME") && lib_filter.is_none() {
            let Some(pattern) = args.next() else {
                return resp_error("ERR library name argument was not given");
            };
            lib_filter = Some(String::from_utf8_lossy(pattern).into_owned());
        } else {
            return resp_error(&format!(
                "ERR Unknown argument {}",
                String::from_utf8_lossy(arg)
            ));
        }
    }

    let store = function_store().read();
    let mut rows: Vec<Vec<u8>> = Vec::new();
    for lib in store.values() {
        if let Some(ref pat) = lib_filter
            && !glob_match(pat, &lib.name)
        {
            continue;
        }

        let mut fn_entries: Vec<Vec<u8>> = Vec::new();
        for fname in &lib.functions {
            let registered = lib.registered.iter().find(|f| f.name == *fname);
            let description = registered
                .and_then(|f| f.description.as_deref())
                .map_or_else(|| resp_null_for(resp), resp_bulk_str);
            let flags = registered
                .map(|f| {
                    f.flags
                        .iter()
                        .map(|flag| {
                            if resp >= 3 {
                                resp_simple(flag)
                            } else {
                                resp_bulk_str(flag)
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            fn_entries.push(resp_map_for(
                resp,
                vec![
                    resp_bulk_str("name"),
                    resp_bulk_str(fname),
                    resp_bulk_str("description"),
                    description,
                    resp_bulk_str("flags"),
                    resp_set_for(resp, flags),
                ],
            ));
        }

        let mut parts: Vec<Vec<u8>> = vec![
            resp_bulk_str("library_name"),
            resp_bulk_str(&lib.name),
            resp_bulk_str("engine"),
            resp_bulk_str(&lib.engine),
            resp_bulk_str("functions"),
            resp_array(fn_entries),
        ];
        if with_code {
            parts.push(resp_bulk_str("library_code"));
            parts.push(resp_bulk(lib.body.as_bytes()));
        }
        rows.push(resp_map_for(resp, parts));
    }

    resp_array(rows)
}

fn function_flush(ctx: &Ctx) -> Vec<u8> {
    // `FUNCTION FLUSH [ASYNC | SYNC]`: either way it is done before the
    // reply.
    match ctx.cmd.len() {
        2 => {}
        3 if ctx.cmd[2].eq_ignore_ascii_case(b"SYNC")
            || ctx.cmd[2].eq_ignore_ascii_case(b"ASYNC") => {}
        3 => return resp_error("ERR FUNCTION FLUSH only supports SYNC|ASYNC option"),
        _ => {
            return resp_error(
                "ERR unknown subcommand or wrong number of arguments for 'flush'. Try FUNCTION HELP.",
            );
        }
    }
    let asynchronous = ctx.cmd.len() == 3 && ctx.cmd[2].eq_ignore_ascii_case(b"ASYNC");
    match flush_functions(asynchronous) {
        Ok(()) => resp_simple("OK"),
        Err(LuaVmBusy) => resp_error(BUSY_RUNNING_A_SCRIPT),
    }
}

/// Drop every library, unless a script holds the VM.
///
/// Refused before anything is taken: a refused flush changes nothing. It
/// used to empty the store first, and its BUSY reply then left the
/// libraries gone here while the replicas, which are not sent a refused
/// command, kept them (#559). The libraries are taken out under the same
/// hold of the VM's lock as the check, so no script runs between the two.
fn flush_functions(asynchronous: bool) -> Result<(), LuaVmBusy> {
    // One lock at a time: the store's is let go of before the name map's is
    // taken. Held together, in this order, they deadlocked against
    // `rebuild_fn_name_map_from_store`, which took them the other way round
    // (a `FUNCTION RESTORE` beside the flush).
    let (vm, (libraries, names)) = lua_vms_renew_for_admin_and(&[Vm::Functions], || {
        let libraries = std::mem::take(&mut *function_store().write());
        let names = std::mem::take(&mut *fn_name_to_library().write());
        (libraries, names)
    })?;
    // `ASYNC`: the VM and the libraries are freed in the background, and
    // counted as Redis counts them, a function each and one for the VM.
    if asynchronous {
        let functions: u64 = libraries.values().map(|l| l.functions.len() as u64).sum();
        crate::lazyfree::free_later((vm, libraries, names), functions + 1);
    }
    Ok(())
}

/// Take each of `vms` out under one hold of the lock, for the next script
/// or function to make a new one, and make each thread's own VMs of those
/// kinds stale. Only when no script holds the lock (`LUA_HOLD_DEPTH == 0`):
/// otherwise nothing is changed. Returns the VMs taken out, for the caller to
/// drop or free in the background.
///
/// Redis puts a new VM in at once and reports its size; here the new one is
/// made when first wanted, and 0 is reported until then. An empty VM of ours
/// (with cjson, cmsgpack, bit and the read-only proxies) is about 50 KB,
/// where Redis's suite allows a flushed functions VM 40000 bytes.
fn lua_vms_renew_for_admin(vms: &[Vm]) -> Result<Vec<Lua>, LuaVmBusy> {
    lua_vms_renew_for_admin_and(vms, || ()).map(|(old, ())| old)
}

/// [`lua_vms_renew_for_admin`], running `then` too before the lock is let
/// go, and only if the VMs were renewed. The lock is taken before any of the
/// function store's: `then` may take those, as a script does.
fn lua_vms_renew_for_admin_and<R>(
    vms: &[Vm],
    then: impl FnOnce() -> R,
) -> Result<(Vec<Lua>, R), LuaVmBusy> {
    let mut guard = LUA_VM.try_lock().ok_or(LuaVmBusy)?;
    if LUA_HOLD_DEPTH.load(Ordering::SeqCst) != 0 {
        return Err(LuaVmBusy);
    }
    let mut old = Vec::with_capacity(vms.len());
    for &vm in vms {
        vm.bytes().store(0, Ordering::Relaxed);
        vm.generation().fetch_add(1, Ordering::Release);
        old.extend(guard.of(vm).take());
        if vm == Vm::Functions {
            LOADS_SINCE_GC_STEP.store(0, Ordering::Relaxed);
        }
    }
    let done = then();
    drop(guard);
    Ok((old, done))
}

fn function_stats(ctx: &Ctx) -> Vec<u8> {
    let resp = crate::commands::handler::effective_resp_for_reply(ctx);
    let store = function_store().read();
    let lib_count = store.len() as i64;
    let fn_count: i64 = store.values().map(|l| l.functions.len() as i64).sum();
    drop(store);

    // The function that is running, if one is, and for how long it has been.
    let running = match RUNNING_FUNCTION.lock().clone() {
        Some((name, command)) if SCRIPT_BUSY.load(Ordering::Acquire) & VM_HELD != 0 => {
            let duration = crate::replication::unix_ms()
                .saturating_sub(LUA_SCRIPT_STARTED_MS.load(Ordering::Relaxed));
            Some((name, command, duration as i64))
        }
        _ => None,
    };
    function_stats_reply(
        resp,
        lib_count,
        fn_count,
        running
            .as_ref()
            .map(|(name, command, ms)| (name.as_str(), command.as_slice(), *ms)),
    )
}

/// `FUNCTION STATS`' reply, shaped for `resp` as Redis shapes it (#476):
/// maps under RESP3, flat arrays under RESP2, and a null `running_script`
/// when nothing runs.
fn function_stats_reply(
    resp: u8,
    lib_count: i64,
    fn_count: i64,
    running: Option<(&str, &[Vec<u8>], i64)>,
) -> Vec<u8> {
    let running = match running {
        Some((name, command, duration_ms)) => resp_map_for(
            resp,
            vec![
                resp_bulk_str("name"),
                resp_bulk_str(name),
                resp_bulk_str("command"),
                resp_array(command.iter().map(|arg| resp_bulk(arg)).collect()),
                resp_bulk_str("duration_ms"),
                resp_integer(duration_ms),
            ],
        ),
        None => resp_null_for(resp),
    };
    resp_map_for(
        resp,
        vec![
            resp_bulk_str("running_script"),
            running,
            resp_bulk_str("engines"),
            resp_map_for(
                resp,
                vec![
                    resp_bulk_str("LUA"),
                    resp_map_for(
                        resp,
                        vec![
                            resp_bulk_str("libraries_count"),
                            resp_integer(lib_count),
                            resp_bulk_str("functions_count"),
                            resp_integer(fn_count),
                        ],
                    ),
                ],
            ),
        ],
    )
}

/// Binary blob written by [`function_dump_payload`] / read by [`decode_function_dump_payload`].
const FUNCTION_DUMP_MAGIC: &[u8] = b"KVFN";
const FUNCTION_DUMP_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy)]
enum FunctionRestorePolicy {
    /// Default — merge with existing libraries; abort on name collision (Redis default).
    Append,
    Replace,
    Flush,
}

fn write_blob_u32_str(buf: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
    buf.extend_from_slice(b);
}

fn read_u32_le(data: &[u8], pos: &mut usize) -> Option<u32> {
    if *pos + 4 > data.len() {
        return None;
    }
    let v = u32::from_le_bytes(data[*pos..*pos + 4].try_into().ok()?);
    *pos += 4;
    Some(v)
}

fn read_blob_string(data: &[u8], pos: &mut usize) -> Option<String> {
    let len = read_u32_le(data, pos)? as usize;
    if *pos + len > data.len() {
        return None;
    }
    let s = std::str::from_utf8(&data[*pos..*pos + len])
        .ok()?
        .to_string();
    *pos += len;
    Some(s)
}

fn sorted_function_libs(store: &HashMap<String, FunctionLibrary>) -> Vec<FunctionLibrary> {
    let mut names: Vec<String> = store.keys().cloned().collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|n| store.get(&n).cloned())
        .collect()
}

fn same_fn_set(reg: &[String], stored: &[String]) -> bool {
    let mut a: Vec<&str> = reg.iter().map(String::as_str).collect();
    let mut b: Vec<&str> = stored.iter().map(String::as_str).collect();
    a.sort_unstable();
    b.sort_unstable();
    a == b
}

fn function_dump_payload() -> Vec<u8> {
    let store = function_store().read();
    let libs = sorted_function_libs(&store);
    drop(store);

    let mut buf = Vec::new();
    buf.extend_from_slice(FUNCTION_DUMP_MAGIC);
    buf.extend_from_slice(&FUNCTION_DUMP_FORMAT_VERSION.to_le_bytes());
    buf.extend_from_slice(&(libs.len() as u32).to_le_bytes());
    for lib in &libs {
        write_blob_u32_str(&mut buf, &lib.name);
        write_blob_u32_str(&mut buf, &lib.engine);
        write_blob_u32_str(&mut buf, &lib.body);
        let mut fnames = lib.functions.clone();
        fnames.sort();
        buf.extend_from_slice(&(fnames.len() as u32).to_le_bytes());
        for f in &fnames {
            write_blob_u32_str(&mut buf, f);
        }
    }

    let crc = crc64_digest(&buf);
    buf.extend_from_slice(&crc.to_le_bytes());
    buf
}

fn decode_kividb_function_dump_payload(data: &[u8]) -> Result<Vec<FunctionLibrary>, ()> {
    if data.len() < FUNCTION_DUMP_MAGIC.len() + 4 + 4 + 8 {
        return Err(());
    }
    let body_end = data.len() - 8;
    let crc_expected = u64::from_le_bytes(data[body_end..].try_into().map_err(|_| ())?);
    if crc64_digest(&data[..body_end]) != crc_expected {
        return Err(());
    }

    let mut pos = 0usize;
    if data.get(pos..pos + FUNCTION_DUMP_MAGIC.len()) != Some(FUNCTION_DUMP_MAGIC) {
        return Err(());
    }
    pos += FUNCTION_DUMP_MAGIC.len();

    let ver = read_u32_le(data, &mut pos).ok_or(())?;
    if ver != FUNCTION_DUMP_FORMAT_VERSION {
        return Err(());
    }

    let n = read_u32_le(data, &mut pos).ok_or(())? as usize;
    // `n` is the payload's word: each library takes some of its bytes.
    let mut out = Vec::with_capacity(n.min(data.len()));
    for _ in 0..n {
        let name = read_blob_string(data, &mut pos).ok_or(())?;
        let engine = read_blob_string(data, &mut pos).ok_or(())?;
        let body = read_blob_string(data, &mut pos).ok_or(())?;
        let nf = read_u32_le(data, &mut pos).ok_or(())? as usize;
        let mut functions = Vec::with_capacity(nf.min(data.len()));
        for _ in 0..nf {
            functions.push(read_blob_string(data, &mut pos).ok_or(())?);
        }
        out.push(FunctionLibrary {
            name,
            engine,
            body,
            functions,
            registered: Vec::new(),
        });
    }

    if pos != body_end {
        return Err(());
    }
    Ok(out)
}

/// Decode KiviDB's historical private format or Redis's RDB-based format.
/// The returned names identify Redis libraries whose function-name metadata
/// must be learned by running their source.
fn decode_function_dump_payload(
    data: &[u8],
) -> Result<(Vec<FunctionLibrary>, HashSet<String>), ()> {
    if data.starts_with(FUNCTION_DUMP_MAGIC) {
        return Ok((decode_kividb_function_dump_payload(data)?, HashSet::new()));
    }

    let mut libraries = Vec::new();
    let mut infer_functions = HashSet::new();
    for body in redis_function_dump_sources(data).ok_or(())? {
        let (engine, name) = parse_shebang(&body).map_err(|_| ())?;
        if !infer_functions.insert(name.clone()) {
            return Err(());
        }
        libraries.push(FunctionLibrary {
            name,
            engine,
            body,
            functions: Vec::new(),
            registered: Vec::new(),
        });
    }
    Ok((libraries, infer_functions))
}

fn compute_merged_store(
    incoming: Vec<FunctionLibrary>,
    policy: FunctionRestorePolicy,
) -> Result<HashMap<String, FunctionLibrary>, String> {
    let merged = merge_function_libraries(incoming, policy)?;
    // A function's name is its own across libraries: a payload that brings
    // one a library here already has is refused whole.
    let mut owners: HashMap<&str, &str> = HashMap::new();
    for lib in merged.values() {
        for function in &lib.functions {
            if owners.insert(function, &lib.name).is_some() {
                return Err(format!("ERR Function {function} already exists"));
            }
        }
    }
    Ok(merged)
}

fn merge_function_libraries(
    incoming: Vec<FunctionLibrary>,
    policy: FunctionRestorePolicy,
) -> Result<HashMap<String, FunctionLibrary>, String> {
    match policy {
        FunctionRestorePolicy::Flush => {
            let mut out = HashMap::new();
            for lib in incoming {
                out.insert(lib.name.clone(), lib);
            }
            Ok(out)
        }
        FunctionRestorePolicy::Append => {
            let mut current = function_store().read().clone();
            for lib in incoming {
                if current.contains_key(&lib.name) {
                    return Err(format!("ERR Library {} already exists", lib.name));
                }
                current.insert(lib.name.clone(), lib);
            }
            Ok(current)
        }
        FunctionRestorePolicy::Replace => {
            let mut current = function_store().read().clone();
            for lib in incoming {
                current.insert(lib.name.clone(), lib);
            }
            Ok(current)
        }
    }
}

/// The store's lock is taken before the name map's, as everywhere both are
/// held.
fn rebuild_fn_name_map_from_store() {
    let store = function_store().read();
    let mut m = fn_name_to_library().write();
    m.clear();
    for lib in store.values() {
        for fname in &lib.functions {
            m.insert(fname.clone(), lib.name.clone());
        }
    }
}

/// Reload the Lua VM from [`function_store`] (must match what was just compiled).
fn persist_merged_and_sync_maps(merged: HashMap<String, FunctionLibrary>) {
    let mut w = function_store().write();
    w.clear();
    for (k, v) in merged {
        w.insert(k, v);
    }
    drop(w);
    rebuild_fn_name_map_from_store();
}

fn load_merged_into_vm(
    merged: &mut HashMap<String, FunctionLibrary>,
    infer_functions: &HashSet<String>,
) -> Result<(), String> {
    let libs = sorted_function_libs(merged);
    let loaded = try_with_lua(
        Vm::Functions,
        |lua| -> Result<Vec<(String, Vec<Registered>)>, String> {
            let mut loaded = Vec::new();
            let mut owners: HashMap<String, String> = HashMap::new();
            for lib in &libs {
                let registered = load_library_code(lua, &lib.body, None)?;
                let names: Vec<String> = registered.iter().map(|f| f.name.clone()).collect();
                if !infer_functions.contains(&lib.name) && !same_fn_set(&names, &lib.functions) {
                    discard_registered(lua, &registered);
                    return Err(
                        "ERR restored library metadata does not match registered functions".into(),
                    );
                }
                if let Some(name) = names
                    .iter()
                    .find(|name| owners.insert((*name).clone(), lib.name.clone()).is_some())
                {
                    discard_registered(lua, &registered);
                    return Err(format!("ERR Function {name} already exists"));
                }
                commit_registered(lua, &registered, &[]).map_err(|e| {
                    format!("ERR Error registering functions: {}", lua_error_message(&e))
                })?;
                loaded.push((lib.name.clone(), registered));
            }
            Ok(loaded)
        },
    );
    let loaded = match loaded {
        Err(LuaVmBusy) => {
            return Err(
                "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE."
                    .into(),
            );
        }
        Ok(Ok(loaded)) => loaded,
        Ok(Err(error)) => {
            // The store was not changed. Drop any functions committed before
            // a later library failed; the next call rebuilds the VM from it.
            let _ = lua_vms_renew_for_admin(&[Vm::Functions]);
            return Err(error);
        }
    };
    for (name, registered) in loaded {
        if let Some(lib) = merged.values_mut().find(|lib| lib.name == name) {
            lib.functions = registered
                .iter()
                .map(|function| function.name.clone())
                .collect();
            lib.registered = registered;
        }
    }
    Ok(())
}

fn function_dump() -> Vec<u8> {
    resp_bulk(&function_dump_payload())
}

fn function_restore(ctx: &mut Ctx) -> Vec<u8> {
    let cmd = &ctx.cmd;
    if cmd.len() < 3 || cmd.len() > 4 {
        return resp_error(
            "unknown subcommand or wrong number of arguments for 'restore'. Try FUNCTION HELP.",
        );
    }

    let policy = if cmd.len() == 4 {
        let m = match std::str::from_utf8(cmd[3]) {
            Ok(s) => s,
            Err(_) => {
                return resp_error(
                    "Wrong restore policy given, value should be either FLUSH, APPEND or REPLACE.",
                );
            }
        };
        if m.eq_ignore_ascii_case("APPEND") {
            FunctionRestorePolicy::Append
        } else if m.eq_ignore_ascii_case("REPLACE") {
            FunctionRestorePolicy::Replace
        } else if m.eq_ignore_ascii_case("FLUSH") {
            FunctionRestorePolicy::Flush
        } else {
            return resp_error(
                "Wrong restore policy given, value should be either FLUSH, APPEND or REPLACE.",
            );
        }
    } else {
        FunctionRestorePolicy::Append
    };

    let longest = crate::commands::generics::longest_compressed(
        crate::commands::helpers::applying_stream(ctx),
    );
    let restored = crate::snapshot::lzf::at_most(longest, || {
        restore_function_payload(cmd[2], policy, "DUMP payload version or checksum are wrong")
    });
    match restored {
        Ok(()) => resp_simple("OK"),
        Err(e) => resp_error(&e),
    }
}

/// Load a `FUNCTION DUMP` payload under `policy`, as `FUNCTION RESTORE` does.
/// `unreadable` is the error for a payload that cannot be decoded.
fn restore_function_payload(
    payload: &[u8],
    policy: FunctionRestorePolicy,
    unreadable: &str,
) -> Result<(), String> {
    let (incoming, infer_functions) =
        decode_function_dump_payload(payload).map_err(|()| unreadable.to_string())?;
    let mut merged = compute_merged_store(incoming, policy)?;
    lua_vms_renew_for_admin(&[Vm::Functions])
        .map_err(|LuaVmBusy| BUSY_RUNNING_A_SCRIPT.to_string())?;
    load_merged_into_vm(&mut merged, &infer_functions)?;
    persist_merged_and_sync_maps(merged);
    Ok(())
}

/// Every library, as a `FUNCTION DUMP` payload, for a snapshot to keep.
/// `None` when no library is loaded, so that the snapshot is what it was
/// before it kept them.
pub(crate) fn library_snapshot() -> Option<Vec<u8>> {
    if function_store().read().is_empty() {
        return None;
    }
    Some(function_dump_payload())
}

const BUSY_RUNNING_A_SCRIPT: &str =
    "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.";

/// The libraries a snapshot kept, in place of those loaded, as Redis loads
/// the ones in an RDB file: a snapshot without any leaves none.
pub(crate) fn restore_library_snapshot(payload: Option<&[u8]>) -> Result<(), String> {
    match payload {
        // The server made this payload itself, so a decoding failure is in
        // a library's code, not in the version or checksum.
        Some(payload) => restore_function_payload(
            payload,
            FunctionRestorePolicy::Flush,
            "a library's code cannot be read: it must be UTF-8 and start with \
             `#!lua name=<library>`, and two libraries cannot share a name",
        ),
        None if function_store().read().is_empty() => Ok(()),
        None => {
            lua_vms_renew_for_admin(&[Vm::Functions])
                .map_err(|LuaVmBusy| BUSY_RUNNING_A_SCRIPT.to_string())?;
            persist_merged_and_sync_maps(HashMap::new());
            Ok(())
        }
    }
}

fn redis_function_dispatch(ctx: &mut Ctx) -> Vec<u8> {
    if ctx.cmd.len() < 2 {
        return resp_error("ERR wrong number of arguments for 'function' command");
    }
    let sub = String::from_utf8_lossy(ctx.cmd[1]).to_ascii_uppercase();
    match sub.as_str() {
        "LOAD" => function_load(ctx),
        "KILL" => kill_running(true),
        "DELETE" => function_delete(ctx),
        "LIST" => function_list(ctx),
        "FLUSH" => function_flush(ctx),
        "STATS" => function_stats(ctx),
        "DUMP" => function_dump(),
        "RESTORE" => function_restore(ctx),
        "HELP" => crate::commands::server::help(
            "FUNCTION",
            &[
                (
                    "LOAD [REPLACE] <FUNCTION CODE>",
                    "Create a new library with the given library name and code.",
                ),
                ("DELETE <LIBRARY NAME>", "Delete the given library."),
                (
                    "LIST [LIBRARYNAME <pattern>] [WITHCODE]",
                    "Return general information on all the libraries.",
                ),
                (
                    "STATS",
                    "Return information about the current function running and the available execution engines.",
                ),
                ("KILL", "Kill the current running function."),
                ("FLUSH [ASYNC|SYNC]", "Delete all the libraries."),
                (
                    "DUMP",
                    "Return a serialized payload representing the current libraries, can be restored using FUNCTION RESTORE command.",
                ),
                (
                    "RESTORE <PAYLOAD> [FLUSH|APPEND|REPLACE]",
                    "Restore the libraries represented by the given payload.",
                ),
            ],
        ),
        _ => resp_error(&format!(
            "ERR unknown subcommand '{}'. Try FUNCTION HELP.",
            String::from_utf8_lossy(ctx.cmd[1])
        )),
    }
}

fn script_cmd(ctx: &mut Ctx) -> Vec<u8> {
    if ctx.cmd.len() < 2 {
        return resp_error("ERR wrong number of arguments for 'script' command");
    }
    let sub = String::from_utf8_lossy(ctx.cmd[1]).to_ascii_uppercase();
    match sub.as_str() {
        "LOAD" => {
            if ctx.cmd.len() < 3 {
                return resp_error("ERR wrong number of arguments for 'script|load' command");
            }
            let source = match std::str::from_utf8(ctx.cmd[2]) {
                Ok(s) => s,
                Err(_) => return resp_error("ERR script is not valid UTF-8"),
            };
            if let Err(e) = script_compiles(source) {
                return resp_error(&e);
            }
            let sha = sha1_hex(source);
            // Loaded again, it stays the copy that is already compiled.
            script_store()
                .write()
                .entry(sha.clone())
                .or_insert_with(|| Arc::from(source));
            eval_script_loaded(&sha);
            resp_bulk_str(&sha)
        }
        "EXISTS" => {
            let store = script_store().read();
            let mut parts: Vec<Vec<u8>> = Vec::new();
            for sha_bytes in ctx.cmd.iter().skip(2) {
                let sha = std::str::from_utf8(sha_bytes)
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();
                let n = if store.contains_key(&sha) { 1 } else { 0 };
                parts.push(resp_integer(n));
            }
            resp_array(parts)
        }
        "FLUSH" => {
            // `SCRIPT FLUSH [ASYNC|SYNC]`: the scripts go, and so does the VM
            // that compiled them, as Redis resets its scripting VM. (A script
            // running now keeps it until it ends: see `EVAL_VM_FLUSHED`.) `ASYNC` frees
            // them in the background when there are more than 64, as Redis
            // does (`freeLuaScriptsAsync`), counting the scripts.
            let async_free = match ctx.cmd.get(2) {
                None => false,
                Some(word) if ctx.cmd.len() == 3 && word.eq_ignore_ascii_case(b"SYNC") => false,
                Some(word) if ctx.cmd.len() == 3 && word.eq_ignore_ascii_case(b"ASYNC") => true,
                Some(_) => return resp_error("ERR SCRIPT FLUSH only support SYNC|ASYNC option"),
            };
            let scripts = std::mem::take(&mut *script_store().write());
            *EVAL_SCRIPTS.lock() = EvalScripts::default();
            let vm = flush_eval_vm();
            if async_free && scripts.len() > 64 {
                let n = scripts.len() as u64;
                crate::lazyfree::free_later((vm, scripts), n);
            }
            resp_simple("OK")
        }
        "RESET" => match lua_vms_renew_for_admin(&[Vm::Eval, Vm::Functions]).map(drop) {
            Ok(()) => resp_simple("OK"),
            Err(LuaVmBusy) => resp_error(
                "BUSY Redis is busy running a script. You can only call SCRIPT KILL or SHUTDOWN NOSAVE.",
            ),
        },
        "KILL" => kill_running(false),
        "DEBUG" => match ctx.cmd.get(2) {
            Some(mode)
                if [&b"YES"[..], b"SYNC", b"NO"]
                    .iter()
                    .any(|m| mode.eq_ignore_ascii_case(m)) =>
            {
                resp_simple("OK")
            }
            _ => resp_error("ERR Use SCRIPT DEBUG YES/SYNC/NO"),
        },
        "HELP" => resp_array(
            [
                "SCRIPT <subcommand> [<arg> [value] [opt] ...]. Subcommands are:",
                "DEBUG (YES|SYNC|NO)",
                "    Set the debug mode for subsequent scripts executed.",
                "EXISTS <sha1> [<sha1> ...]",
                "    Return information about the existence of the scripts in the script cache.",
                "FLUSH [ASYNC|SYNC]",
                "    Flush the Lua scripts cache. Very dangerous on replicas.",
                "    When called without the optional mode argument, the behavior is determined by the",
                "    lazyfree-lazy-user-flush configuration directive. Valid modes are:",
                "    * ASYNC: Asynchronously flush the scripts cache.",
                "    * SYNC: Synchronously flush the scripts cache.",
                "KILL",
                "    Kill the currently executing Lua script.",
                "LOAD <script>",
                "    Load a script into the scripts cache without executing it.",
                "HELP",
                "    Print this help.",
            ]
            .iter()
            .map(|line| resp_simple(line))
            .collect(),
        ),
        _ => resp_error(&format!(
            "ERR unknown subcommand '{}'. Try SCRIPT HELP.",
            String::from_utf8_lossy(ctx.cmd[1])
        )),
    }
}

/// For the tests of [`super::lua_codec`]: a VM as scripts have it, and in it
/// the `cjson.encode` and `cmsgpack.unpack` that know every case.
#[cfg(test)]
pub(super) fn codec_test_vm() -> (Lua, LuaFunction, LuaFunction) {
    let lua = new_lua_vm();
    let every = |name: &str| lua.named_registry_value(name).unwrap();
    let (encode, unpack) = (
        every("__kividb_every_cjson_encode"),
        every("__kividb_every_cmsgpack_unpack"),
    );
    (lua, encode, unpack)
}

#[cfg(test)]
mod lua_busy_allow_tests {
    use super::*;

    #[test]
    fn redis_style_cmds_allowed_while_vm_busy_for_others() {
        assert!(lua_command_allowed_while_busy(&[b"FUNCTION", b"STATS"]));
        assert!(lua_command_allowed_while_busy(&[b"function", b"stats"]));
        assert!(lua_command_allowed_while_busy(&[b"FUNCTION", b"KILL"]));
        assert!(lua_command_allowed_while_busy(&[b"SCRIPT", b"KILL"]));
        assert!(!lua_command_allowed_while_busy(&[b"FUNCTION", b"LIST"]));
        assert!(!lua_command_allowed_while_busy(&[b"PING"]));
    }

    /// A flush and a rebuild of the name map (what `FUNCTION RESTORE` ends
    /// with) at the same time never deadlock. The flush held the store's
    /// lock while it took the name map's, and the rebuild took them the
    /// other way round.
    #[test]
    fn a_flush_beside_a_rebuild_of_the_name_map_does_not_deadlock() {
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        for flusher in [true, false] {
            let done_tx = done_tx.clone();
            crate::cpus::spawn(move || {
                for _ in 0..200_000 {
                    if flusher {
                        let _ = flush_functions(false);
                    } else {
                        rebuild_fn_name_map_from_store();
                    }
                }
                let _ = done_tx.send(());
            });
        }
        for _ in 0..2 {
            done_rx
                .recv_timeout(std::time::Duration::from_secs(60))
                .expect("a flush and a rebuild of the name map deadlocked");
        }
    }

    /// A `FUNCTION FLUSH` refused because a script holds the VM leaves the
    /// libraries where they were (#559).
    #[test]
    fn a_refused_function_flush_keeps_the_libraries() {
        let (lib, function) = ("flush_refused_559", "flush_refused_559_f");
        let held = LUA_VM.lock();
        function_store().write().insert(
            lib.to_string(),
            FunctionLibrary {
                name: lib.to_string(),
                engine: "LUA".to_string(),
                body: String::new(),
                functions: vec![function.to_string()],
                registered: Vec::new(),
            },
        );
        fn_name_to_library()
            .write()
            .insert(function.to_string(), lib.to_string());

        let refused = flush_functions(false);
        let kept = function_store().read().contains_key(lib);
        let named = fn_name_to_library().read().contains_key(function);
        function_store().write().remove(lib);
        fn_name_to_library().write().remove(function);
        drop(held);

        assert!(refused.is_err());
        assert!(kept, "the library was taken out by a refused flush");
        assert!(
            named,
            "the function's name was taken out by a refused flush"
        );
    }
}

#[cfg(test)]
mod function_stats_reply_tests {
    use super::function_stats_reply;

    /// Redis 8.10's bytes for a function that has run for 502 ms.
    #[test]
    fn a_running_function_is_a_map_under_resp3_and_an_array_under_resp2() {
        let command = [b"FCALL".to_vec(), b"spin".to_vec(), b"0".to_vec()];
        let running = Some(("spin", &command[..], 502));
        assert_eq!(
            function_stats_reply(2, 1, 3, running),
            b"*4\r\n$14\r\nrunning_script\r\n*6\r\n$4\r\nname\r\n$4\r\nspin\r\n\
              $7\r\ncommand\r\n*3\r\n$5\r\nFCALL\r\n$4\r\nspin\r\n$1\r\n0\r\n\
              $11\r\nduration_ms\r\n:502\r\n$7\r\nengines\r\n*2\r\n$3\r\nLUA\r\n\
              *4\r\n$15\r\nlibraries_count\r\n:1\r\n$15\r\nfunctions_count\r\n:3\r\n"
                .to_vec()
        );
        assert_eq!(
            function_stats_reply(3, 1, 3, running),
            b"%2\r\n$14\r\nrunning_script\r\n%3\r\n$4\r\nname\r\n$4\r\nspin\r\n\
              $7\r\ncommand\r\n*3\r\n$5\r\nFCALL\r\n$4\r\nspin\r\n$1\r\n0\r\n\
              $11\r\nduration_ms\r\n:502\r\n$7\r\nengines\r\n%1\r\n$3\r\nLUA\r\n\
              %2\r\n$15\r\nlibraries_count\r\n:1\r\n$15\r\nfunctions_count\r\n:3\r\n"
                .to_vec()
        );
    }
}

#[cfg(test)]
mod resp_parse_key_tests {
    use super::*;

    /// A RESP3 map or set takes any converted value as its key, as in Redis:
    /// a status reply (`+results`) becomes the table `{ok='results'}`.
    #[test]
    fn a_status_reply_is_a_map_key_or_set_member() {
        let lua = Lua::new();
        let (v, _) = parse_resp_value(&lua, b"%1\r\n+results\r\n:7\r\n", 0).unwrap();
        let LuaValue::Table(outer) = v else { panic!() };
        let map: mlua::Table = outer.get("map").unwrap();
        let (k, n): (mlua::Table, i64) = map.pairs().next().unwrap().unwrap();
        assert_eq!(k.get::<String>("ok").unwrap(), "results");
        assert_eq!(n, 7);

        let (v, _) = parse_resp_value(&lua, b"~1\r\n+x\r\n", 0).unwrap();
        let LuaValue::Table(outer) = v else { panic!() };
        let set: mlua::Table = outer.get("set").unwrap();
        let (k, yes): (mlua::Table, bool) = set.pairs().next().unwrap().unwrap();
        assert_eq!(k.get::<String>("ok").unwrap(), "x");
        assert!(yes);
    }

    /// A null key, which Lua refuses, is a clean error, not a panic.
    #[test]
    fn a_null_key_is_an_error() {
        let lua = Lua::new();
        for buf in [&b"%1\r\n_\r\n:1\r\n"[..], b"~1\r\n_\r\n"] {
            let err = parse_resp_value(&lua, buf, 0).unwrap_err().to_string();
            assert!(err.contains("must not be nil"), "{err}");
        }
    }
}

#[cfg(test)]
mod reply_writer_tests {
    use super::*;

    const PROTOCOLS: [ReplyProtocol; 4] = [
        ReplyProtocol {
            client: 2,
            script: 2,
        },
        ReplyProtocol {
            client: 3,
            script: 2,
        },
        ReplyProtocol {
            client: 2,
            script: 3,
        },
        ReplyProtocol {
            client: 3,
            script: 3,
        },
    ];

    /// The reply `src` evaluates to, written by the path scripts take and by
    /// the one before #901 (`lua_to_resp_inner` alone), for every protocol:
    /// the same bytes, or the same error. Where `write_reply` writes the
    /// reply itself, that is checked as well. True if it did.
    fn same_reply(lua: &Lua, src: &str) -> bool {
        let value: LuaValue = lua
            .load(src)
            .eval()
            .unwrap_or_else(|e| panic!("{src}: {e}"));
        let mut fast = false;
        for protocol in PROTOCOLS {
            let old = lua_to_resp_inner(lua, value.clone(), 0, protocol).map_err(|e| e.to_string());
            let new = reply_to_resp(lua, value.clone(), protocol).map_err(|e| e.to_string());
            assert_eq!(
                new, old,
                "{src} (client {}, script {})",
                protocol.client, protocol.script
            );
            if let LuaValue::Table(table) = &value
                && let Some(out) = fast_table_reply(lua, table, protocol)
            {
                assert_eq!(Ok(out), old, "{src}: write_reply");
                fast = true;
            }
        }
        fast
    }

    #[test]
    fn write_reply_writes_what_the_old_path_writes() {
        let lua = new_lua_vm();
        let fast = [
            "return {}",
            "return {1, 2, 3}",
            "return {1, nil, 3}",
            "return {nil, 2}",
            "return {'a', 'b', {'c', {'d'}}}",
            "return {ok = 'fine'}",
            "return {ok = 'a\\r\\nb\\nc'}",
            "return {ok = ''}",
            "return {err = 'ERR bad'}",
            "return {err = 'no prefix'}",
            "return {err = '\\255\\254'}",
            "return {ok = 5, 1}",
            "return {ok = 5}",
            "return {err = 5}",
            "return {x = 1, 2}",
            "return {'a\\0b', '', 'x'}",
            "return {math.mininteger, math.maxinteger, -1, 0}",
            "return {3.0, 3.7, -2.5, 0/0, 1/0, -1/0, -0.0, 2^63, -2^63, 1e300}",
            "return {true, false, true}",
            "return {1, {2, {3, {4, {5}}}}}",
        ];
        for src in fast {
            assert!(same_reply(&lua, src), "{src}: write_reply did not write it");
        }
        let other = [
            "return nil",
            "return true",
            "return false",
            "return 1",
            "return 1.5",
            "return 'x\\0y'",
            "return ''",
            "return {1, {err = 'ERR nested'}}",
            "return {{ok = 'nested'}, 2}",
            "return {1, set = {}}",
            "return {set = {a = true}}",
            "return {map = {a = 1}}",
            "return {map = {}}",
            "return {double = 1.5}",
            "return {double = 3}",
            "return {double = 'x'}",
            "return {big_number = '12345678901234567890'}",
            "return {big_number = 5}",
            "return {verbatim_string = {format = 'txt', string = 'hi'}}",
            "return {verbatim_string = {format = 1, string = 'hi'}}",
            "return {map = 1, 7}",
            "return {set = 'x', 8}",
            "return {ok = 'both', err = 'both'}",
            "return function() end",
            "return {function() end, coroutine.create(function() end)}",
            "local t = {} t[1] = t return t",
            "local t = {} t[1] = {t} return t",
            "local t = {} local c = t for i = 1, 33 do c[1] = {} c = c[1] end return t",
            "local t = {} local c = t for i = 1, 65 do c[1] = {} c = c[1] end return t",
            "local t = {} local c = t for i = 1, 33 do c[1] = i c[2] = {} c = c[2] end return t",
            "local t = {} local c = t for i = 1, 65 do c[1] = i c[2] = {} c = c[2] end return t",
            "local t = {} local c = t for i = 1, 9000 do c[1] = {} c = c[1] end return t",
        ];
        for src in other {
            same_reply(&lua, src);
        }
    }

    /// Random nested values from a fixed seed: what a script returns, of
    /// every shape the writer knows and some it leaves.
    struct Gen(u64);

    impl Gen {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }

        fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
            from[self.next() as usize % from.len()]
        }

        fn value(&mut self, depth: u32) -> String {
            const SCALARS: [&str; 16] = [
                "nil",
                "true",
                "false",
                "0",
                "-1",
                "42",
                "3.0",
                "2.5",
                "0/0",
                "1/0",
                "math.mininteger",
                "'s'",
                "''",
                "'a\\0b'",
                "'ERR x'",
                "'\\r\\n'",
            ];
            let kind = if depth >= 4 { 0 } else { self.next() % 6 };
            match kind {
                0 | 1 => self.pick(&SCALARS).to_string(),
                2 | 3 => {
                    let n = self.next() % 6;
                    let items: Vec<String> = (0..n).map(|_| self.value(depth + 1)).collect();
                    format!("{{{}}}", items.join(", "))
                }
                4 => {
                    let inner = self.value(depth + 1);
                    match self.next() % 10 {
                        0 => format!("{{ok = {}}}", self.pick(&["'fine'", "5", "'a\\nb'"])),
                        1 => format!("{{err = {}}}", self.pick(&["'ERR e'", "'plain'", "7"])),
                        2 => format!("{{double = {}}}", self.pick(&["1.5", "2", "'x'"])),
                        3 => format!("{{set = {{a = true}}, {inner}}}"),
                        4 => format!("{{map = {{k = {inner}}}}}"),
                        5 => format!("{{big_number = '{}'}}", self.next()),
                        6 => format!("{{x = 1, {inner}}}"),
                        7 => format!("{{[2] = {inner}}}"),
                        8 => format!("{{[1] = {{[1] = {inner}}}}}"),
                        _ => format!("{{{inner}, nil, {inner}}}"),
                    }
                }
                _ => format!("{{{}}}", self.value(depth + 1)),
            }
        }
    }

    #[test]
    fn write_reply_writes_what_the_old_path_writes_for_random_values() {
        let lua = new_lua_vm();
        let mut generator = Gen(901);
        let mut fast = 0;
        for _ in 0..400 {
            let src = format!("return {}", generator.value(0));
            fast += usize::from(same_reply(&lua, &src));
        }
        // A good part of them is written the new way.
        assert!(fast > 100, "{fast}");
    }
}

#[cfg(test)]
mod script_flush_tests {
    use super::{Vm, flush_eval_vm, try_with_lua};

    /// A `SCRIPT FLUSH` that finds a script holding the VM cannot take it
    /// out then: it goes when that script ends, and the next script is
    /// given a new one.
    #[test]
    fn a_flush_while_a_script_runs_renews_the_vm_when_it_ends() {
        struct Mark;
        try_with_lua(Vm::Eval, |lua| {
            lua.set_app_data(Mark);
            assert!(flush_eval_vm().is_empty());
            assert!(lua.app_data_ref::<Mark>().is_some());
        })
        .unwrap();
        let kept = try_with_lua(Vm::Eval, |lua| lua.app_data_ref::<Mark>().is_some()).unwrap();
        assert!(!kept, "the VM flushed while a script ran is still there");
    }
}
