#![allow(clippy::disallowed_methods)]
//! `disable-thp`: the server process has transparent huge pages off
//! (`THP_enabled: 0` in `/proc/<pid>/status`) unless started with
//! `--disable-thp no`. Linux only.
#![cfg(target_os = "linux")]

use std::process::{Child, Command, Stdio};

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

/// The `THP_enabled` line of the process's status: `None` on a kernel that
/// has no such line (before 6.x).
fn thp_enabled(pid: u32) -> Option<String> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    status
        .lines()
        .find_map(|l| l.strip_prefix("THP_enabled:"))
        .map(|v| v.trim().to_string())
}

#[test]
fn the_server_has_transparent_huge_pages_off_unless_told_not_to() {
    for (extra, want) in [(&[][..], "0"), (&["--disable-thp", "no"][..], "1")] {
        let (mut child, _port) = start_verified(|port| spawn(port, extra));
        let got = thp_enabled(child.id());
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
