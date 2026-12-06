#![allow(clippy::disallowed_methods)]
//! `disable-thp`: the server process keeps transparent huge pages for the
//! memory that asks for them (the blocks of vector indexes) and for nothing
//! else, unless started with `--disable-thp no`; on a kernel before 6.18 and
//! a host that gives them unasked, it has them off altogether. Linux only.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use kividb::memory_use::{HostThp, THP_SYSFS, ThpStartup, host_thp, thp_plan};

mod common;
use common::start_verified;

fn spawn(port: u16, extra: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_kividb"))
        .args([
            "--port",
            &port.to_string(),
            "--bind",
            "127.0.0.1",
            "--threads",
            "1",
        ])
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("could not start kividb")
}

/// A line of the process's `status` (`THP_enabled`) or `smaps_rollup`
/// (`AnonHugePages`): `None` where the kernel has no such line.
fn proc_field(pid: u32, file: &str, field: &str) -> Option<String> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/{file}")).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix(field))
        .map(|v| v.trim_start_matches(':').trim().to_string())
}

/// Whether this kernel takes `PR_THP_DISABLE_EXCEPT_ADVISED` (Linux 6.18),
/// tried on the test process and undone.
fn kernel_keeps_advised() -> bool {
    let (one, two, zero): (libc::c_ulong, libc::c_ulong, libc::c_ulong) = (1, 2, 0);
    // SAFETY: prctls with integer arguments only, on this test process.
    unsafe {
        let ok = libc::prctl(libc::PR_SET_THP_DISABLE, one, two, zero, zero) == 0;
        if ok {
            libc::prctl(libc::PR_SET_THP_DISABLE, zero, zero, zero, zero);
        }
        ok
    }
}

/// What a server started with `disable-thp yes` does on this host.
fn plan_here() -> ThpStartup {
    let ea = kernel_keeps_advised();
    let host = if ea {
        HostThp::Unread
    } else {
        host_thp(std::path::Path::new(THP_SYSFS))
    };
    thp_plan(true, ea, host)
}

#[test]
fn the_process_has_huge_pages_off_but_for_what_asks_unless_told_not_to() {
    // `THP_enabled` is 0 only when they are off for everything.
    let default = if plan_here().off_for_process() {
        "0"
    } else {
        "1"
    };
    for (extra, want) in [(&[][..], default), (&["--disable-thp", "no"][..], "1")] {
        let (mut child, _port) = start_verified(|port| spawn(port, extra));
        let got = proc_field(child.id(), "status", "THP_enabled");
        let _ = child.kill();
        let _ = child.wait();
        match got {
            Some(got) => assert_eq!(got, want, "{extra:?}"),
            None => {
                eprintln!("no THP_enabled line in /proc/<pid>/status on this kernel: not checked");
                return;
            }
        }
    }
}

/// Send one command and read its reply's first line: enough for `+OK`,
/// `:<n>` and errors.
fn call(conn: &mut BufReader<TcpStream>, args: &[&[u8]]) -> String {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        out.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
        out.extend_from_slice(a);
        out.extend_from_slice(b"\r\n");
    }
    conn.get_mut().write_all(&out).unwrap();
    let mut line = String::new();
    conn.read_line(&mut line).unwrap();
    line.trim_end().to_string()
}

/// `thp_fault_fallback` of `/proc/vmstat`: faults that asked for a huge page
/// and got small pages, as none was free.
fn fault_fallbacks() -> u64 {
    std::fs::read_to_string("/proc/vmstat")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("thp_fault_fallback "))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

/// Whether the host's `defrag` setting lets a fault take small pages at once
/// where no huge page is free (`defer` or `never`).
fn defrag_never_waits() -> bool {
    let defrag = std::fs::read_to_string(format!("{THP_SYSFS}/defrag")).unwrap_or_default();
    defrag.contains("[never]") || defrag.contains("[defer]")
}

/// Whether 2 MiB pages are never given on this host: `never` in
/// `hugepages-2048kB/enabled`, or in `enabled` where that size inherits it
/// (or has no file of its own, before Linux 6.8).
fn pmd_never() -> bool {
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let top = read(&format!("{THP_SYSFS}/enabled"));
    let pmd = read(&format!("{THP_SYSFS}/hugepages-2048kB/enabled"));
    if pmd.is_empty() || pmd.contains("[inherit]") {
        top.is_empty() || top.contains("[never]")
    } else {
        pmd.contains("[never]")
    }
}

#[test]
fn a_vector_index_has_its_blocks_in_huge_pages_by_default() {
    if pmd_never() {
        eprintln!("transparent huge pages are never given on this host: not checked");
        return;
    }
    let plan = plan_here();
    let (mut child, port) = start_verified(|port| spawn(port, &[]));
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut conn = BufReader::new(stream);
    let created = call(
        &mut conn,
        &[
            b"FT.CREATE",
            b"idx",
            b"ON",
            b"HASH",
            b"PREFIX",
            b"1",
            b"d:",
            b"SCHEMA",
            b"v",
            b"VECTOR",
            b"FLAT",
            b"6",
            b"TYPE",
            b"FLOAT32",
            b"DIM",
            b"1536",
            b"DISTANCE_METRIC",
            b"L2",
        ],
    );
    assert_eq!(created, "+OK");
    let fallbacks_before = fault_fallbacks();
    // 2,200 documents of 1,536 dimensions reach the blocks of 512 and of
    // 1,024 slots, of 3 and 6 MiB, which start on a huge page and ask for
    // huge pages.
    let mut vector = Vec::with_capacity(1536 * 4);
    for i in 0..1536u16 {
        vector.extend_from_slice(&f32::from(i).to_le_bytes());
    }
    for d in 0..2200 {
        let key = format!("d:{d}");
        let added = call(&mut conn, &[b"HSET", key.as_bytes(), b"v", &vector]);
        assert_eq!(added, ":1");
    }
    let pid = child.id();
    let huge_kb = || -> Option<u64> {
        proc_field(pid, "smaps_rollup", "AnonHugePages")
            .and_then(|v| v.trim_end_matches("kB").trim().parse().ok())
    };
    let until = Instant::now() + Duration::from_secs(10);
    let mut got = huge_kb();
    while !plan.off_for_process() && got == Some(0) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
        got = huge_kb();
    }
    let _ = child.kill();
    let _ = child.wait();
    let Some(got) = got else {
        eprintln!("no AnonHugePages line in /proc/<pid>/smaps_rollup: not checked");
        return;
    };
    if plan.off_for_process() {
        // `PR_SET_THP_DISABLE` keeps every mapping of the process out of
        // huge pages, the vector blocks' among them.
        assert_eq!(got, 0, "huge pages are off for the whole process here");
    } else if got == 0 && (fault_fallbacks() > fallbacks_before || defrag_never_waits()) {
        eprintln!(
            "no huge page was free when the blocks were faulted in (thp_fault_fallback rose, or defrag does not wait for one): not checked"
        );
    } else {
        assert!(got >= 2048, "{plan:?}: {got} kB in huge pages");
    }
}
