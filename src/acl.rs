use ahash::AHashMap;
use parking_lot::RwLock;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Count of connected clients whose authenticated user has a non-wildcard
/// key pattern. When this is zero the key check in execute_command is a
/// single Relaxed load and a branch — effectively free.
pub static RESTRICTED_KEY_CLIENTS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// The gate of the per-command check in `handler::run_command`: the
/// clients counted in [`ACL_CMD_CLIENTS`], plus one on a replica with
/// `replica-serve-stale-data no`, whose check runs where the ACL's does
/// (`replication::stale`). Same free-when-zero trick as
/// `RESTRICTED_KEY_CLIENTS`. Whether the ACL itself is asked is decided by
/// [`ACL_CMD_CLIENTS`], never by this.
pub static RESTRICTED_CMD_CLIENTS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Count of connected clients whose authenticated user's `commands` rule
/// string is not the trivial "+@all" (i.e. some command may be denied), or
/// who may not use every pub/sub channel. Changed only together with
/// [`RESTRICTED_CMD_CLIENTS`], by [`count_cmd_restricted`].
pub static ACL_CMD_CLIENTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A connection's user starts (`true`) or stops being one whose commands
/// or channels the ACL may refuse: [`ACL_CMD_CLIENTS`] and the gate
/// [`RESTRICTED_CMD_CLIENTS`] move together. The ACL's own count goes up
/// first and down last, so that while the gate is open for it, it is
/// counted.
pub fn count_cmd_restricted(restricted: bool) {
    use std::sync::atomic::Ordering::SeqCst;
    if restricted {
        ACL_CMD_CLIENTS.fetch_add(1, SeqCst);
        RESTRICTED_CMD_CLIENTS.fetch_add(1, SeqCst);
    } else {
        RESTRICTED_CMD_CLIENTS.fetch_sub(1, SeqCst);
        ACL_CMD_CLIENTS.fetch_sub(1, SeqCst);
    }
}

/// Bumped on every change to the ACL. A connection compares it with the value
/// it last saw before running a command, and re-reads its user's rules when
/// they differ; see [`resync_connection`].
///
/// The two counters above are worked out when a connection authenticates. On
/// their own that meant a rule changed *afterwards* never reached a connection
/// that was already open: revoke a command or a key pattern from a user, and
/// every client already logged in as that user kept the access — indefinitely,
/// on the fast path, where the counters said nobody needed checking. The same
/// gap let a transaction queued before a revocation run after it.
pub static ACL_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Record that the ACL changed. Call after any mutation of the user table.
pub fn acl_changed() {
    ACL_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Bring a connection's restriction flags (and the global counters they
/// feed) into line with the ACL as it now stands.
///
/// Returns `false` if the connection's user no longer exists; the connection
/// should then be closed, as Redis does when a user is deleted.
pub fn resync_connection(
    store: &AclStore,
    user: Option<&str>,
    epoch_seen: &mut u64,
    key_restricted: &mut bool,
    cmd_restricted: &mut bool,
) -> bool {
    *epoch_seen = ACL_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    let Some(name) = user else {
        // Not authenticated: nothing to keep in step.
        return true;
    };
    match store.read().get(name) {
        Some(user) => {
            track_restriction_counters(user, key_restricted, cmd_restricted);
            true
        }
        None => false,
    }
}

// ── ACL user ──────────────────────────────────────────────────────────────────

/// One key pattern of a user: `~pattern` (read and write), `%R~pattern`,
/// `%W~pattern` or `%RW~pattern`. The pattern is bytes, any bytes but white
/// space and NUL, as in Redis, and is matched against a key's bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPattern {
    pub pattern: Vec<u8>,
    pub read: bool,
    pub write: bool,
    /// Both, but not from one rule (`~pattern`, `%RW~pattern`): from
    /// `%R~pattern` and `%W~pattern`. A `~*` so made does not refuse the patterns given after
    /// it, as an explicit `~*` does, and is written to a file as the two
    /// ([`KeyPattern::file_rule`]).
    pub made_of_two: bool,
}

impl KeyPattern {
    /// `~pattern`: both reading and writing.
    pub fn read_write(pattern: impl AsRef<[u8]>) -> Self {
        Self {
            pattern: pattern.as_ref().to_vec(),
            read: true,
            write: true,
            made_of_two: false,
        }
    }

    fn is_all(&self) -> bool {
        self.pattern == b"*" && self.read && self.write
    }

    /// The rule that gives it, as Redis writes one (`sdsCatPatternString`):
    /// `~app:*`, `%R~cache:*`, `%W~log:*`, the pattern's own bytes after it.
    pub fn rule(&self) -> Vec<u8> {
        let flag: &[u8] = match (self.read, self.write) {
            (true, false) => b"%R~",
            (false, true) => b"%W~",
            _ => b"~",
        };
        [flag, &self.pattern].concat()
    }

    /// The rule or rules for a file (`ACL SAVE`, `CONFIG REWRITE`): one made
    /// of two is written as the two, so that it is read back as it is, a
    /// `~*` that takes more patterns after it included, and 1.3.0 reads it.
    fn file_rule(&self) -> Vec<u8> {
        if self.made_of_two {
            [b"%R~", &self.pattern[..], b" %W~", &self.pattern].concat()
        } else {
            self.rule()
        }
    }
}

/// A selector: a second, independent set of permissions on a user
/// (`(~cache:* +get)`). A command is allowed if the user's own rules allow it
/// *or* any one selector allows it — command, keys and channels together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selector {
    pub commands: String,
    pub keys: Vec<KeyPattern>,
    /// Channel patterns, bytes, held without their `&`.
    pub channels: Vec<Vec<u8>>,
}

impl Default for Selector {
    fn default() -> Self {
        Self {
            commands: "-@all".into(),
            keys: Vec::new(),
            channels: Vec::new(),
        }
    }
}

impl Selector {
    /// `(~k resetchannels -@all +get)`, as `ACL LIST` writes a selector, or
    /// with `file` the ACL file.
    fn rule(&self, file: bool) -> Vec<u8> {
        let mut out = b"(".to_vec();
        out.extend_from_slice(&describe_permissions(
            &self.keys,
            &self.channels,
            &self.commands,
            file,
        ));
        out.push(b')');
        out
    }
}

#[derive(Clone, Debug)]
pub struct AclUser {
    pub name: String,
    /// true = user is active (on), false = disabled (off)
    pub enabled: bool,
    /// true = no password required (nopass flag)
    pub nopass: bool,
    /// Hashed passwords (SHA-256 hex). Empty, without `nopass`, means the user
    /// cannot authenticate at all.
    pub passwords: Vec<String>,
    /// Command permissions: "+@all" / "-@all" / "+cmd" / "-cmd", applied left
    /// to right.
    pub commands: String,
    /// Key patterns. A key is allowed if it matches any of them; the pattern
    /// `*` is "all keys", and no patterns is "no keys".
    pub keys: Vec<KeyPattern>,
    /// Pub/sub channel patterns, bytes, held without their `&`. `*` is
    /// every channel, none is no channel.
    pub channels: Vec<Vec<u8>>,
    /// Further permission sets; see [`Selector`].
    pub selectors: Vec<Selector>,
}

impl AclUser {
    /// A user as `ACL SETUSER` first creates it, and as a line of an ACL file
    /// starts out: off, no password, no keys, no channels, no commands.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            enabled: false,
            nopass: false,
            passwords: vec![],
            commands: "-@all".into(),
            keys: Vec::new(),
            channels: Vec::new(),
            selectors: Vec::new(),
        }
    }

    /// The default user — full permissions; `nopass` unless `requirepass` is
    /// set.
    pub fn default_user(requirepass: &str) -> Self {
        let (nopass, passwords) = if requirepass.is_empty() {
            (true, vec![])
        } else {
            // Store SHA-256 of the password
            (false, vec![sha256_hex(requirepass)])
        };
        Self {
            name: "default".into(),
            enabled: true,
            nopass,
            passwords,
            commands: "+@all".into(),
            keys: vec![KeyPattern::read_write("*")],
            channels: vec!["*".into()],
            selectors: Vec::new(),
        }
    }

    /// May use every key (`~*` / `allkeys`).
    pub fn all_keys(&self) -> bool {
        all_keys(&self.keys)
    }

    /// May read every key (`~*`, `allkeys` or `%R~*`).
    pub fn reads_all_keys(&self) -> bool {
        self.keys.iter().any(|k| k.pattern == b"*" && k.read)
    }

    /// May use every pub/sub channel (`&*` / `allchannels`).
    pub fn all_channels(&self) -> bool {
        all_channels(&self.channels)
    }

    /// Whether `password` authenticates this user.
    /// Whether `password`, as the client sent it (any bytes, as in Redis),
    /// logs in as this user.
    pub fn accepts(&self, password: impl AsRef<[u8]>) -> bool {
        self.enabled && (self.nopass || self.passwords.contains(&sha256_hex(password)))
    }

    /// The key patterns as `ACL GETUSER` prints them: `~app:* %R~cache:*`,
    /// each pattern its bytes.
    pub fn keys_string(&self) -> Vec<u8> {
        keys_rules(&self.keys)
    }

    /// The channel patterns as `ACL GETUSER` prints them: `&news.*`.
    pub fn channels_string(&self) -> Vec<u8> {
        channels_rules(&self.channels)
    }

    /// The user as `ACL LIST` shows it, a line as Redis writes one: the
    /// patterns are their own bytes.
    pub fn to_acl_line(&self) -> Vec<u8> {
        self.line(false)
    }

    /// The user's line in an ACL file or the config file: `ACL LIST`'s, but
    /// for how [`KeyPattern::file_rule`] writes a pattern. What this writes,
    /// [`parse_acl_file`] reads back to the same user.
    pub fn to_file_line(&self) -> Vec<u8> {
        self.line(true)
    }

    fn line(&self, file: bool) -> Vec<u8> {
        let mut out = format!(
            "user {} {}",
            self.name,
            if self.enabled { "on" } else { "off" }
        )
        .into_bytes();
        if self.nopass {
            out.extend_from_slice(b" nopass");
        }
        // A user with neither `nopass` nor a password cannot log in. It used
        // to be written as `nopass` — which, read back, let anyone in.
        for hash in &self.passwords {
            out.extend_from_slice(b" #");
            out.extend_from_slice(hash.as_bytes());
        }
        out.push(b' ');
        out.extend_from_slice(&describe_permissions(
            &self.keys,
            &self.channels,
            &self.commands,
            file,
        ));
        for selector in &self.selectors {
            out.push(b' ');
            out.extend_from_slice(&selector.rule(file));
        }
        out
    }
}

/// `rules`, a space between each.
fn join(rules: impl Iterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    for rule in rules {
        if !out.is_empty() {
            out.push(b' ');
        }
        out.extend_from_slice(&rule);
    }
    out
}

fn keys_rules(keys: &[KeyPattern]) -> Vec<u8> {
    join(keys.iter().map(KeyPattern::rule))
}

fn channels_rules(channels: &[Vec<u8>]) -> Vec<u8> {
    join(channels.iter().map(|c| [&b"&"[..], c].concat()))
}

fn all_keys(keys: &[KeyPattern]) -> bool {
    keys.iter().any(KeyPattern::is_all)
}

fn all_channels(channels: &[Vec<u8>]) -> bool {
    channels.iter().any(|c| c == b"*")
}

/// `~a ~b resetchannels &c +@all` — keys, channels, commands, in the order
/// Redis prints them and in a form that can be applied to an empty user.
/// With `file`, the keys as a file has them ([`KeyPattern::file_rule`]).
fn describe_permissions(
    keys: &[KeyPattern],
    channels: &[Vec<u8>],
    commands: &str,
    file: bool,
) -> Vec<u8> {
    let mut out = if keys.is_empty() {
        b"resetkeys".to_vec()
    } else if file {
        join(keys.iter().map(KeyPattern::file_rule))
    } else {
        keys_rules(keys)
    };
    out.push(b' ');
    if channels.is_empty() {
        out.extend_from_slice(b"resetchannels");
    } else {
        out.extend_from_slice(&channels_rules(channels));
    }
    out.push(b' ');
    out.extend_from_slice(commands.as_bytes());
    out
}

// ── SHA-256 helper ─────────────────────────────────────────────────────────────

pub fn sha256_hex(input: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(input.as_ref());
    hash.iter().map(|b| format!("{:02x}", b)).collect()
}

// ── ACL store ─────────────────────────────────────────────────────────────────

pub type AclStore = Arc<RwLock<AHashMap<String, AclUser>>>;

pub fn new_acl_store(requirepass: &str) -> AclStore {
    let mut map = AHashMap::new();
    map.insert("default".into(), AclUser::default_user(requirepass));
    Arc::new(RwLock::new(map))
}

/// Whether a connection that has not sent `AUTH` is the `default` user.
///
/// It is when — and only when — `default` is enabled and needs no password.
/// This is read from the user table, where `--requirepass`, an ACL file,
/// `ACL SETUSER default …` and `CONFIG SET requirepass` all end up. It used
/// to be read from `--requirepass` alone, so a password given to `default`
/// any other way was not asked for: every connection started out logged in.
pub fn default_user_is_open(store: &AclStore) -> bool {
    store
        .read()
        .get("default")
        .is_some_and(|user| user.enabled && user.nopass)
}

/// Redis's reply to `AUTH <password>` when the default user needs none.
pub const AUTH_WITHOUT_PASSWORD: &str = "-ERR AUTH <password> called without any password \
    configured for the default user. Are you sure your configuration is correct?\r\n";

/// The user `username` authenticates as with `password`, if it does.
pub fn authenticate(
    store: &AclStore,
    username: &str,
    password: impl AsRef<[u8]>,
) -> Option<AclUser> {
    let password = password.as_ref();
    let user = store
        .read()
        .get(username)
        .filter(|user| user.accepts(password))
        .cloned();
    if user.is_none() {
        log_verbose!(
            "Authentication failed for user '{username}': unknown user, wrong password, or \
             user disabled. ACL LOG has the client's address"
        );
    }
    user
}

// ── ACL log ───────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct AclLogEntry {
    pub id: u64,
    pub reason: String,              // "auth" or "command" or "key" or "channel"
    pub context: String,             // "toplevel" or "multi" or "lua"
    pub object: Vec<u8>,             // the offending command/key/channel name, its bytes
    pub username: String,            // which user triggered it
    pub age_seconds: f64,            // seconds since the event (computed at query time)
    pub client_info: String,         // addr:port
    pub timestamp_created: u64,      // Unix ms when created
    pub timestamp_last_updated: u64, // Unix ms of the last event merged into it
    pub count: u64,                  // how many times this event was seen
}

pub struct AclLog {
    entries: RwLock<std::collections::VecDeque<AclLogEntry>>,
    next_id: std::sync::atomic::AtomicU64,
    /// `acllog-max-len`: 0 keeps nothing.
    max_len: std::sync::atomic::AtomicUsize,
}

impl AclLog {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(std::collections::VecDeque::new()),
            // As Redis's: the first entry is 0.
            next_id: std::sync::atomic::AtomicU64::new(0),
            max_len: std::sync::atomic::AtomicUsize::new(128),
        }
    }

    /// Add `entry`, as Redis's `addACLLogEntry` does: if one of the ten
    /// newest entries has the same reason, context, object and user and was
    /// last updated within 60 seconds, that entry is counted once more,
    /// takes this one's client and time, and becomes the newest; otherwise
    /// `entry` is added, with an id of its own.
    pub fn push(&self, mut entry: AclLogEntry) {
        const GROUPING_MS: u64 = 60_000;
        let max_len = self.max_len();
        let mut log = self.entries.write();
        if max_len == 0 {
            log.clear();
            return;
        }
        let newest = log.len();
        let matched = (0..newest).rev().take(10).find(|&i| {
            let e = &log[i];
            e.reason == entry.reason
                && e.context == entry.context
                && e.timestamp_last_updated
                    .abs_diff(entry.timestamp_last_updated)
                    <= GROUPING_MS
                && e.object == entry.object
                && e.username == entry.username
        });
        if let Some(i) = matched {
            let mut e = log.remove(i).expect("an index found in the log");
            e.count += 1;
            e.client_info = entry.client_info;
            e.timestamp_last_updated = entry.timestamp_last_updated;
            log.push_back(e);
            return;
        }
        entry.id = self.next_id();
        log.push_back(entry);
        while log.len() > max_len {
            log.pop_front();
        }
    }

    /// Record a refusal: a command, key or channel the user's rules refuse,
    /// or a failed AUTH. The context is the one the connection is in (see
    /// [`log_context`]): `toplevel`, `multi` or `lua`.
    pub fn record(&self, reason: &str, object: &[u8], username: &str, client_info: &str) {
        // Counted for `INFO` whether or not the log keeps entries.
        let counter = match reason {
            "auth" => &crate::stats::ACL_DENIED_AUTH,
            "command" => &crate::stats::ACL_DENIED_CMD,
            "key" => &crate::stats::ACL_DENIED_KEY,
            _ => &crate::stats::ACL_DENIED_CHANNEL,
        };
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.push(AclLogEntry {
            id: 0,
            reason: reason.into(),
            context: LOG_CONTEXT.with(|context| context.get()).into(),
            object: object.to_vec(),
            username: username.into(),
            age_seconds: 0.0,
            client_info: client_info.into(),
            timestamp_created: now,
            timestamp_last_updated: now,
            count: 1,
        });
    }

    pub fn get(&self, count: usize) -> Vec<AclLogEntry> {
        let log = self.entries.read();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        log.iter()
            .rev()
            .take(count)
            .map(|e| {
                let mut e = e.clone();
                e.age_seconds = (now_ms.saturating_sub(e.timestamp_last_updated)) as f64 / 1000.0;
                e
            })
            .collect()
    }

    /// `acllog-max-len`.
    pub fn max_len(&self) -> usize {
        self.max_len.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// `CONFIG SET acllog-max-len`: taken at the next entry, as in Redis.
    pub fn set_max_len(&self, max_len: usize) {
        self.max_len
            .store(max_len, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn reset(&self) {
        self.entries.write().clear();
    }

    pub fn next_id(&self) -> u64 {
        self.next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }
}

impl Default for AclLog {
    fn default() -> Self {
        Self::new()
    }
}

pub type SharedAclLog = Arc<AclLog>;

thread_local! {
    static LOG_CONTEXT: std::cell::Cell<&'static str> = const { std::cell::Cell::new("toplevel") };
}

/// Until it is dropped, what this thread writes to the ACL log is in
/// `context` (`multi` inside a transaction, `lua` inside a script), as
/// Redis's entries are. Set around code that does not await.
pub fn log_context(context: &'static str) -> LogContext {
    LogContext(
        LOG_CONTEXT.with(|current| current.replace(context)),
        std::marker::PhantomData,
    )
}

/// See [`log_context`]: the context before, put back on drop. Not `Send`,
/// so that a task cannot hold it across an await on the tokio loop.
pub struct LogContext(&'static str, std::marker::PhantomData<*const ()>);

impl Drop for LogContext {
    fn drop(&mut self) {
        LOG_CONTEXT.with(|current| current.set(self.0));
    }
}

/// The client in an ACL log entry, as `CLIENT INFO` describes it (Redis
/// logs `catClientInfoString`); its address if it is not registered.
pub fn log_client_info(
    registry: &crate::client_registry::ClientRegistry,
    client_id: u64,
    address: &str,
) -> String {
    registry.get(client_id).map_or_else(
        || address.to_string(),
        |info| info.to_list_line().trim_end().to_string(),
    )
}

pub fn new_acl_log() -> SharedAclLog {
    Arc::new(AclLog::new())
}

// ── ACL file ──────────────────────────────────────────────────────────────────

use std::io::Write;

/// Read the users an ACL file defines.
///
/// Each `user <name> <rule>…` line defines its user from nothing: a line does
/// not add to a user of the same name that already exists in memory. `default`
/// is the one user that exists without a line; if the file has no line for it,
/// it is the default user `requirepass` describes.
///
/// The file is taken whole or not at all: any line that cannot be understood
/// is an error, reported with its line number, and no users are returned.
///
/// The file is bytes, as Redis's is: a key or channel pattern is written as
/// its own bytes ([`AclUser::to_file_line`]). How a line is read
/// ([`file_line`]):
///
/// - A line that is UTF-8 is trimmed and split at white space (Unicode's),
///   and its user name is the word after `user`, as written, whatever it
///   begins with. So every file an earlier KiviDB read loads to the same
///   users and rules.
/// - A rule word that begins with a quote (which no earlier KiviDB took for
///   a rule) is read as Redis reads a quoted word: `"~app:\xff*"`.
/// - A line that is not UTF-8 is split at ASCII white space, as Redis splits
///   one.
///
/// A pattern read from the file may hold a NUL, as one an earlier KiviDB
/// saved can; `ACL SETUSER` refuses one ([`apply_rule`]).
pub fn parse_acl_file(
    contents: impl AsRef<[u8]>,
    requirepass: &str,
) -> Result<AHashMap<String, AclUser>, String> {
    let mut users: AHashMap<String, AclUser> = AHashMap::new();
    let mut errors: Vec<String> = Vec::new();

    for (index, line) in contents.as_ref().split(|&b| b == b'\n').enumerate() {
        let number = index + 1;
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let (keyword, name, rules) = match file_line(line) {
            FileLine::Skip => continue,
            FileLine::Unbalanced => {
                errors.push(format!("line {number}: unbalanced quotes"));
                continue;
            }
            FileLine::Words(keyword, name, rules) => (keyword, name, rules),
        };
        if keyword != b"user" {
            errors.push(format!(
                "line {number}: a line should start with the 'user' keyword"
            ));
            continue;
        }
        let Some(name) = name else {
            errors.push(format!("line {number}: 'user' must be followed by a name"));
            continue;
        };
        let Ok(name) = std::str::from_utf8(name) else {
            errors.push(format!("line {number}: a user name must be UTF-8"));
            continue;
        };
        let tokens = rules.iter().map(Vec::as_slice);
        if users.contains_key(name) {
            errors.push(format!("line {number}: duplicate user '{name}'"));
            continue;
        }
        let rules = match merge_selector_args(tokens) {
            Ok(rules) => rules,
            Err(e) => {
                errors.push(format!("line {number}: {e}"));
                continue;
            }
        };
        let mut user = AclUser::new(name);
        let mut ok = true;
        for rule in &rules {
            if let Err(e) = apply_rule_from(&mut user, rule, RuleFrom::File) {
                errors.push(format!(
                    "line {number}: error in rule '{}': {e}",
                    String::from_utf8_lossy(rule)
                ));
                ok = false;
                break;
            }
        }
        if ok {
            users.insert(name.to_string(), user);
        }
    }

    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    users
        .entry("default".to_string())
        .or_insert_with(|| AclUser::default_user(requirepass));
    Ok(users)
}

/// Replace the user table with the users the ACL file at `path` defines.
///
/// All or nothing: if the file cannot be read, or any line of it is wrong,
/// the users in memory are left exactly as they were. Otherwise the file is
/// what the users now are — a password that is no longer in it no longer
/// works, a user that is no longer in it no longer exists. (This used to
/// apply each line on top of the user already in memory, so a changed
/// password was *added* and a removed user stayed.)
pub fn load_acl_file(path: &str, store: &AclStore, requirepass: &str) -> Result<(), String> {
    let contents = std::fs::read(path).map_err(|e| format!("opening '{path}': {e}"))?;
    let users = parse_acl_file(&contents, requirepass).map_err(|e| format!("{path}: {e}"))?;
    *store.write() = users;
    acl_changed();
    Ok(())
}

/// The users the config file's `user` lines define (`lines`, each a whole
/// `user <name> <rule>...` line, read as a line of an ACL file is read), in
/// place of those in `store`: all of them, or, on an error, none. `default`
/// is the user its line describes, or, without one, the one `requirepass`
/// describes: a `user default` line wins over `requirepass`, as in Redis.
pub fn load_config_users(
    lines: &[String],
    store: &AclStore,
    requirepass: &str,
) -> Result<(), String> {
    let users = parse_acl_file(lines.join("\n"), requirepass)
        .map_err(|e| format!("the config file's user lines: {e}"))?;
    *store.write() = users;
    acl_changed();
    Ok(())
}

/// The users as `CONFIG REWRITE` writes them into the config file, as Redis
/// 8.10 does when no `aclfile` is set: a `user` line each, `default` first,
/// then by name, the passwords as `#<sha256>`. The line is
/// [`AclUser::to_file_line`]'s; a word that would not read back as itself
/// (it begins with a quote, or holds a byte that is not printable ASCII) is
/// written in double quotes, with `\"`, `\\` and `\xHH`, as an ACL file's
/// quoted words are read ([`file_words`]). So the file stays one line per
/// user, and UTF-8.
///
/// The default user has a line only when it is not the user `requirepass`
/// (the value written beside these lines) gives by itself: a start from
/// the file makes that user from `requirepass` when no line names it, so
/// the line would add nothing, and a file without `user` lines is one
/// every version reads.
pub fn config_lines(store: &AclStore, requirepass: &str) -> Vec<String> {
    let map = store.read();
    let from_requirepass = AclUser::default_user(requirepass).to_file_line();
    let mut names: Vec<&String> = map.keys().collect();
    names.sort_by_key(|n| (n.as_str() != "default", n.as_str()));
    names
        .into_iter()
        .filter_map(|name| map.get(name))
        .filter(|user| user.name != "default" || user.to_file_line() != from_requirepass)
        .map(|user| {
            let line = user.to_file_line();
            let rest = &line[format!("user {} ", user.name).len()..];
            let mut out = format!("user {}", user.name);
            for word in rest.split(|&b| b == b' ').filter(|w| !w.is_empty()) {
                out.push(' ');
                out.push_str(&quote_word(word));
            }
            out
        })
        .collect()
}

/// `word` as a line of an ACL file reads it back ([`file_words`]).
fn quote_word(word: &[u8]) -> String {
    let plain = !word.is_empty()
        && !matches!(word[0], b'"' | b'\'')
        && word.iter().all(|&b| b.is_ascii_graphic());
    if plain {
        return String::from_utf8_lossy(word).into_owned();
    }
    let mut out = String::from("\"");
    for &b in word {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b' '..=b'~' => out.push(b as char),
            _ => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out.push('"');
    out
}

/// Save all users to the ACL file atomically (write to .tmp then rename).
pub fn save_acl_file(path: &str, store: &AclStore) -> std::io::Result<()> {
    let tmp = format!("{path}.tmp");
    let mut file = std::fs::File::create(&tmp)?;

    let map = store.read();
    // Write default user first, then others alphabetically
    let mut names: Vec<&String> = map.keys().collect();
    names.sort_by_key(|n| (n.as_str() != "default", n.as_str()));

    for name in names {
        if let Some(user) = map.get(name) {
            file.write_all(&user.to_file_line())?;
            file.write_all(b"\n")?;
        }
    }
    file.flush()?;
    drop(file);

    // Atomic rename — safe on POSIX, best-effort on Windows
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// A line of an ACL file, read: see [`parse_acl_file`].
enum FileLine<'a> {
    /// Blank, or a comment.
    Skip,
    /// A quoted word left open, or closed in the middle of a word.
    Unbalanced,
    /// The first word, the user name (as written), and the rules.
    Words(&'a [u8], Option<&'a [u8]>, Vec<Vec<u8>>),
}

/// A line, its first word, its user name and the words after it.
type LineWords<'a> = (&'a [u8], &'a [u8], Option<&'a [u8]>, Vec<&'a [u8]>);

fn file_line(line: &[u8]) -> FileLine<'_> {
    let quoted = |word: &[u8]| matches!(word.first(), Some(b'"' | b'\''));
    let (line, keyword, name, rest): LineWords<'_> = match std::str::from_utf8(line) {
        // As every earlier KiviDB read it: `trim`, `split_whitespace`.
        Ok(text) => {
            let text = text.trim();
            if text.is_empty() || text.starts_with('#') {
                return FileLine::Skip;
            }
            let mut words = text.split_whitespace().map(str::as_bytes);
            let keyword = words.next().unwrap_or_default();
            let name = words.next();
            (text.as_bytes(), keyword, name, words.collect())
        }
        Err(_) => {
            let line = line.trim_ascii();
            if line.is_empty() || line.starts_with(b"#") {
                return FileLine::Skip;
            }
            let mut words = line
                .split(u8::is_ascii_whitespace)
                .filter(|w| !w.is_empty());
            let keyword = words.next().unwrap_or_default();
            let name = words.next();
            (line, keyword, name, words.collect())
        }
    };
    let utf8 = std::str::from_utf8(line).is_ok();
    // The rules as words of their own, unless one begins with a quote (or
    // the line is not UTF-8): then what follows the name is read as Redis
    // reads it. No earlier KiviDB read a rule that began with a quote, nor
    // a line that is not UTF-8.
    if utf8 && !rest.iter().any(|w| quoted(w)) {
        return FileLine::Words(keyword, name, rest.iter().map(|w| w.to_vec()).collect());
    }
    let Some(name) = name else {
        return FileLine::Words(keyword, None, Vec::new());
    };
    // Where the name ends, as a slice of `line`.
    let after = name.as_ptr() as usize - line.as_ptr() as usize + name.len();
    match file_words(&line[after..]) {
        Some(rules) => FileLine::Words(keyword, Some(name), rules),
        None => FileLine::Unbalanced,
    }
}

/// The words of what follows a user name in a line of an ACL file: apart at
/// ASCII white space; a word that begins with `"` or `'` is read as Redis
/// reads a quoted one (`sdssplitargs`: `\xHH`, `\n` and the like in double
/// quotes, only `\'` in single ones), and must end at its closing quote.
/// `None` for a quote left open.
fn file_words(line: &[u8]) -> Option<Vec<Vec<u8>>> {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut words = Vec::new();
    let mut i = 0;
    loop {
        while i < line.len() && line[i].is_ascii_whitespace() {
            i += 1;
        }
        let Some(&first) = line.get(i) else {
            return Some(words);
        };
        let mut word = Vec::new();
        if first != b'"' && first != b'\'' {
            while i < line.len() && !line[i].is_ascii_whitespace() {
                word.push(line[i]);
                i += 1;
            }
            words.push(word);
            continue;
        }
        i += 1;
        loop {
            let at = *line.get(i)?;
            match (first, at) {
                (b'"', b'\\') if line.get(i + 1) == Some(&b'x') => {
                    match (
                        line.get(i + 2).copied().and_then(hex),
                        line.get(i + 3).copied().and_then(hex),
                    ) {
                        (Some(high), Some(low)) => {
                            word.push(high * 16 + low);
                            i += 3;
                        }
                        _ => {
                            word.push(b'x');
                            i += 1;
                        }
                    }
                }
                (b'"', b'\\') if i + 1 < line.len() => {
                    i += 1;
                    word.push(match line[i] {
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        b'b' => 0x08,
                        b'a' => 0x07,
                        other => other,
                    });
                }
                (b'\'', b'\\') if line.get(i + 1) == Some(&b'\'') => {
                    i += 1;
                    word.push(b'\'');
                }
                (quote, byte) if byte == quote => {
                    // The closing quote ends the word.
                    if line
                        .get(i + 1)
                        .is_some_and(|next| !next.is_ascii_whitespace())
                    {
                        return None;
                    }
                    i += 1;
                    break;
                }
                (_, byte) => word.push(byte),
            }
            i += 1;
        }
        words.push(word);
    }
}

// ── Rules ─────────────────────────────────────────────────────────────────────

/// Join the pieces of a selector back together. A selector may arrive as one
/// argument, `(~k +get)`, or — typed without quotes, or read from a file
/// split on spaces — as several: `(~k`, `+get)`.
pub fn merge_selector_args<'a>(
    args: impl Iterator<Item = &'a [u8]>,
) -> Result<Vec<Vec<u8>>, String> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut open: Option<Vec<u8>> = None;
    for arg in args {
        match open.as_mut() {
            Some(selector) => {
                selector.push(b' ');
                selector.extend_from_slice(arg);
                if arg.ends_with(b")") {
                    out.push(open.take().unwrap_or_default());
                }
            }
            None if arg.starts_with(b"(") && !arg.ends_with(b")") => open = Some(arg.to_vec()),
            None => out.push(arg.to_vec()),
        }
    }
    match open {
        Some(_) => Err("Unmatched parenthesis in acl selector starting at '('.".to_string()),
        None => Ok(out),
    }
}

const SYNTAX_ERROR: &str = "Syntax error";
const PATTERN_AFTER_ALL: &str = "Adding a pattern after the * pattern (or the 'allkeys' flag) is \
     not valid and does not have any effect. Try 'resetkeys' to start with an empty list of \
     patterns";
const CHANNEL_AFTER_ALL: &str = "Adding a pattern after the * pattern (or the 'allchannels' flag) \
     is not valid and does not have any effect. Try 'resetchannels' to start with an empty list \
     of channels";

/// The rules that keys, channels and commands share between a user and a
/// selector. `Ok(false)` means the rule is not one of them.
fn apply_permission_rule(
    commands: &mut String,
    keys: &mut Vec<KeyPattern>,
    channels: &mut Vec<Vec<u8>>,
    rule: &[u8],
    from: RuleFrom,
) -> Result<bool, String> {
    let add_key = |keys: &mut Vec<KeyPattern>, pattern: KeyPattern| -> Result<(), String> {
        // An empty pattern is one, as in Redis: it matches the empty key.
        if has_spaces(&pattern.pattern, from) {
            return Err(SYNTAX_ERROR.to_string());
        }
        if pattern.is_all() && !pattern.made_of_two {
            // `~*` replaces whatever was there.
            keys.clear();
            keys.push(pattern);
            return Ok(());
        }
        // After an explicit `~*` only: one made of `%R~*` and `%W~*` takes
        // more patterns, the same two again included.
        if keys.iter().any(|k| k.is_all() && !k.made_of_two) {
            return Err(PATTERN_AFTER_ALL.to_string());
        }
        // One pattern is one entry, whatever the rules it came in: `%R~a`
        // and `%W~a` make `~a`, as in Redis, whose commands that both read
        // and write a key ask one pattern for both. `%R~*` and `%W~*` make
        // `~*`, every key.
        match keys.iter_mut().find(|k| k.pattern == pattern.pattern) {
            Some(held) => {
                let whole = |k: &KeyPattern| k.read && k.write && !k.made_of_two;
                let one = whole(held) || whole(&pattern);
                held.read |= pattern.read;
                held.write |= pattern.write;
                held.made_of_two = held.read && held.write && !one;
            }
            None => keys.push(pattern),
        }
        Ok(())
    };

    match rule {
        b"allkeys" | b"~*" => add_key(keys, KeyPattern::read_write("*"))?,
        b"resetkeys" => keys.clear(),
        b"allchannels" | b"&*" => {
            channels.clear();
            channels.push(b"*".to_vec());
        }
        b"resetchannels" => channels.clear(),
        b"allcommands" | b"+@all" => *commands = "+@all".into(),
        b"nocommands" | b"-@all" => *commands = "-@all".into(),
        // Sugar for a read-only user: block every data-mutating command
        // (see the `write` ACL category / `replication::is_write_command`).
        // Does not itself restrict admin/server commands (CONFIG, SHUTDOWN,
        // ...) — combine with explicit `-cmd` rules for full lockdown.
        b"readonly" => push_command_rule(commands, "-@write"),
        [b'~', pattern @ ..] => add_key(keys, KeyPattern::read_write(pattern))?,
        [b'%', rest @ ..] => {
            let Some(at) = rest.iter().position(|&b| b == b'~') else {
                return Err(SYNTAX_ERROR.to_string());
            };
            let (flags, pattern) = (&rest[..at], &rest[at + 1..]);
            let (mut read, mut write) = (false, false);
            for flag in flags {
                match flag {
                    b'R' | b'r' => read = true,
                    b'W' | b'w' => write = true,
                    _ => return Err(SYNTAX_ERROR.to_string()),
                }
            }
            if !read && !write {
                return Err(SYNTAX_ERROR.to_string());
            }
            add_key(
                keys,
                KeyPattern {
                    pattern: pattern.to_vec(),
                    read,
                    write,
                    made_of_two: false,
                },
            )?;
        }
        [b'&', pattern @ ..] => {
            if has_spaces(pattern, from) {
                return Err(SYNTAX_ERROR.to_string());
            }
            if all_channels(channels) {
                return Err(CHANNEL_AFTER_ALL.to_string());
            }
            if !channels.iter().any(|c| c == pattern) {
                channels.push(pattern.to_vec());
            }
        }
        [b'+' | b'-', ..] => {
            // Command rules are text: a command's name is.
            let r = std::str::from_utf8(rule).map_err(|_| UNKNOWN_COMMAND.to_string())?;
            check_command_rule(r)?;
            push_command_rule(commands, r);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Where a rule comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleFrom {
    /// `ACL SETUSER`.
    Command,
    /// A word of the ACL file.
    File,
}

/// Whether a pattern has white space in it (Unicode's, which a line of the
/// ACL file is split at), or, given to `ACL SETUSER`, a NUL: Redis refuses
/// both there (`ACLStringHasSpaces`), and with them a pattern is written to
/// the file as it is and reads back the same. One with a NUL read from the
/// file is taken: an earlier KiviDB saved one so.
fn has_spaces(pattern: &[u8], from: RuleFrom) -> bool {
    (from == RuleFrom::Command && pattern.contains(&0))
        || pattern
            .utf8_chunks()
            .any(|chunk| chunk.valid().chars().any(char::is_whitespace))
}

/// Append a `+…` / `-…` rule, unless it could not change anything.
fn push_command_rule(commands: &mut String, rule: &str) {
    if !(commands == "+@all" && rule.starts_with('+')
        || commands == "-@all" && rule.starts_with('-'))
    {
        commands.push(' ');
        commands.push_str(rule);
    }
}

/// A `+…` / `-…` rule must name a category, a command or a subcommand that
/// exists. One that does not used to be stored and never match — so a typo in
/// `-@dangerous` granted what it was written to deny.
const UNKNOWN_COMMAND: &str = "Unknown command or category name in ACL";

fn check_command_rule(rule: &str) -> Result<(), String> {
    const UNKNOWN: &str = UNKNOWN_COMMAND;
    let name = &rule[1..];
    if let Some(category) = name.strip_prefix('@') {
        let category = category.to_ascii_lowercase();
        return if category == "all"
            || crate::commands::server::acl_cat_commands_opt(&category).is_some()
        {
            Ok(())
        } else {
            Err(UNKNOWN.to_string())
        };
    }
    let mut parts = name.split('|');
    let command = parts.next().unwrap_or_default().to_ascii_uppercase();
    if command.is_empty() || !crate::commands::server::is_registered_command(&command) {
        return Err(UNKNOWN.to_string());
    }
    match (parts.next(), parts.next()) {
        (None, _) => Ok(()),
        (Some(sub), None) if !sub.is_empty() => {
            if CONTAINER_COMMANDS.contains(&command.as_str()) {
                Ok(())
            } else {
                // `+select|0`: allowing a command for one first argument only.
                Err("Allowing first-arg of a subcommand is not supported".to_string())
            }
        }
        _ => Err(SYNTAX_ERROR.to_string()),
    }
}

/// The hash of a `#` or `!` rule, if it is one: 64 lower-case hex digits.
fn check_password_hash(hash: &[u8]) -> Result<&str, String> {
    if hash.len() == 64
        && hash
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        // ASCII, so text.
        Ok(std::str::from_utf8(hash).unwrap_or_default())
    } else {
        Err(
            "The password hash must be exactly 64 characters and contain only lowercase \
             hexadecimal characters"
                .to_string(),
        )
    }
}

/// Parse the inside of `(…)` into a selector.
fn parse_selector(rule: &[u8], from: RuleFrom) -> Result<Selector, String> {
    let inner = rule
        .strip_prefix(b"(")
        .and_then(|r| r.strip_suffix(b")"))
        .ok_or_else(|| SYNTAX_ERROR.to_string())?;
    let mut selector = Selector::default();
    for part in inner
        .split(u8::is_ascii_whitespace)
        .filter(|part| !part.is_empty())
    {
        let known = apply_permission_rule(
            &mut selector.commands,
            &mut selector.keys,
            &mut selector.channels,
            part,
            from,
        )?;
        if !known {
            return Err(SYNTAX_ERROR.to_string());
        }
    }
    Ok(selector)
}

/// Apply a single rule token to a user — shared between SETUSER and the ACL
/// file, so both read rules the same way.
///
/// `Err` is the reason the rule was refused, in Redis's words. A rule that is
/// not understood is an error: it used to be skipped, which turned a
/// misspelt restriction into no restriction.
///
/// A rule is bytes, as an argument of `ACL SETUSER` or a word of the ACL
/// file is: a password (`>`, `<`) and a key or channel pattern (`~`, `%R~`,
/// `&`) are any bytes; the other rules are words of text.
pub fn apply_rule(user: &mut AclUser, rule: impl AsRef<[u8]>) -> Result<(), String> {
    apply_rule_from(user, rule.as_ref(), RuleFrom::Command)
}

/// [`apply_rule`] of a rule from `from`.
fn apply_rule_from(user: &mut AclUser, rule: &[u8], from: RuleFrom) -> Result<(), String> {
    match rule {
        b"on" => user.enabled = true,
        b"off" => user.enabled = false,
        b"nopass" => {
            user.nopass = true;
            user.passwords.clear();
        }
        b"resetpass" => {
            user.nopass = false;
            user.passwords.clear();
        }
        b"reset" => {
            let name = std::mem::take(&mut user.name);
            *user = AclUser::new(&name);
        }
        b"clearselectors" => user.selectors.clear(),
        // Accepted for compatibility with Redis-written files: payloads are
        // always checked.
        b"sanitize-payload" | b"skip-sanitize-payload" => {}
        [b'(', ..] => user.selectors.push(parse_selector(rule, from)?),
        [b'>', password @ ..] => {
            let hash = sha256_hex(password);
            if !user.passwords.contains(&hash) {
                user.passwords.push(hash);
            }
            user.nopass = false;
        }
        [b'<', password @ ..] => {
            let hash = sha256_hex(password);
            remove_password(user, &hash)?;
        }
        [b'#', hash @ ..] => {
            let hash = check_password_hash(hash)?;
            if !user.passwords.iter().any(|h| h == hash) {
                user.passwords.push(hash.to_string());
            }
            user.nopass = false;
        }
        [b'!', hash @ ..] => {
            let hash = check_password_hash(hash)?;
            remove_password(user, hash)?;
        }
        r => {
            let known = apply_permission_rule(
                &mut user.commands,
                &mut user.keys,
                &mut user.channels,
                r,
                from,
            )?;
            if !known {
                return Err(SYNTAX_ERROR.to_string());
            }
        }
    }
    Ok(())
}

fn remove_password(user: &mut AclUser, hash: &str) -> Result<(), String> {
    let before = user.passwords.len();
    user.passwords.retain(|h| h != hash);
    if user.passwords.len() == before {
        return Err(
            "The password you are trying to remove from the user does not exist".to_string(),
        );
    }
    Ok(())
}

// ── Permission checks ─────────────────────────────────────────────────────────

/// Commands whose subcommands can be granted and denied one at a time, as
/// `+config|get` or by a category that lists `CLUSTER|RESET`.
const CONTAINER_COMMANDS: &[&str] = &[
    "ACL", "BACKUP", "BLESS", "CLIENT", "CLUSTER", "COMMAND", "CONFIG", "FUNCTION", "HIMPORT",
    "HOTKEYS", "LATENCY", "MEMORY", "MODULE", "OBJECT", "PUBSUB", "SCRIPT", "SLOWLOG", "XGROUP",
    "XINFO",
];

/// Whether `name` (upper case) is a command with subcommands.
///
/// Asked of every command that runs, for its statistics: a `match` the
/// compiler turns into a switch on the length, not a walk down the list
/// comparing strings. `CONTAINER_COMMANDS` is the same list, and a test
/// keeps the two the same.
#[inline]
pub fn has_subcommands(name: &str) -> bool {
    matches!(
        name,
        "ACL"
            | "BACKUP"
            | "BLESS"
            | "CLIENT"
            | "CLUSTER"
            | "COMMAND"
            | "CONFIG"
            | "FUNCTION"
            | "HIMPORT"
            | "HOTKEYS"
            | "LATENCY"
            | "MEMORY"
            | "MODULE"
            | "OBJECT"
            | "PUBSUB"
            | "SCRIPT"
            | "SLOWLOG"
            | "XGROUP"
            | "XINFO"
    )
}

#[cfg(test)]
mod has_subcommands_tests {
    use super::{CONTAINER_COMMANDS, has_subcommands};

    #[test]
    fn the_match_and_the_list_agree() {
        for name in CONTAINER_COMMANDS {
            assert!(has_subcommands(name), "{name} is in the list");
        }
        for name in ["GET", "SET", "ACLX", "XINF", "", "CONFI"] {
            assert_eq!(has_subcommands(name), CONTAINER_COMMANDS.contains(&name));
        }
    }
}

/// The name to check a command's permission under: `CLUSTER|RESET` for a
/// command with subcommands, the plain name for the rest. `name` is the
/// upper-cased command name and `first_arg` the argument that follows it.
pub fn acl_command_name<'a>(name: &'a str, first_arg: Option<&[u8]>) -> std::borrow::Cow<'a, str> {
    match first_arg {
        Some(sub) if CONTAINER_COMMANDS.contains(&name) => {
            let sub = String::from_utf8_lossy(sub).to_ascii_uppercase();
            std::borrow::Cow::Owned(format!("{name}|{sub}"))
        }
        _ => std::borrow::Cow::Borrowed(name),
    }
}

/// Whether a list of command rules permits `cmd_name`. The rules are applied
/// left to right, starting from "nothing allowed":
///   "+@all"       → grant all
///   "-@all"       → deny all
///   "+@string"    → grant all string commands
///   "-@string"    → deny all string commands
///   "+get"        → grant GET specifically
///   "-set"        → deny SET specifically
fn rules_allow(commands: &str, cmd_name: &str, acl_cat: fn(&str) -> Vec<&'static str>) -> bool {
    let cmd_lower = cmd_name.to_lowercase();
    // The command itself, for a `command|subcommand` name.
    let base = cmd_lower.split('|').next().unwrap_or(&cmd_lower);
    let names = |c: &str| c.eq_ignore_ascii_case(&cmd_lower) || c.eq_ignore_ascii_case(base);
    // Start from deny-all, apply rules left to right
    let mut allowed = false;

    for rule in commands.split_whitespace() {
        if rule == "+@all" || rule == "allcommands" {
            allowed = true;
        } else if rule == "-@all" || rule == "nocommands" {
            allowed = false;
        } else if let Some(cat) = rule.strip_prefix("+@") {
            if acl_cat(&cat.to_ascii_lowercase()).iter().any(|c| names(c)) {
                allowed = true;
            }
        } else if let Some(cat) = rule.strip_prefix("-@") {
            if acl_cat(&cat.to_ascii_lowercase()).iter().any(|c| names(c)) {
                allowed = false;
            }
        } else if let Some(c) = rule.strip_prefix('+') {
            if names(c) {
                allowed = true;
            }
        } else if let Some(c) = rule.strip_prefix('-')
            && names(c)
        {
            allowed = false;
        }
    }

    allowed
}

/// Whether one of `patterns` lets `key` be used in the way asked.
fn key_matches(patterns: &[KeyPattern], key: &[u8], read: bool, write: bool) -> bool {
    patterns.iter().any(|p| {
        (!read || p.read)
            && (!write || p.write)
            && (p.pattern == b"*" || crate::commands::helpers::glob_match_bytes(&p.pattern, key))
    })
}

/// Whether a user may read `key`, through its own patterns or a selector's.
/// For commands that go looking for keys themselves (`TS.QUERYLABELS`).
pub fn may_read_key(user: &AclUser, key: &[u8]) -> bool {
    user.enabled
        && (key_matches(&user.keys, key, true, false)
            || user
                .selectors
                .iter()
                .any(|s| key_matches(&s.keys, key, true, false)))
}

/// Why a command was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denied {
    /// The command itself (named as it should be reported: `config|set`).
    Command(String),
    /// A key, its bytes.
    Key(Vec<u8>),
    /// A channel, its bytes.
    Channel(Vec<u8>),
}

impl Denied {
    /// The `reason` an ACL log entry gives for it.
    pub fn reason(&self) -> &'static str {
        match self {
            Denied::Command(_) => "command",
            Denied::Key(_) => "key",
            Denied::Channel(_) => "channel",
        }
    }

    /// The command, key or channel that was refused: what an ACL log entry
    /// names, as Redis names it, its bytes.
    pub fn object(&self) -> &[u8] {
        match self {
            Denied::Command(s) => s.as_bytes(),
            Denied::Key(s) | Denied::Channel(s) => s,
        }
    }

    /// The error a client is sent, without the leading `-`.
    pub fn message(&self, username: &str) -> String {
        match self {
            Denied::Command(command) => {
                format!("NOPERM User {username} has no permissions to run the '{command}' command")
            }
            Denied::Key(key) => format!(
                "NOPERM User {username} has no permissions to access the '{}' key",
                String::from_utf8_lossy(key)
            ),
            Denied::Channel(channel) => format!(
                "NOPERM User {username} has no permissions to access the '{}' channel",
                String::from_utf8_lossy(channel)
            ),
        }
    }
}

/// Write commands that put data into a key without giving any of it back:
/// a `%W~` pattern is enough for them. Every other write command also reads
/// what it writes (`INCR` answers with the value, `LPOP` with the element),
/// and needs `%R~` as well.
const WRITE_ONLY_COMMANDS: &[&str] = &[
    "APPEND",
    "DEL",
    "EXPIRE",
    "EXPIREAT",
    "GEOADD",
    "HDEL",
    "HMSET",
    "HSET",
    "HSETNX",
    "JSON.DEL",
    "JSON.SET",
    "LINSERT",
    "LPUSH",
    "LPUSHX",
    "LREM",
    "LSET",
    "LTRIM",
    "MSET",
    "MSETEX",
    "MSETNX",
    "PERSIST",
    "PEXPIRE",
    "PEXPIREAT",
    "PFADD",
    "PSETEX",
    "RESTORE",
    "RPUSH",
    "RPUSHX",
    "SADD",
    "SETEX",
    "SETNX",
    "SETRANGE",
    "SREM",
    "TS.ADD",
    "TS.CREATE",
    "TS.MADD",
    "UNLINK",
    "XACK",
    "XADD",
    "XDEL",
    "XTRIM",
    "ZADD",
    "ZREM",
    "ZREMRANGEBYLEX",
    "ZREMRANGEBYRANK",
    "ZREMRANGEBYSCORE",
];

/// Commands whose first key is written and whose other keys are only read.
const DESTINATION_FIRST: &[&str] = &[
    "BITOP",
    "CMS.MERGE",
    "GEOSEARCHSTORE",
    "SDIFFSTORE",
    "SINTERSTORE",
    "SUNIONSTORE",
    "TDIGEST.MERGE",
    "ZDIFFSTORE",
    "ZINTERSTORE",
    "ZRANGESTORE",
    "ZUNIONSTORE",
];

/// Commands that take from their first key and put into their second.
const SOURCE_THEN_DESTINATION: &[&str] = &[
    "BLMOVE",
    "BLMOVEM",
    "BRPOPLPUSH",
    "BZMOVE",
    "LMOVE",
    "LMOVEM",
    "RENAME",
    "RENAMENX",
    "RPOPLPUSH",
    "SMOVE",
    "ZMOVE",
    "ZMOVEMEMBER",
];

/// What a command does to its `nth` key: (reads it, writes it).
fn key_access(name: &str, cmd: &[&[u8]], nth: usize) -> (bool, bool) {
    // Commands that write only with some arguments are not in
    // `is_write_command`, so they would be taken for pure reads below and the
    // key they write would pass a read-only (`%R~`) permission. GEORADIUS /
    // GEORADIUSBYMEMBER read their source key and write the destination of a
    // STORE / STOREDIST; MIGRATE reads a key and removes it from this node.
    match name {
        "GEORADIUS" | "GEORADIUSBYMEMBER" => {
            return if nth == 0 {
                (true, false)
            } else {
                (false, true)
            };
        }
        "MIGRATE" => return (true, true),
        // Neither reads nor writes the value, as Redis's key specs say
        // (`RW` and `RO` with no `access`, `update`, `insert` or
        // `delete`): any of the user's key patterns lets the key be named.
        "BLESS" => return (false, false),
        _ => {}
    }
    if !crate::replication::is_write_command(name) {
        return (true, false);
    }
    if name == "SET" {
        // `SET key value GET` answers with the old value.
        let returns_old = cmd.iter().skip(3).any(|a| a.eq_ignore_ascii_case(b"GET"));
        return (returns_old, true);
    }
    // `SORT key ... STORE destination`, like `COPY`, reads the key and only
    // writes the destination (Redis: `RO access`, `OW update`).
    if name == "COPY" || name == "SORT" {
        return if nth == 0 {
            (true, false)
        } else {
            (false, true)
        };
    }
    if WRITE_ONLY_COMMANDS.contains(&name) {
        return (false, true);
    }
    if DESTINATION_FIRST.contains(&name) {
        return if nth == 0 {
            (false, true)
        } else {
            (true, false)
        };
    }
    if SOURCE_THEN_DESTINATION.contains(&name) && nth > 0 {
        return (false, true);
    }
    (true, true)
}

/// Commands that name channels, and how: (first channel argument, the
/// arguments are patterns).
fn channel_arguments(name: &str) -> Option<(std::ops::RangeFrom<usize>, bool, bool)> {
    // (arguments, only the first is a channel, they are patterns)
    match name {
        "PUBLISH" | "SPUBLISH" => Some((1.., true, false)),
        "SUBSCRIBE" | "SSUBSCRIBE" => Some((1.., false, false)),
        "PSUBSCRIBE" => Some((1.., false, true)),
        _ => None,
    }
}

/// One set of permissions — the user's own, or a selector's — against one
/// command.
fn permissions_allow(
    commands: &str,
    keys: &[KeyPattern],
    channels: &[Vec<u8>],
    name: &str,
    cmd: &[&[u8]],
) -> Result<(), Denied> {
    let acl_name = acl_command_name(name, cmd.get(1).copied());
    if !rules_allow(
        commands,
        &acl_name,
        crate::commands::server::acl_cat_commands_pub,
    ) {
        return Err(Denied::Command(acl_name.to_lowercase()));
    }

    if let Some((args, first_only, patterns)) = channel_arguments(name) {
        if !all_channels(channels) {
            let take = if first_only { 1 } else { usize::MAX };
            for arg in cmd.iter().skip(args.start).take(take) {
                // As the bytes they are: two channels that are not text are
                // not one U+FFFD.
                let channel: &[u8] = arg;
                let allowed = if patterns {
                    // A pattern subscription is allowed only for a pattern
                    // the user was given, letter for letter.
                    channels.iter().any(|c| c == channel)
                } else {
                    channels
                        .iter()
                        .any(|c| crate::commands::helpers::glob_match_bytes(c, channel))
                };
                if !allowed {
                    return Err(Denied::Channel(channel.to_vec()));
                }
            }
        }
        // The channel of SPUBLISH / SSUBSCRIBE is listed as a key for cluster
        // routing; it is a channel, and was checked as one.
        return Ok(());
    }

    if !all_keys(keys) {
        for (nth, pos) in crate::keyspec::key_positions(name, cmd).iter().enumerate() {
            let key = cmd[pos];
            let (read, write) = key_access(name, cmd, nth);
            if !key_matches(keys, key, read, write) {
                return Err(Denied::Key(key.to_vec()));
            }
        }
    }
    Ok(())
}

/// Whether `user` may run this command: the command, every key it names, and
/// every channel it names, under the user's own rules or under any one of its
/// selectors.
///
/// `name` is the upper-cased command name and `cmd` the whole command, name
/// included. The reason returned is the one the user's own rules give.
pub fn check_permission<A: AsRef<[u8]>>(
    user: &AclUser,
    name: &str,
    cmd: &[A],
) -> Result<(), Denied> {
    // `AUTH` and `HELLO` are how a connection becomes somebody: they are
    // not subject to what the user it is now may run, as in Redis (its
    // `CMD_NO_AUTH` commands). Checked, `HELLO 3 AUTH user pass` was refused
    // for a default user of `-@all +auth` before the `AUTH` in it was ever
    // looked at, and the clients that open with it could not connect.
    if matches!(name, "AUTH" | "HELLO") {
        return Ok(());
    }
    let cmd: Vec<&[u8]> = cmd.iter().map(AsRef::as_ref).collect();
    if !user.enabled {
        return Err(Denied::Command(
            acl_command_name(name, cmd.get(1).copied()).to_lowercase(),
        ));
    }
    let own = permissions_allow(&user.commands, &user.keys, &user.channels, name, &cmd);
    if own.is_ok() {
        return own;
    }
    for selector in &user.selectors {
        if permissions_allow(
            &selector.commands,
            &selector.keys,
            &selector.channels,
            name,
            &cmd,
        )
        .is_ok()
        {
            return Ok(());
        }
    }
    own
}

/// Updates the `RESTRICTED_KEY_CLIENTS`/`RESTRICTED_CMD_CLIENTS` counters and
/// the paired connection-local flags after a connection authenticates or
/// re-authenticates as `user`. Both server loops call this from every place
/// that can change `authenticated_user` (plain `AUTH` and `HELLO ... AUTH`),
/// so the counters — and therefore enforcement in `execute_command` — never
/// fall out of sync with who's actually connected.
pub fn track_restriction_counters(
    user: &AclUser,
    key_restricted: &mut bool,
    cmd_restricted: &mut bool,
) {
    use std::sync::atomic::Ordering::Relaxed;

    // A user with no key patterns at all may use no keys: that is the most
    // restricted a user can be, and it used to be counted as unrestricted.
    let new_key_restricted = !user.all_keys();
    if *key_restricted && !new_key_restricted {
        RESTRICTED_KEY_CLIENTS.fetch_sub(1, Relaxed);
    } else if !*key_restricted && new_key_restricted {
        RESTRICTED_KEY_CLIENTS.fetch_add(1, Relaxed);
    }
    *key_restricted = new_key_restricted;

    let new_cmd_restricted = user.commands != "+@all" || !user.all_channels() || !user.enabled;
    if *cmd_restricted != new_cmd_restricted {
        count_cmd_restricted(new_cmd_restricted);
    }
    *cmd_restricted = new_cmd_restricted;
}

/// Whether a connection's user is held to some keys, and to some commands or
/// channels, each counted in `RESTRICTED_KEY_CLIENTS` or
/// [`RESTRICTED_CMD_CLIENTS`] while it is. However the connection ends, it is
/// counted no more once this is dropped.
#[derive(Default)]
pub struct Restricted {
    pub key: bool,
    pub cmd: bool,
}

impl Drop for Restricted {
    fn drop(&mut self) {
        clear_restriction_counters(&mut self.key, &mut self.cmd);
    }
}

/// A connection stops being any user at all (`RESET` on a server whose
/// default user needs a password): give back whatever it held in the
/// restricted-client counters.
pub fn clear_restriction_counters(key_restricted: &mut bool, cmd_restricted: &mut bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if std::mem::take(key_restricted) {
        RESTRICTED_KEY_CLIENTS.fetch_sub(1, Relaxed);
    }
    if std::mem::take(cmd_restricted) {
        count_cmd_restricted(false);
    }
}

#[cfg(test)]
mod tests {
    /// `config_lines` writes each user as one line that reads back to the
    /// same user, patterns that need quoting included.
    #[test]
    fn config_lines_read_back_to_the_same_users() {
        let store = super::new_acl_store("");
        {
            let mut map = store.write();
            let mut user = super::AclUser::new("q");
            for rule in [
                &b"on"[..],
                b">a b",
                b"~\"q*",
                b"~'s*",
                b"%R~\xff\x01*",
                b"~\xc3\xa9*",
                b"&#c",
                b"+get",
                b"(~sel:* +set)",
            ] {
                super::apply_rule(&mut user, rule).unwrap();
            }
            map.insert("q".into(), user);
        }
        // The default user as `requirepass` gives it has no line.
        let lines = super::config_lines(&store, "");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("user q "), "{lines:?}");
        let lines = super::config_lines(&store, "another");
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("user default "), "{lines:?}");
        assert!(lines.iter().all(|l| !l.contains(['\n', '\r'])), "{lines:?}");
        let read = super::parse_acl_file(lines.join("\n"), "").unwrap();
        let map = store.read();
        for (name, user) in map.iter() {
            assert_eq!(read[name].to_acl_line(), user.to_acl_line(), "{lines:?}");
        }
    }
    /// An entry as `AclLog::push` is given one, at `ms`.
    fn event(object: &str, client: &str, ms: u64) -> super::AclLogEntry {
        super::AclLogEntry {
            id: 0,
            reason: "command".into(),
            context: "toplevel".into(),
            object: object.into(),
            username: "u".into(),
            age_seconds: 0.0,
            client_info: client.into(),
            timestamp_created: ms,
            timestamp_last_updated: ms,
            count: 1,
        }
    }

    /// As Redis's `addACLLogEntry`: an event like one of the ten newest
    /// entries, within 60 s of its last update, is counted in it.
    #[test]
    fn the_acl_log_merges_as_redis() {
        let log = super::AclLog::new();
        log.push(event("a", "c1", 1_000));
        log.push(event("b", "c1", 2_000));
        // Like the older one: counted in it, which becomes the newest, keeps
        // its id and creation, and takes the new client and time.
        log.push(event("a", "c2", 3_000));
        let entries = log.get(usize::MAX);
        assert_eq!(entries.len(), 2);
        let a = &entries[0];
        assert_eq!((&a.object[..], a.count, a.id), (&b"a"[..], 2, 0));
        assert_eq!(a.timestamp_created, 1_000);
        assert_eq!(a.timestamp_last_updated, 3_000);
        assert_eq!(a.client_info, "c2");
        assert_eq!((&entries[1].object[..], entries[1].id), (&b"b"[..], 1));

        // More than 60 s after its last update: a new entry.
        log.push(event("a", "c3", 3_000 + 60_001));
        let entries = log.get(usize::MAX);
        assert_eq!(entries.len(), 3);
        assert_eq!((entries[0].count, entries[0].id), (1, 2));
        // Exactly 60 s: the same one.
        log.push(event("a", "c4", 3_000 + 60_001 + 60_000));
        assert_eq!(log.get(1)[0].count, 2);

        // Only the ten newest are looked at.
        let log = super::AclLog::new();
        log.push(event("old", "c", 0));
        for i in 0..10 {
            log.push(event(&format!("o{i}"), "c", 0));
        }
        log.push(event("old", "c", 0));
        let entries = log.get(usize::MAX);
        assert_eq!(entries.len(), 12);
        assert!(entries.iter().all(|e| e.count == 1));
        // Nine back, it is found.
        log.push(event("o2", "c", 0));
        let entries = log.get(usize::MAX);
        assert_eq!(entries.len(), 12);
        assert_eq!((&entries[0].object[..], entries[0].count), (&b"o2"[..], 2));
    }

    /// `acllog-max-len`: the oldest go; 0 keeps nothing.
    #[test]
    fn the_acl_log_keeps_acllog_max_len_entries() {
        let log = super::AclLog::new();
        log.set_max_len(2);
        for object in ["a", "b", "c"] {
            log.push(event(object, "c", 0));
        }
        let objects: Vec<Vec<u8>> = log.get(usize::MAX).into_iter().map(|e| e.object).collect();
        assert_eq!(objects, [b"c", b"b"]);
        log.set_max_len(0);
        log.push(event("d", "c", 0));
        assert!(log.get(usize::MAX).is_empty());
    }

    use super::*;

    fn user(rules: &[&str]) -> AclUser {
        let mut user = AclUser::new("u");
        for rule in rules {
            apply_rule(&mut user, rule).unwrap_or_else(|e| panic!("{rule}: {e}"));
        }
        user
    }

    fn check(user: &AclUser, cmd: &[&str]) -> Result<(), Denied> {
        check_permission(user, &cmd[0].to_ascii_uppercase(), cmd)
    }

    #[test]
    fn a_user_holds_every_key_pattern_it_is_given() {
        let u = user(&["on", "nopass", "~app:*", "~session:*", "+@all"]);
        assert_eq!(u.keys_string(), b"~app:* ~session:*");
        assert!(check(&u, &["SET", "app:x", "1"]).is_ok());
        assert!(check(&u, &["SET", "session:x", "1"]).is_ok());
        assert_eq!(
            check(&u, &["SET", "other:x", "1"]),
            Err(Denied::Key("other:x".into()))
        );
        // Every key of a multi-key command.
        assert!(check(&u, &["MGET", "app:a", "session:b"]).is_ok());
        assert_eq!(
            check(&u, &["MGET", "app:a", "other"]),
            Err(Denied::Key("other".into()))
        );
    }

    #[test]
    fn no_key_patterns_means_no_keys() {
        let u = user(&["on", "nopass", "+@all"]);
        assert_eq!(check(&u, &["GET", "k"]), Err(Denied::Key("k".into())));
        // Commands without keys are not affected.
        assert!(check(&u, &["PING"]).is_ok());
        let (mut key_restricted, mut cmd_restricted) = (false, false);
        track_restriction_counters(&u, &mut key_restricted, &mut cmd_restricted);
        assert!(key_restricted);
        // Undo, so the process-wide counter is left as it was found.
        let open = AclUser::default_user("");
        track_restriction_counters(&open, &mut key_restricted, &mut cmd_restricted);
    }

    #[test]
    fn one_rule_for_reading_and_writing_is_kept_as_one_in_a_file() {
        let line = |rules: &[&str]| String::from_utf8(user(rules).to_file_line()).unwrap();
        let one = line(&["on", "nopass", "%RW~app:*", "+@all"]);
        assert!(one.contains(" ~app:* "), "{one}");
        let two = line(&["on", "nopass", "%R~app:*", "%W~app:*", "+@all"]);
        assert!(two.contains(" %R~app:* %W~app:* "), "{two}");
    }

    #[test]
    fn read_and_write_patterns() {
        let u = user(&["on", "nopass", "%R~ro:*", "%W~wo:*", "%RW~rw:*", "+@all"]);
        assert!(check(&u, &["GET", "ro:a"]).is_ok());
        assert!(check(&u, &["SET", "ro:a", "1"]).is_err());
        assert!(check(&u, &["SET", "wo:a", "1"]).is_ok());
        assert!(check(&u, &["GET", "wo:a"]).is_err());
        // SET … GET reads the old value.
        assert!(check(&u, &["SET", "wo:a", "1", "GET"]).is_err());
        assert!(check(&u, &["SET", "rw:a", "1", "GET"]).is_ok());
        // INCR answers with the value: it needs both.
        assert!(check(&u, &["INCR", "wo:n"]).is_err());
        assert!(check(&u, &["INCR", "rw:n"]).is_ok());
        // COPY reads its source and writes its destination.
        assert!(check(&u, &["COPY", "ro:a", "wo:b"]).is_ok());
        assert!(check(&u, &["COPY", "wo:a", "ro:b"]).is_err());
        assert!(check(&u, &["SUNIONSTORE", "wo:dst", "ro:a", "ro:b"]).is_ok());
        assert_eq!(u.keys_string(), b"%R~ro:* %W~wo:* ~rw:*");
    }

    #[test]
    fn channels_are_enforced() {
        let u = user(&["on", "nopass", "~*", "&news.*", "+@all"]);
        assert!(check(&u, &["PUBLISH", "news.uk", "hello"]).is_ok());
        assert_eq!(
            check(&u, &["PUBLISH", "secret", "hello"]),
            Err(Denied::Channel("secret".into()))
        );
        assert!(check(&u, &["SUBSCRIBE", "news.uk", "news.fr"]).is_ok());
        assert!(check(&u, &["SUBSCRIBE", "news.uk", "other"]).is_err());
        // A pattern subscription must be one of the user's patterns exactly.
        assert!(check(&u, &["PSUBSCRIBE", "news.*"]).is_ok());
        assert!(check(&u, &["PSUBSCRIBE", "news.u*"]).is_err());
        assert!(check(&u, &["PSUBSCRIBE", "*"]).is_err());
        // A new user has no channels.
        let none = user(&["on", "nopass", "~*", "+@all"]);
        assert!(check(&none, &["PUBLISH", "c", "m"]).is_err());
        let all = user(&["on", "nopass", "~*", "&*", "+@all"]);
        assert!(check(&all, &["PSUBSCRIBE", "*"]).is_ok());
    }

    #[test]
    fn selectors_are_alternatives() {
        let u = user(&["on", "nopass", "~app:*", "+@all", "(~cache:* +get)"]);
        assert!(check(&u, &["SET", "app:x", "1"]).is_ok());
        assert!(check(&u, &["GET", "cache:x"]).is_ok());
        // The selector allows GET only, and only on cache:*.
        assert_eq!(
            check(&u, &["SET", "cache:x", "1"]),
            Err(Denied::Key("cache:x".into()))
        );
        // Not a mixture: one set of permissions has to cover the whole command.
        assert!(check(&u, &["MGET", "app:x", "cache:x"]).is_err());
        assert_eq!(
            u.to_acl_line(),
            b"user u on nopass ~app:* resetchannels +@all (~cache:* resetchannels -@all +get)"
        );
        let mut u = u;
        apply_rule(&mut u, "clearselectors").unwrap();
        assert!(check(&u, &["GET", "cache:x"]).is_err());
    }

    #[test]
    fn a_selector_split_over_several_arguments_is_put_back_together() {
        let words = |w: &[&'static str]| w.iter().map(|w| w.as_bytes()).collect::<Vec<_>>();
        let merged =
            merge_selector_args(words(&["on", "(~k*", "+get", "+set)", "~a"]).into_iter()).unwrap();
        assert_eq!(merged, [&b"on"[..], b"(~k* +get +set)", b"~a"]);
        assert!(merge_selector_args(words(&["(~k*", "+get"]).into_iter()).is_err());
    }

    #[test]
    fn rules_that_mean_nothing_are_refused() {
        let mut u = AclUser::new("u");
        for bad in [
            "bogus",
            "+@nosuchcategory",
            "-@nosuchcategory",
            "+nosuchcommand",
            "+get|x",
            "#abc",
            "%X~k",
            "%~",
            "%R",
            "(bogus)",
            "<never-set",
        ] {
            assert!(apply_rule(&mut u, bad).is_err(), "{bad} was accepted");
        }
        apply_rule(&mut u, "~*").unwrap();
        assert!(apply_rule(&mut u, "~more").is_err());
        for good in [
            "+get",
            "-@dangerous",
            "+config|get",
            "+@all",
            "resetkeys",
            "~a",
            "~b",
            "~",
            "%R~",
            "resetchannels",
            "&",
        ] {
            apply_rule(&mut u, good).unwrap_or_else(|e| panic!("{good}: {e}"));
        }
    }

    #[test]
    fn a_user_without_a_password_is_not_written_as_nopass() {
        let u = user(&["on", "~*", "+@all"]);
        assert_eq!(u.to_acl_line(), b"user u on ~* resetchannels +@all");
        assert!(!u.accepts(""));
        assert!(!u.accepts("anything"));
    }

    #[test]
    fn an_acl_file_defines_its_users_from_nothing() {
        let hash = sha256_hex("pw");
        let file = format!(
            "# users\n\nuser default on #{hash} ~* &* +@all\nuser app on #{hash} ~app:* ~session:* &* +@all -flushall\n"
        );
        let users = parse_acl_file(&file, "").unwrap();
        assert_eq!(users.len(), 2);
        assert!(!users["default"].nopass);
        assert!(users["default"].accepts("pw"));
        assert_eq!(users["app"].keys.len(), 2);
        // What is written reads back the same.
        for user in users.values() {
            let again = parse_acl_file(user.to_acl_line(), "").unwrap();
            assert_eq!(again[&user.name].to_acl_line(), user.to_acl_line());
        }
    }

    #[test]
    fn a_file_without_a_default_line_leaves_default_as_requirepass_made_it() {
        let users = parse_acl_file("user app on nopass ~* +@all\n", "").unwrap();
        assert!(users["default"].nopass);
        let users = parse_acl_file("user app on nopass ~* +@all\n", "secret").unwrap();
        assert!(!users["default"].nopass);
        assert!(users["default"].accepts("secret"));
    }

    #[test]
    fn a_bad_acl_file_is_refused_whole_and_says_where() {
        for (file, needle) in [
            ("user a on nopass\nnonsense line\n", "line 2"),
            ("user a on +@nosuchcategory\n", "line 1"),
            ("user a on\nuser a off\n", "duplicate user 'a'"),
            ("user\n", "line 1"),
            ("user a (~k +get\n", "parenthesis"),
        ] {
            let err = parse_acl_file(file, "").unwrap_err();
            assert!(err.contains(needle), "{file:?}: {err}");
        }
    }

    #[test]
    fn the_default_user_is_open_only_without_a_password() {
        let store = new_acl_store("");
        assert!(default_user_is_open(&store));
        apply_rule(store.write().get_mut("default").unwrap(), ">secret").unwrap();
        assert!(!default_user_is_open(&store));
        assert!(authenticate(&store, "default", "secret").is_some());
        assert!(authenticate(&store, "default", "wrong").is_none());
        assert!(authenticate(&store, "nobody", "secret").is_none());
        apply_rule(store.write().get_mut("default").unwrap(), "nopass").unwrap();
        apply_rule(store.write().get_mut("default").unwrap(), "off").unwrap();
        assert!(!default_user_is_open(&store));
    }
}
