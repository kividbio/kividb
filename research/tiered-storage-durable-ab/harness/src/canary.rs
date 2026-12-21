//! X00: small programs with a known crash-safety bug (and correct controls), to show what each
//! crash layer can and cannot see. Mark level 1 = setup done, 2 = the program has acknowledged.

use crate::check::Mark;
use crate::disk::Disk;

const D: &[u8] = b"durable-data-0123456789";
const V1: &[u8] = b"version-one";
const V2: &[u8] = b"version-two";

pub struct Canary {
    pub name: &'static str,
    pub what: &'static str,
    pub buggy: bool,
    pub needs_sync_fault: bool,
    pub run: fn(&mut dyn Disk),
    pub check: fn(&mut dyn Disk, u32) -> Result<(), String>,
}

fn level(d: &mut dyn Disk, l: usize) {
    d.mark(&Mark { lo: l, hi: l, only: None });
}

fn content(d: &mut dyn Disk, name: &str) -> Option<Vec<u8>> {
    if d.exists(name) {
        d.read_all(name).ok()
    } else {
        None
    }
}

fn expect_after_ack(d: &mut dyn Disk, lvl: u32, name: &str, want: &[u8]) -> Result<(), String> {
    if lvl < 2 {
        return Ok(());
    }
    match content(d, name) {
        Some(c) if c == want => Ok(()),
        Some(c) => Err(format!("{name} holds {} bytes, not the acknowledged data", c.len())),
        None => Err(format!("{name} is gone after it was acknowledged")),
    }
}

fn replace_setup(d: &mut dyn Disk) {
    d.create("f").unwrap();
    d.write_at("f", 0, V1).unwrap();
    d.sync_data("f").unwrap();
    d.create("b").unwrap();
    d.write_at("b", 0, V1).unwrap();
    d.sync_data("b").unwrap();
    d.sync_dir("").unwrap();
    level(d, 1);
    d.create("t").unwrap();
    d.write_at("t", 0, V2).unwrap();
    d.sync_data("t").unwrap();
}

fn replace_check(d: &mut dyn Disk, lvl: u32) -> Result<(), String> {
    if lvl < 1 {
        return Ok(());
    }
    let f = content(d, "f");
    if f.as_deref() == Some(V2) || (f.as_deref() == Some(V1) && content(d, "b").as_deref() == Some(V1)) {
        Ok(())
    } else {
        Err("old version left without its backup, or neither version present".into())
    }
}

pub fn all() -> Vec<Canary> {
    vec![
        Canary {
            name: "c1",
            what: "new file, data synced, directory never synced",
            buggy: true,
            needs_sync_fault: false,
            run: |d| {
                d.create("f").unwrap();
                d.write_at("f", 0, D).unwrap();
                d.sync_data("f").unwrap();
                level(d, 2);
            },
            check: |d, l| expect_after_ack(d, l, "f", D),
        },
        Canary {
            name: "c2",
            what: "write temp, rename over target, directory synced, temp data never synced",
            buggy: true,
            needs_sync_fault: false,
            run: |d| {
                d.create("t").unwrap();
                d.write_at("t", 0, D).unwrap();
                d.rename("t", "f").unwrap();
                d.sync_dir("").unwrap();
                level(d, 2);
            },
            check: |d, l| expect_after_ack(d, l, "f", D),
        },
        Canary {
            name: "c3",
            what: "rename over target, then unlink its backup, with no directory sync between",
            buggy: true,
            needs_sync_fault: false,
            run: |d| {
                replace_setup(d);
                d.rename("t", "f").unwrap();
                d.unlink("b").unwrap();
                d.sync_dir("").unwrap();
                level(d, 2);
            },
            check: replace_check,
        },
        Canary {
            name: "c3-fixed",
            what: "as c3, with a directory sync between the rename and the unlink",
            buggy: false,
            needs_sync_fault: false,
            run: |d| {
                replace_setup(d);
                d.rename("t", "f").unwrap();
                d.sync_dir("").unwrap();
                d.unlink("b").unwrap();
                d.sync_dir("").unwrap();
                level(d, 2);
            },
            check: replace_check,
        },
        Canary {
            name: "c4",
            what: "write to a durable file, acknowledged with no flush",
            buggy: true,
            needs_sync_fault: false,
            run: |d| {
                d.create("f").unwrap();
                d.sync_dir("").unwrap();
                d.write_at("f", 0, D).unwrap();
                level(d, 2);
            },
            check: |d, l| expect_after_ack(d, l, "f", D),
        },
        Canary {
            name: "c5",
            what: "correct: write temp, sync data, rename, sync directory",
            buggy: false,
            needs_sync_fault: false,
            run: |d| {
                d.create("t").unwrap();
                d.write_at("t", 0, D).unwrap();
                d.sync_data("t").unwrap();
                d.rename("t", "f").unwrap();
                d.sync_dir("").unwrap();
                level(d, 2);
            },
            check: |d, l| expect_after_ack(d, l, "f", D),
        },
        Canary {
            name: "c6",
            what: "first fdatasync fails, a retry succeeds, data acknowledged",
            buggy: true,
            needs_sync_fault: true,
            run: |d| {
                d.create("f").unwrap();
                d.sync_dir("").unwrap();
                d.write_at("f", 0, D).unwrap();
                let _ = d.sync_data("f");
                if d.sync_data("f").is_ok() {
                    level(d, 2);
                }
            },
            check: |d, l| expect_after_ack(d, l, "f", D),
        },
    ]
}
