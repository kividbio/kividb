#![allow(clippy::disallowed_methods)]
// tests/redis_folder.rs
//
// A data directory that Redis (or Valkey) wrote: its append-only folder
// (`appendonlydir`, Redis 7 and later), or a log from Redis 6 with an RDB
// preamble. KiviDB reads `dump.rdb` and does not read either, so a start on
// such a directory refuses unless `dump.rdb` is proven to hold everything
// (see `check_unread_redis_files` in src/aof.rs).
//
// The folders in tests/fixtures/redis-folders are the files real servers
// wrote (Redis 7.4.x, 8.12.2, 6.2.x) with five keys, `k1` to `k5`. Each test
// copies one into a directory of its own and sets the files' times, which a
// copy changes: that is what the proof rests on, and what the tests choose.
//
// Real `kividb` processes: what is under test is whether a server starts,
// what it says, and what it leaves on disk.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Whether nothing has `port`, asked with a socket that is bound and never
/// listens (see `tests/backup.rs`).
fn port_is_free(port: u16) -> bool {
    let Ok(probe) = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None) else {
        return false;
    };
    #[cfg(unix)]
    let _ = probe.set_reuse_address(true);
    probe
        .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], port)).into())
        .is_ok()
}

/// A port nothing is listening on, outside the range the system hands out to
/// outgoing connections.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    loop {
        let step = NEXT.fetch_add(1, Ordering::Relaxed);
        let from = (std::process::id() as u16).wrapping_mul(41);
        let port = 10_000 + from.wrapping_add(step) % 20_000;
        if port_is_free(port) {
            return port;
        }
    }
}

/// A copy of a fixture folder in a directory of its own.
fn fixture(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/redis-folders")
        .join(name);
    copy_tree(&from, dir.path());
    // The configuration file the server is told to read.
    std::fs::write(dir.path().join("kividb.conf"), "# test\n").unwrap();
    dir
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Every file under `dir`, below `dir`'s own name, with its bytes.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files_under(&path));
        } else {
            out.push(path);
        }
    }
    out.sort();
    out
}

fn set_time(path: &Path, time: SystemTime) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

/// Every file of `folder` was last written long before `dump.rdb` was saved:
/// what a copy that keeps the times (`cp -p`) leaves.
fn files_older_than_dump(folder: &Path) {
    for file in files_under(folder) {
        set_time(&file, SystemTime::UNIX_EPOCH + Duration::from_secs(1_000));
    }
}

/// Every file of `folder` was written after `dump.rdb` was saved: a copy that
/// does not keep the times (`cp -r`), or a Redis that went on writing.
fn files_newer_than_dump(folder: &Path) {
    for file in files_under(folder) {
        set_time(&file, SystemTime::now() + Duration::from_secs(86_400));
    }
}

/// The directory as it is: each file's path, bytes and time. The lock file
/// every start makes is not one of its files.
fn state(dir: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    files_under(dir)
        .into_iter()
        .filter(|file| file.file_name().is_some_and(|name| name != "kividb.lock"))
        .map(|file| {
            let time = std::fs::metadata(&file).unwrap().modified().unwrap();
            (file.clone(), std::fs::read(&file).unwrap(), time)
        })
        .collect()
}

struct Server {
    child: Child,
    port: u16,
    said: Arc<Mutex<String>>,
}

impl Server {
    fn said(&self) -> String {
        self.said.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum Start {
    /// The server exited: its exit code and what it logged.
    Refused(Option<i32>, String),
    Serving(Server),
}

/// Start a server in `dir`; it either exits or serves within 30 s.
fn start(dir: &Path, extra: &[&str]) -> Start {
    let port = free_port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kividb"))
        .current_dir(dir)
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--io-model",
            "tokio",
            "--configfile",
            "kividb.conf",
        ])
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("could not run kividb");
    let mut stderr = child.stderr.take().unwrap();
    let said = Arc::new(Mutex::new(String::new()));
    let sink = said.clone();
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            sink.lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&buf[..n]));
        }
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let _ = reader.join();
            let said = said.lock().unwrap().clone();
            return Start::Refused(status.code(), said);
        }
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Start::Serving(Server { child, port, said });
        }
        assert!(Instant::now() < deadline, "no server, and no exit");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A command, and its reply's first line.
fn command(port: u16, args: &[&str]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for arg in args {
        out.extend_from_slice(format!("${}\r\n{arg}\r\n", arg.len()).as_bytes());
    }
    stream.write_all(&out).unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let line = line.trim_end().to_string();
    if let Some(len) = line.strip_prefix('$').and_then(|n| n.parse::<usize>().ok()) {
        let mut data = vec![0u8; len + 2];
        reader.read_exact(&mut data).unwrap();
        return String::from_utf8_lossy(&data[..len]).into_owned();
    }
    line
}

fn dbsize(server: &Server) -> String {
    command(server.port, &["DBSIZE"])
}

/// The server must have exited with code 1, said where the folder is and the
/// ways to go on, and left the directory as it was.
#[track_caller]
fn assert_refused(dir: &Path, name: &str, extra: &[&str]) {
    let before = state(dir);
    let Start::Refused(code, said) = start(dir, extra) else {
        panic!("the server started on {name}");
    };
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains(name), "{said}");
    assert!(said.contains("does not read it"), "{said}");
    assert!(said.contains("has been changed"), "{said}");
    assert!(said.contains("(a)") && said.contains("SAVE"), "{said}");
    assert!(said.contains("(b)") && said.contains("REPLICAOF"), "{said}");
    assert!(said.contains("(c)"), "{said}");
    assert!(
        state(dir) == before,
        "the directory was changed by a refused start"
    );
}

#[track_caller]
fn assert_serves(dir: &Path, extra: &[&str], keys: &str) -> Server {
    match start(dir, extra) {
        Start::Serving(server) => {
            assert_eq!(dbsize(&server), format!(":{keys}"), "{}", server.said());
            server
        }
        Start::Refused(code, said) => panic!("the server exited ({code:?}): {said}"),
    }
}

// Redis 7.4 and 8.12, with the files they write.
const REDIS_DIRS: [&str; 2] = ["redis-7.4", "redis-8.12"];

/// Only the folder (Redis with `--save ""`): all of the data is in it.
#[test]
fn a_folder_with_no_dump_is_refused() {
    for redis in REDIS_DIRS {
        let dir = fixture(&format!("{redis}-aof-only"));
        files_older_than_dump(&dir.path().join("appendonlydir"));
        assert_refused(dir.path(), "appendonlydir", &[]);
        // And with KiviDB's own append-only file on.
        assert_refused(dir.path(), "appendonlydir", &["--aof"]);
    }
}

/// A `dump.rdb` older than the folder's last write (Redis killed between two
/// saves): the dump has part of the data.
#[test]
fn a_dump_older_than_the_folder_is_refused() {
    for redis in REDIS_DIRS {
        let dir = fixture(&format!("{redis}-clean"));
        files_newer_than_dump(&dir.path().join("appendonlydir"));
        assert_refused(dir.path(), "appendonlydir", &[]);
        assert_refused(dir.path(), "appendonlydir", &["--aof"]);
    }
}

/// A clean stop of Redis: `dump.rdb` was saved after the last write to the
/// folder, and holds all of it. The dump loads, the folder is not read, and
/// the server says so.
#[test]
fn a_dump_saved_after_the_folder_loads() {
    for redis in REDIS_DIRS {
        let dir = fixture(&format!("{redis}-clean"));
        files_older_than_dump(&dir.path().join("appendonlydir"));
        // Redis 8.12 writes the manifest again as it stops, after the save.
        for file in files_under(&dir.path().join("appendonlydir")) {
            if file.extension().is_some_and(|ext| ext == "manifest") {
                set_time(&file, SystemTime::now() + Duration::from_secs(86_400));
            }
        }
        let server = assert_serves(dir.path(), &[], "5");
        assert!(server.said().contains("not read"), "{}", server.said());
        assert_eq!(command(server.port, &["GET", "k3"]), "v3");
        drop(server);
        let dir = fixture(&format!("{redis}-clean"));
        files_older_than_dump(&dir.path().join("appendonlydir"));
        assert_serves(dir.path(), &["--aof"], "5");
    }
}

/// A copy of the directory that does not keep the files' times: the dump is
/// as current as it was, and KiviDB cannot tell. The message says how to go
/// on, and moving the folder away does.
#[test]
fn a_copy_that_changed_the_times_is_refused_and_moving_the_folder_starts() {
    let dir = fixture("redis-7.4-clean");
    files_newer_than_dump(&dir.path().join("appendonlydir"));
    assert_refused(dir.path(), "appendonlydir", &[]);
    std::fs::rename(
        dir.path().join("appendonlydir"),
        dir.path().join("appendonlydir.moved"),
    )
    .unwrap();
    assert_serves(dir.path(), &[], "5");
}

/// Way (a) of the message: the folder moved out of the data directory, the
/// server starts on `dump.rdb`; and with no dump at all, it starts empty.
#[test]
fn a_folder_moved_away_is_the_switch() {
    let dir = fixture("redis-7.4-aof-only");
    std::fs::create_dir(dir.path().join("away")).unwrap();
    std::fs::rename(
        dir.path().join("appendonlydir"),
        dir.path().join("away/appendonlydir"),
    )
    .unwrap();
    assert_serves(dir.path(), &[], "0");
}

/// A folder with a manifest and nothing else in it, as Redis leaves it after
/// a first start with no writes: the empty dataset, not refused.
#[test]
fn a_folder_with_no_data_is_not_refused() {
    let dir = fixture("redis-7.4-empty");
    files_newer_than_dump(&dir.path().join("appendonlydir"));
    assert_serves(dir.path(), &[], "0");
}

/// A folder with no manifest is not Redis's.
#[test]
fn a_folder_without_a_manifest_is_not_checked() {
    let dir = fixture("redis-7.4-aof-only");
    for file in files_under(&dir.path().join("appendonlydir")) {
        if file.extension().is_some_and(|ext| ext == "manifest") {
            std::fs::rename(&file, file.with_extension("moved")).unwrap();
        }
    }
    assert_serves(dir.path(), &[], "0");
}

/// With a `dump.kdb` the directory is KiviDB's own, and the folder beside it
/// is not looked at.
#[test]
fn a_directory_with_a_kividb_dump_is_not_checked() {
    let dir = fixture("redis-7.4-aof-only");
    // A `dump.kdb` KiviDB saved, with one key.
    let saved = tempfile::tempdir().unwrap();
    std::fs::write(saved.path().join("kividb.conf"), "# test\n").unwrap();
    {
        let Start::Serving(server) = start(saved.path(), &[]) else {
            panic!("the server did not start on an empty directory");
        };
        assert_eq!(command(server.port, &["SET", "a", "b"]), "+OK");
        assert_eq!(command(server.port, &["SAVE"]), "+OK");
    }
    std::fs::copy(saved.path().join("dump.kdb"), dir.path().join("dump.kdb")).unwrap();
    assert_serves(dir.path(), &[], "1");
}

/// No `dump.kdb`, but an `appendonly.aof` KiviDB wrote: KiviDB started here
/// before. It starts on its own log, and warns once that the folder is not
/// read.
#[test]
fn a_directory_started_on_before_goes_on_with_a_warning() {
    let dir = fixture("redis-7.4-aof-only");
    let mut log = kividb::aof::AOF_DELTA_MAGIC.to_vec();
    log.extend_from_slice(&0u64.to_le_bytes());
    log.extend_from_slice(b"*3\r\n$3\r\nSET\r\n$1\r\na\r\n$1\r\nb\r\n");
    std::fs::write(dir.path().join("appendonly.aof"), log).unwrap();
    let server = assert_serves(dir.path(), &["--aof"], "1");
    let said = server.said();
    assert_eq!(said.matches("is a Redis append-only folder").count(), 1);
    assert!(said.contains("not read"), "{said}");
}

/// The configuration file may name the folder.
#[test]
fn appenddirname_names_the_folder() {
    let dir = fixture("redis-7.4-aof-only");
    std::fs::rename(
        dir.path().join("appendonlydir"),
        dir.path().join("redis-aof"),
    )
    .unwrap();
    // Not the default name: not looked at.
    assert_serves(dir.path(), &[], "0");
    std::fs::write(dir.path().join("kividb.conf"), "appenddirname redis-aof\n").unwrap();
    assert_refused(dir.path(), "redis-aof", &[]);
}

/// A replica syncs from its master anyway: it is warned, and starts.
#[test]
fn a_replica_is_warned_not_refused() {
    let dir = fixture("redis-7.4-aof-only");
    let server = assert_serves(dir.path(), &["--replicaof", "127.0.0.1", "1"], "0");
    assert!(
        server.said().contains("This server is a replica"),
        "{}",
        server.said()
    );
}

/// `preload-file` names what to load, and nothing else is looked at.
#[test]
fn preload_file_is_not_checked() {
    let dir = fixture("redis-7.4-clean");
    files_newer_than_dump(&dir.path().join("appendonlydir"));
    let rdb = dir.path().join("dump.rdb");
    let preload = format!("rdb:{}", rdb.display());
    assert_serves(dir.path(), &["--preload-file", &preload], "5");
}

/// A folder reached through a symbolic link is the folder.
#[cfg(unix)]
#[test]
fn a_linked_folder_is_refused() {
    let dir = fixture("redis-7.4-aof-only");
    let outside = tempfile::tempdir().unwrap();
    std::fs::rename(
        dir.path().join("appendonlydir"),
        outside.path().join("appendonlydir"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("appendonlydir"),
        dir.path().join("appendonlydir"),
    )
    .unwrap();
    assert_refused(dir.path(), "appendonlydir", &[]);
}

/// A log from Redis 6 or older with an RDB preamble (`REDIS` first): the
/// start is refused, with the AOF on or off, unless `dump.rdb` is newer.
#[test]
fn a_redis_6_log_with_a_preamble_is_refused() {
    let dir = fixture("redis-6.2-preamble");
    set_time(
        &dir.path().join("appendonly.aof"),
        SystemTime::now() + Duration::from_secs(86_400),
    );
    assert_refused(dir.path(), "appendonly.aof", &[]);
    assert_refused(dir.path(), "appendonly.aof", &["--aof"]);
}

/// The same log with a `dump.rdb` saved after it: with the AOF off the dump
/// loads; with it on, the log would be read and cannot be, so it is refused.
#[test]
fn a_redis_6_dump_saved_after_its_log_loads_with_the_aof_off() {
    let dir = fixture("redis-6.2-clean");
    set_time(
        &dir.path().join("appendonly.aof"),
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000),
    );
    assert_serves(dir.path(), &[], "5");
    assert_refused(dir.path(), "appendonly.aof", &["--aof"]);
}

/// A log from Redis 6 without a preamble is a stream of commands: read with
/// the AOF on, whole.
#[test]
fn a_redis_6_plain_log_is_read_with_the_aof_on() {
    let dir = fixture("redis-6.2-plain");
    let server = assert_serves(dir.path(), &["--aof"], "5");
    assert_eq!(command(server.port, &["GET", "k5"]), "v5");
}

/// With the AOF off, the plain log is not read, and the server says so.
#[test]
fn a_redis_6_plain_log_is_warned_of_with_the_aof_off() {
    let dir = fixture("redis-6.2-plain");
    let server = assert_serves(dir.path(), &[], "0");
    assert!(
        server.said().contains("the append-only file is off"),
        "{}",
        server.said()
    );
}

/// A directory an earlier KiviDB (1.1.3) wrote into, with the AOF on, and a
/// Redis folder beside its log: the log has no header, and begins with a
/// command. It is KiviDB's: the start goes on, with the AOF on or off.
#[test]
fn a_log_of_kividb_1_1_3_beside_a_folder_goes_on() {
    for aof in [&["--aof"][..], &[][..]] {
        let dir = fixture("redis-7.4-aof-only");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/redis-folders/kividb-1.1.3/appendonly.aof"),
            dir.path().join("appendonly.aof"),
        )
        .unwrap();
        let keys = if aof.is_empty() { "0" } else { "5" };
        let server = assert_serves(dir.path(), aof, keys);
        assert!(
            server.said().contains("is a Redis append-only folder"),
            "{}",
            server.said()
        );
    }
}

/// A log that cannot be read is not this check's to report: with the AOF off
/// the start goes on. (A directory of that name stands for a file that cannot
/// be opened, and holds for every user.)
#[test]
fn a_log_that_cannot_be_read_does_not_stop_a_start_with_the_aof_off() {
    let dir = fixture("redis-7.4-empty");
    std::fs::create_dir(dir.path().join("appendonly.aof")).unwrap();
    assert_serves(dir.path(), &[], "0");
}

#[cfg(unix)]
fn forbid(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    // A user who may read it anyway (root) cannot test this.
    std::fs::File::open(path).is_err()
}

#[cfg(unix)]
fn permit(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A mode-000 `appendonly.aof`, with the AOF off: the start goes on.
#[cfg(unix)]
#[test]
fn an_unreadable_log_file_does_not_stop_a_start_with_the_aof_off() {
    let dir = fixture("redis-7.4-empty");
    let log = dir.path().join("appendonly.aof");
    std::fs::write(&log, b"*1\r\n$4\r\nPING\r\n").unwrap();
    if !forbid(&log) {
        return;
    }
    assert_serves(dir.path(), &[], "0");
    permit(&log);
}

/// A folder that cannot be listed, with no log of KiviDB's: refused, and the
/// message says that it cannot be read.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_is_refused() {
    let dir = fixture("redis-7.4-aof-only");
    let folder = dir.path().join("appendonlydir");
    if !forbid(&folder) {
        return;
    }
    let Start::Refused(code, said) = start(dir.path(), &[]) else {
        permit(&folder);
        panic!("the server started");
    };
    permit(&folder);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("appendonlydir"), "{said}");
    assert!(said.contains("cannot be read"), "{said}");
    assert!(said.contains("(a)") && said.contains("(c)"), "{said}");
}
