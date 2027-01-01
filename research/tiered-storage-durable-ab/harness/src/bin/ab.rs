use ab_harness::canary;
use ab_harness::check::{self, Mark, State};
use ab_harness::disk::RealDisk;
use ab_harness::disk::Disk;
use ab_harness::engine::{recover, run_workload, value, AofMode, Engine, LOp, Policy, RecoverErr, Val};
use ab_harness::model::{crash_points, crash_points_from, crash_states, DirOrder, Faults, ModelDisk, Op};
use ab_harness::store::record_crc;
use ab_harness::rng::Rng;
use ab_harness::store::Mode;
use ab_harness::Mutants;
use std::collections::BTreeMap;
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq)]
enum FaultKind {
    None,
    Partial,
    Sync,
    SyncLost,
    DirSync,
}

#[derive(Clone, Copy)]
struct Cfg {
    mode: Mode,
    aof: AofMode,
    faults: FaultKind,
    m: Mutants,
    policy: Policy,
    order: DirOrder,
    steps: usize,
    budget: usize,
    /// Affected keys the degraded state may promote (memory headroom).
    headroom: usize,
}

#[derive(Default)]
struct Tally {
    seeds: u32,
    states: u64,
    ok: u64,
    wrong: u64,
    missing: u64,
    unreadable: u64,
    other: u64,
    live_bad: u64,
    ckpt_ok: u64,
    ckpt_fail: u64,
    demote_failed: u64,
    demotions: u64,
    relocations: u64,
    segs_unlinked: u64,
    root_sync_failures: u64,
    append_sync_failures: u64,
    write_failures: u64,
    points: u64,
    exhaustive_points: u64,
    first: Option<String>,
}

impl Tally {
    fn bad(&self) -> u64 {
        self.wrong + self.missing + self.unreadable + self.other + self.live_bad
    }
}

fn faults(kind: FaultKind) -> Faults {
    let mut f = Faults { enabled: kind != FaultKind::None, ..Default::default() };
    match kind {
        FaultKind::None => {}
        FaultKind::Partial => f.seg_write_fault_pct = 8,
        FaultKind::Sync => f.seg_sync_fail_pct = 6,
        FaultKind::SyncLost => {
            f.seg_sync_fail_pct = 6;
            f.lose_on_failed_sync = true;
        }
        FaultKind::DirSync => f.store_dir_sync_fail_pct = 15,
    }
    f
}

fn parse_mode(s: &str) -> Mode {
    match s {
        "bonly" => Mode::BOnly,
        "ab" => Mode::AB,
        _ => panic!("--mode bonly|ab"),
    }
}

fn parse_aof(s: &str) -> AofMode {
    match s {
        "always" => AofMode::Always,
        "everysec" => AofMode::Everysec(3),
        "off" => AofMode::Off,
        _ => panic!("--aof always|everysec|off"),
    }
}

fn parse_faults(s: &str) -> FaultKind {
    match s {
        "none" => FaultKind::None,
        "partial" => FaultKind::Partial,
        "sync" => FaultKind::Sync,
        "synclost" => FaultKind::SyncLost,
        "dirsync" => FaultKind::DirSync,
        _ => panic!("--faults none|partial|sync|synclost|dirsync"),
    }
}

fn name_mode(m: Mode) -> &'static str {
    if m == Mode::AB {
        "A+B"
    } else {
        "B-only"
    }
}

fn name_aof(a: AofMode) -> &'static str {
    match a {
        AofMode::Always => "always",
        AofMode::Everysec(_) => "everysec",
        AofMode::Off => "off",
    }
}

fn name_faults(f: FaultKind) -> &'static str {
    match f {
        FaultKind::None => "none",
        FaultKind::Partial => "partial-writes",
        FaultKind::Sync => "sync-fail",
        FaultKind::SyncLost => "sync-fail+lost",
        FaultKind::DirSync => "store-dir-sync-fail",
    }
}

fn last_mark(log: &[Op]) -> Mark {
    log.iter().rev().find_map(|op| if let Op::Mark(m) = op { Some(m.clone()) } else { None }).unwrap_or_default()
}

fn judge(t: &mut Tally, r: Result<State, RecoverErr>, mark: &Mark, states: &[State]) -> Option<String> {
    t.states += 1;
    match r {
        Ok(s) => match check::verdict(&s, mark, states) {
            Ok(_) => {
                t.ok += 1;
                None
            }
            Err(e) => {
                t.wrong += 1;
                Some(format!("wrong state: {e}"))
            }
        },
        Err(RecoverErr::MissingSegment(e)) => {
            t.missing += 1;
            Some(format!("startup refused: {e}"))
        }
        Err(RecoverErr::Unreadable(e)) => {
            t.unreadable += 1;
            Some(format!("cold value unreadable: {e}"))
        }
        Err(RecoverErr::Other(e)) => {
            t.other += 1;
            Some(format!("startup failed: {e}"))
        }
    }
}

fn run_seed(cfg: &Cfg, seed: u64, t: &mut Tally, stop_on_first: bool) {
    let mut disk = ModelDisk::new(seed);
    disk.faults = faults(cfg.faults);
    let mut e = Engine::new(disk, cfg.mode, cfg.aof, cfg.m, cfg.policy, seed);
    e.promote_budget = cfg.headroom;
    let mut rng = Rng::new(seed);
    run_workload(&mut e, &mut rng, cfg.steps);
    t.seeds += 1;
    t.ckpt_ok += e.stats.checkpoints_ok as u64;
    t.ckpt_fail += e.stats.checkpoints_failed as u64;
    t.demote_failed += e.stats.demote_failed as u64;
    t.demotions += e.stats.demotions as u64;
    let ss = e.store.stats.clone();
    t.relocations += ss.relocations as u64;
    t.segs_unlinked += ss.segments_unlinked as u64;
    t.root_sync_failures += ss.root_sync_failures as u64;
    t.append_sync_failures += ss.append_sync_failures as u64;
    t.write_failures += ss.write_failures as u64;
    if e.stats.live_corrupt > 0 {
        t.live_bad += e.stats.live_corrupt as u64;
        t.first.get_or_insert(format!("seed {seed}: a live read returned Corrupt"));
        if stop_on_first {
            return;
        }
    }
    let log = std::mem::take(&mut e.disk.log);
    let states = check::states(&e.applied);

    let mut clean = e.disk.clean_copy();
    let why = judge(t, recover(&mut clean, cfg.mode, cfg.m), &last_mark(&log), &states);
    if let Some(why) = why {
        t.first.get_or_insert(format!("seed {seed}, restart without a crash: {why}"));
        if stop_on_first {
            return;
        }
    }

    let mut crng = Rng::new(seed ^ 0xC4A5);
    for p in crash_points(&log) {
        t.points += 1;
        let cs = crash_states(&log, p, cfg.order, cfg.budget, &mut crng);
        if cs.first().is_some_and(|c| c.exhaustive) {
            t.exhaustive_points += 1;
        }
        for c in cs {
            let mut d = c.disk;
            if let Some(why) = judge(t, recover(&mut d, cfg.mode, cfg.m), &c.mark, &states) {
                t.first.get_or_insert(format!(
                    "seed {seed}, crash after op {p} of {} ({}): {why}",
                    log.len(),
                    c.choice
                ));
                if stop_on_first {
                    return;
                }
            }
        }
    }
}

fn run_cfg(cfg: &Cfg, seeds: u64, first_seed: u64, stop_on_first: bool) -> Tally {
    let mut t = Tally::default();
    for s in first_seed..first_seed + seeds {
        run_seed(cfg, s, &mut t, stop_on_first);
        if stop_on_first && t.bad() > 0 {
            break;
        }
    }
    t
}

fn args() -> BTreeMap<String, String> {
    let a: Vec<String> = std::env::args().skip(2).collect();
    let mut m = BTreeMap::new();
    let mut i = 0;
    while i < a.len() {
        let k = a[i].trim_start_matches("--").to_string();
        let v = a.get(i + 1).cloned().unwrap_or_default();
        m.insert(k, v);
        i += 2;
    }
    m
}

fn get<'a>(a: &'a BTreeMap<String, String>, k: &str, d: &'a str) -> &'a str {
    a.get(k).map(|s| s.as_str()).unwrap_or(d)
}

fn cfg_from(a: &BTreeMap<String, String>) -> Cfg {
    Cfg {
        mode: parse_mode(get(a, "mode", "ab")),
        aof: parse_aof(get(a, "aof", "always")),
        faults: parse_faults(get(a, "faults", "none")),
        m: Mutants::by_name(get(a, "mutant", "none")).expect("unknown --mutant"),
        policy: if get(a, "policy", "hold") == "reappend" { Policy::Reappend } else { Policy::HoldCold },
        order: if get(a, "order", "ordered") == "weak" { DirOrder::Weak } else { DirOrder::Ordered },
        steps: get(a, "steps", "80").parse().unwrap(),
        budget: get(a, "budget", "12").parse().unwrap(),
        headroom: get(a, "headroom", "1000000").parse().unwrap(),
    }
}

fn print_row(label: &str, cfg: &Cfg, t: &Tally) {
    println!(
        "| {label} | {} | {} | {} | {:?} | {} | {} | {}% | {} | {} | {} | {} | {} | {} | {}/{} |",
        name_mode(cfg.mode),
        name_aof(cfg.aof),
        name_faults(cfg.faults),
        cfg.order,
        t.seeds,
        t.states,
        if t.points == 0 { 0 } else { 100 * t.exhaustive_points / t.points },
        t.ok,
        t.wrong,
        t.missing,
        t.unreadable,
        t.other,
        t.live_bad,
        t.ckpt_ok,
        t.ckpt_ok + t.ckpt_fail
    );
}

fn coverage(t: &Tally) -> String {
    format!(
        "crash points {}, demotions {} (failed {}), relocations {}, segments unlinked {}, write faults {}, append sync failures {}, root sync failures {}",
        t.points, t.demotions, t.demote_failed, t.relocations, t.segs_unlinked, t.write_failures, t.append_sync_failures, t.root_sync_failures
    )
}

fn header() {
    println!("| run | contract | AOF | faults | dir order | seeds | states | crash points enumerated exhaustively | ok | wrong state | missing segment | unreadable | other | live corrupt | checkpoints ok/tried |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
}

fn cmd_crash() {
    let a = args();
    let cfg = cfg_from(&a);
    let seeds = get(&a, "seeds", "8").parse().unwrap();
    let first = get(&a, "seed", "1").parse().unwrap();
    let t = run_cfg(&cfg, seeds, first, false);
    header();
    print_row(get(&a, "mutant", "none"), &cfg, &t);
    println!("\n{}", coverage(&t));
    if let Some(f) = &t.first {
        println!("\nfirst violation: {f}");
    }
}

fn cmd_matrix() {
    let a = args();
    let seeds: u64 = get(&a, "seeds", "8").parse().unwrap();
    let steps: usize = get(&a, "steps", "80").parse().unwrap();
    let budget: usize = get(&a, "budget", "12").parse().unwrap();
    let base = |mode, aof, faults, order| Cfg {
        mode,
        aof,
        faults,
        m: Mutants::default(),
        policy: Policy::HoldCold,
        order,
        steps,
        budget,
        headroom: usize::MAX,
    };
    let aofs = [AofMode::Always, AofMode::Everysec(3), AofMode::Off];
    let kinds = [FaultKind::None, FaultKind::Partial, FaultKind::Sync, FaultKind::SyncLost, FaultKind::DirSync];

    println!("## Correct protocol\n");
    header();
    for mode in [Mode::BOnly, Mode::AB] {
        for aof in aofs {
            for kind in kinds {
                let cfg = base(mode, aof, kind, DirOrder::Ordered);
                let t = run_cfg(&cfg, seeds, 1, false);
                print_row("correct", &cfg, &t);
                if let Some(f) = &t.first {
                    println!("|   first violation: {f} |");
                }
            }
            let cfg = base(mode, aof, FaultKind::None, DirOrder::Weak);
            let t = run_cfg(&cfg, seeds, 1, false);
            print_row("correct", &cfg, &t);
            if let Some(f) = &t.first {
                println!("|   first violation: {f} |");
            }
        }
    }

    println!("\n## Correct protocol, A+B, no promotion headroom (affected extents stay cold)\n");
    header();
    for aof in [AofMode::Always, AofMode::Off] {
        for kind in [FaultKind::Sync, FaultKind::DirSync] {
            let mut cfg = base(Mode::AB, aof, kind, DirOrder::Ordered);
            cfg.headroom = 0;
            let t = run_cfg(&cfg, seeds, 1, false);
            print_row("correct, headroom 0", &cfg, &t);
            if let Some(f) = &t.first {
                println!("|   first violation: {f} |");
            }
        }
    }

    println!("\n## Mutants (negative controls; each run stops at its first violation)\n");
    header();
    let both = [Mode::BOnly, Mode::AB];
    let plans: Vec<(&str, Vec<Mode>, Vec<AofMode>, Vec<FaultKind>)> = vec![
        ("skip_append_sync", vec![Mode::BOnly], vec![AofMode::Always, AofMode::Off], vec![FaultKind::None]),
        ("skip_root_data_sync", vec![Mode::AB], vec![AofMode::Always, AofMode::Off], vec![FaultKind::None]),
        ("skip_root_dir_sync", vec![Mode::AB], vec![AofMode::Always, AofMode::Off], vec![FaultKind::None]),
        ("ignore_failed_segment", vec![Mode::AB], vec![AofMode::Always, AofMode::Off], vec![FaultKind::Sync, FaultKind::SyncLost]),
        ("retry_sync_as_proof", vec![Mode::AB], vec![AofMode::Always, AofMode::Off], vec![FaultKind::Sync, FaultKind::SyncLost]),
        ("short_write_installs", both.to_vec(), vec![AofMode::Always], vec![FaultKind::Partial]),
        ("reclaim_ignores_roots", both.to_vec(), vec![AofMode::Always, AofMode::Off], vec![FaultKind::None]),
        ("retire_before_install_sync", both.to_vec(), vec![AofMode::Always, AofMode::Off], vec![FaultKind::None]),
        ("root_failure_drops_prev", vec![Mode::AB], vec![AofMode::Always, AofMode::Everysec(3)], vec![FaultKind::Sync, FaultKind::SyncLost]),
        ("extent_rule_too_permissive", vec![Mode::AB], vec![AofMode::Always, AofMode::Off], vec![FaultKind::Sync, FaultKind::SyncLost]),
    ];
    for (name, modes, aofs, kinds) in plans {
        for &mode in &modes {
            for &aof in &aofs {
                for &kind in &kinds {
                    for order in [DirOrder::Ordered, DirOrder::Weak] {
                        let mut cfg = base(mode, aof, kind, order);
                        cfg.m = Mutants::by_name(name).unwrap();
                        let t = run_cfg(&cfg, seeds * 3, 1, true);
                        print_row(name, &cfg, &t);
                        if let Some(f) = &t.first {
                            println!("|   killed by: {f} |");
                        }
                        if kind == FaultKind::Sync && (name == "ignore_failed_segment" || name == "extent_rule_too_permissive") {
                            cfg.headroom = 0;
                            let t = run_cfg(&cfg, seeds * 3, 1, true);
                            print_row(&format!("{name}, headroom 0"), &cfg, &t);
                            if let Some(f) = &t.first {
                                println!("|   killed by: {f} |");
                            }
                        }
                    }
                }
            }
        }
    }
}

fn cmd_canaries() {
    println!("| canary | bug? | what | L0 ordered: violating states / states | L0 weak: violating states / states |");
    println!("|---|---|---|---|---|");
    for c in canary::all() {
        let mut cells = Vec::new();
        for order in [DirOrder::Ordered, DirOrder::Weak] {
            let mut d = ModelDisk::new(3);
            if c.needs_sync_fault {
                d.faults.fail_sync_at.push(("f".into(), 1));
            }
            (c.run)(&mut d);
            let mut rng = Rng::new(5);
            let (mut bad, mut total) = (0, 0);
            for p in crash_points(&d.log) {
                for mut s in crash_states(&d.log, p, order, 4096, &mut rng) {
                    total += 1;
                    let lvl = s.mark.lo as u32;
                    if (c.check)(&mut s.disk, lvl).is_err() {
                        bad += 1;
                    }
                }
            }
            cells.push(format!("{bad} / {total}"));
        }
        println!("| {} | {} | {} | {} | {} |", c.name, if c.buggy { "yes" } else { "no (control)" }, c.what, cells[0], cells[1]);
    }
}

fn mark_level(out: &str) -> u32 {
    out.lines().filter_map(|l| l.strip_prefix("MARK ")).filter_map(Mark::decode).last().map(|m| m.lo as u32).unwrap_or(0)
}

fn cmd_l1_canaries() {
    let a = args();
    let work = std::path::PathBuf::from(get(&a, "dir", "/tmp/ab-l1"));
    let exe = std::env::current_exe().unwrap();
    println!("| canary | bug? | L1 kill points | violations |");
    println!("|---|---|---|---|");
    for (i, c) in canary::all().into_iter().enumerate() {
        if c.needs_sync_fault {
            println!("| {} | yes | n/a | can't inject a failed fsync on a real filesystem |", c.name);
            continue;
        }
        let mut probe = ModelDisk::new(1);
        (c.run)(&mut probe);
        let ops = probe.log.iter().filter(|o| !matches!(o, Op::Mark(_))).count() as u64;
        let mut bad = 0;
        for k in 0..=ops {
            let dir = work.join(format!("{}-{k}", c.name));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let out = Command::new(&exe)
                .args(["l1-canary-child", "--dir", dir.to_str().unwrap(), "--case", &i.to_string(), "--exit-after", &k.to_string()])
                .output()
                .unwrap();
            let lvl = mark_level(&String::from_utf8_lossy(&out.stdout));
            let mut d = RealDisk::new(&dir);
            if (c.check)(&mut d, lvl).is_err() {
                bad += 1;
            }
        }
        println!("| {} | {} | {} | {} |", c.name, if c.buggy { "yes" } else { "no" }, ops + 1, bad);
    }
}

fn cmd_l1_canary_child() {
    let a = args();
    let c = canary::all().into_iter().nth(get(&a, "case", "0").parse().unwrap()).unwrap();
    let mut d = RealDisk::new(get(&a, "dir", ""));
    d.print_marks = true;
    d.exit_after = Some(get(&a, "exit-after", "0").parse().unwrap());
    (c.run)(&mut d);
}

fn cfg_args(a: &BTreeMap<String, String>) -> Vec<String> {
    let mut v = Vec::new();
    for k in ["mode", "aof", "mutant", "steps", "seed"] {
        if let Some(x) = a.get(k) {
            v.push(format!("--{k}"));
            v.push(x.clone());
        }
    }
    v
}

fn cmd_l1() {
    let a = args();
    let cfg = cfg_from(&a);
    let seed: u64 = get(&a, "seed", "1").parse().unwrap();
    let points: u64 = get(&a, "points", "200").parse().unwrap();
    let work = std::path::PathBuf::from(get(&a, "dir", "/tmp/ab-l1"));
    let exe = std::env::current_exe().unwrap();

    let mut e = Engine::new(ModelDisk::new(seed), cfg.mode, cfg.aof, cfg.m, cfg.policy, seed);
    run_workload(&mut e, &mut Rng::new(seed), cfg.steps);
    let states = check::states(&e.applied);
    let total = e.disk.log.iter().filter(|o| !matches!(o, Op::Mark(_))).count() as u64;
    let step = (total / points).max(1);

    let mut t = Tally::default();
    let mut k = 0;
    while k <= total {
        let dir = work.join(format!("kill-{k}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut child = cfg_args(&a);
        child.extend(["--dir".into(), dir.to_str().unwrap().into(), "--exit-after".into(), k.to_string()]);
        let out = Command::new(&exe).arg("l1-child").args(&child).output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mark = stdout.lines().filter_map(|l| l.strip_prefix("MARK ")).filter_map(Mark::decode).last().unwrap_or(
            if cfg.aof == AofMode::Off { Mark { lo: 0, hi: 0, only: Some(vec![0]) } } else { Mark::default() },
        );
        let mut d = RealDisk::new(&dir);
        if let Some(why) = judge(&mut t, recover(&mut d, cfg.mode, cfg.m), &mark, &states) {
            t.first.get_or_insert(format!("seed {seed}, exit after op {k} of {total}: {why}"));
        }
        let _ = std::fs::remove_dir_all(&dir);
        k += step;
    }
    t.seeds = 1;
    header();
    print_row(get(&a, "mutant", "none"), &cfg, &t);
    if let Some(f) = &t.first {
        println!("\nfirst violation: {f}");
    }
}

fn cmd_l1_child() {
    let a = args();
    let cfg = cfg_from(&a);
    let seed: u64 = get(&a, "seed", "1").parse().unwrap();
    let mut d = RealDisk::new(get(&a, "dir", ""));
    d.print_marks = true;
    d.exit_after = Some(get(&a, "exit-after", "0").parse().unwrap());
    let mut e = Engine::new(d, cfg.mode, cfg.aof, cfg.m, cfg.policy, seed);
    run_workload(&mut e, &mut Rng::new(seed), cfg.steps);
}

struct Progress {
    first_after_fault: Option<usize>,
    ckpt_ok_after: u32,
    hot_over_budget: usize,
    unreadable: usize,
    refused: u32,
    degraded_at_end: bool,
    restart_ok: bool,
    crash_bad: u64,
    crash_states: u64,
}

/// X01: one failed sync, then rounds of writes and checkpoint attempts. `promote` is how many
/// affected keys the memory headroom lets the engine bring back.
#[derive(Clone, Copy, PartialEq)]
enum Rebuild {
    No,
    /// Replay the retained checkpoint and AOF in a shadow copy; accept a value only if its CRC
    /// matches the slot's.
    Verified,
    /// Negative control: shadow-load the checkpoint alone and accept whatever it holds.
    UnverifiedBaseOnly,
}

/// Rebuilds affected extents that no longer read back, from the files the engine keeps for
/// recovery, while the server runs. Returns (rebuilt, refused).
fn rebuild_from_logs(e: &mut Engine<ModelDisk>, how: Rebuild) -> (usize, usize) {
    let affected = e.store.affected();
    let cold: Vec<(u32, u64)> = e
        .keys
        .iter()
        .filter_map(|(k, v)| match v {
            Val::Cold(id) if affected.contains(id) => Some((*k, *id)),
            _ => None,
        })
        .collect();
    let targets: Vec<(u32, u64)> = cold.into_iter().filter(|(_, id)| e.store.read(&mut e.disk, *id).is_err()).collect();
    if targets.is_empty() || how == Rebuild::No {
        return (0, targets.len());
    }
    let mut copy = e.disk.clean_copy();
    if how == Rebuild::UnverifiedBaseOnly {
        for n in ["aof", "aof.prev"] {
            if copy.exists(n) {
                let _ = copy.unlink(n);
            }
        }
    }
    let Ok(shadow) = recover(&mut copy, e.store.mode, Mutants::default()) else { return (0, targets.len()) };
    let (mut rebuilt, mut refused) = (0, 0);
    for (k, id) in targets {
        let Some(v) = shadow.get(&k) else {
            refused += 1;
            continue;
        };
        if how == Rebuild::Verified && record_crc(id, v) != e.store.slots[&id].crc {
            refused += 1;
            continue;
        }
        match e.store.append_forced(&mut e.disk, v) {
            Ok(nid) => {
                e.keys.insert(k, Val::Cold(nid));
                e.store.release(id);
                rebuilt += 1;
            }
            Err(_) => refused += 1,
        }
    }
    (rebuilt, refused)
}

fn progress_scenario(mode: Mode, policy: Policy, lose: bool, promote: usize, shared_aof: bool, seed: u64) -> Progress {
    progress_with(mode, policy, lose, promote, shared_aof, seed, AofMode::Everysec(4), Rebuild::No)
}

#[allow(clippy::too_many_arguments)]
fn progress_with(mode: Mode, policy: Policy, lose: bool, promote: usize, shared_aof: bool, seed: u64, aof: AofMode, rebuild: Rebuild) -> Progress {
    const N: u32 = 16;
    let mut disk = ModelDisk::new(seed);
    disk.faults.lose_on_failed_sync = lose;
    let mut e = Engine::new(disk, mode, aof, Mutants::default(), policy, seed);
    let mut rng = Rng::new(seed);
    for k in 0..N {
        let v = value(&mut rng, k as usize, k);
        e.write(LOp::Set(k, v));
    }
    e.tick();
    e.checkpoint().expect("first checkpoint");
    if rebuild != Rebuild::No {
        // So the checkpoint alone holds an older value than the one each key was demoted with.
        for k in 0..N {
            let v = value(&mut rng, 50 + k as usize, k);
            e.write(LOp::Set(k, v));
        }
        e.tick();
    }

    let seg_syncs = e.disk.count_syncs("store/");
    let aof_syncs = e.disk.count_syncs("aof");
    e.disk.faults.fail_sync_at.push(("store/".into(), seg_syncs + 1));
    if shared_aof {
        e.disk.faults.fail_sync_at.push(("aof".into(), aof_syncs + 1));
    }
    for k in 0..N {
        e.demote(k);
    }
    let hot_after_demotion = e.hot_keys();
    e.tick();
    e.promote_budget = promote;
    let mut first = None;
    let mut ok_after = 0;
    if e.checkpoint().is_ok() {
        first = Some(0);
        ok_after += 1;
    }
    e.bring_home();
    for round in 1..=8 {
        for j in 0..2u32 {
            let k = N + round as u32 * 2 + j;
            let v = value(&mut rng, 100 + round * 2 + j as usize, k);
            e.write(LOp::Set(k, v));
        }
        e.tick();
        if e.checkpoint().is_ok() {
            ok_after += 1;
            first.get_or_insert(round);
        }
        e.bring_home();
        rebuild_from_logs(&mut e, rebuild);
    }

    let unreadable = e.unreadable_keys();
    let log = std::mem::take(&mut e.disk.log);
    let states = check::states(&e.applied);
    let mut clean = e.disk.clean_copy();
    let mut t = Tally::default();
    let restart_ok = judge(&mut t, recover(&mut clean, mode, Mutants::default()), &last_mark(&log), &states).is_none();
    let mut t = Tally::default();
    let mut crng = Rng::new(seed ^ 77);
    for p in crash_points(&log) {
        for c in crash_states(&log, p, DirOrder::Ordered, 12, &mut crng) {
            let mut d = c.disk;
            judge(&mut t, recover(&mut d, mode, Mutants::default()), &c.mark, &states);
        }
    }
    Progress {
        first_after_fault: first,
        ckpt_ok_after: ok_after,
        hot_over_budget: hot_after_demotion,
        unreadable,
        refused: e.stats.refused_writes,
        degraded_at_end: e.store.degraded,
        restart_ok,
        crash_bad: t.bad(),
        crash_states: t.states,
    }
}

fn cmd_progress() {
    println!("| contract | policy | device after failed sync | promotion headroom | AOF shares the failing device | first successful checkpoint after the fault (round) | successful checkpoints in 9 attempts | keys left hot by failed demotion | keys unreadable at end | writes refused (MISCONF) | degraded at end | restart recovers allowed state | crash states violating / tried |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for mode in [Mode::BOnly, Mode::AB] {
        let policies: &[Policy] = if mode == Mode::AB { &[Policy::HoldCold, Policy::Reappend] } else { &[Policy::HoldCold] };
        for &policy in policies {
            for lose in [false, true] {
                for promote in [16usize, 4] {
                    if mode == Mode::BOnly && promote == 4 {
                        continue;
                    }
                    for shared in [false, true] {
                        let p = progress_scenario(mode, policy, lose, promote, shared, 11);
                        println!(
                            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} / {} |",
                            name_mode(mode),
                            if mode == Mode::BOnly { "n/a" } else if policy == Policy::HoldCold { "DR rules (hold cold)" } else { "re-append" },
                            if lose { "bytes lost" } else { "bytes still readable" },
                            if mode == Mode::BOnly { "n/a".to_string() } else { format!("{promote} of 16") },
                            if shared { "yes" } else { "no" },
                            p.first_after_fault.map(|r| r.to_string()).unwrap_or("never".into()),
                            p.ckpt_ok_after,
                            if mode == Mode::BOnly { p.hot_over_budget } else { 0 },
                            p.unreadable,
                            p.refused,
                            p.degraded_at_end,
                            p.restart_ok,
                            p.crash_bad,
                            p.crash_states
                        );
                    }
                }
            }
        }
    }
}

fn cmd_rebuild() {
    println!("| AOF | live rebuild | first successful checkpoint after the fault (round) | successful checkpoints in 9 attempts | keys unreadable at end | writes refused (MISCONF) | restart recovers allowed state | crash states violating / tried |");
    println!("|---|---|---|---|---|---|---|---|");
    let rows = [
        (AofMode::Everysec(4), Rebuild::No, "none"),
        (AofMode::Everysec(4), Rebuild::Verified, "checkpoint + AOF replay, CRC-checked"),
        (AofMode::Everysec(4), Rebuild::UnverifiedBaseOnly, "negative control: checkpoint only, unchecked"),
        (AofMode::Off, Rebuild::Verified, "checkpoint only (no AOF), CRC-checked"),
    ];
    for (aof, how, label) in rows {
        for shared in [false, true] {
            if aof == AofMode::Off && shared {
                continue;
            }
            let p = progress_with(Mode::AB, Policy::Reappend, true, 4, shared, 11, aof, how);
            println!(
                "| {}{} | {label} | {} | {} | {} | {} | {} | {} / {} |",
                name_aof(aof),
                if shared { " (shares the failing device)" } else { "" },
                p.first_after_fault.map(|r| r.to_string()).unwrap_or("never".into()),
                p.ckpt_ok_after,
                p.unreadable,
                p.refused,
                p.restart_ok,
                p.crash_bad,
                p.crash_states
            );
        }
    }
}

/// Crashes during recovery: recover from a crash state, then crash at every step of that
/// recovery and recover again. Every result must still be allowed by the first crash's promise.
fn cmd_recovery_crash() {
    let a = args();
    let cfg = cfg_from(&a);
    let seeds: u64 = get(&a, "seeds", "10").parse().unwrap();
    let stride: usize = get(&a, "stride", "5").parse().unwrap();
    let mut t = Tally::default();
    let mut recoveries_with_ops = 0u64;
    for seed in 1..=seeds {
        let mut disk = ModelDisk::new(seed);
        disk.faults = faults(cfg.faults);
        let mut e = Engine::new(disk, cfg.mode, cfg.aof, cfg.m, cfg.policy, seed);
        run_workload(&mut e, &mut Rng::new(seed), cfg.steps);
        let log = std::mem::take(&mut e.disk.log);
        let states = check::states(&e.applied);
        let mut crng = Rng::new(seed ^ 0xC4A5);
        for p in crash_points(&log).into_iter().step_by(stride) {
            for c in crash_states(&log, p, cfg.order, 4, &mut crng) {
                let mut d = c.disk;
                if recover(&mut d, cfg.mode, cfg.m).is_err() {
                    continue;
                }
                if d.log.len() > d.base_len {
                    recoveries_with_ops += 1;
                }
                for q in crash_points_from(&d.log, d.base_len) {
                    t.points += 1;
                    let cs = crash_states(&d.log, q, cfg.order, cfg.budget, &mut crng);
                    if cs.first().is_some_and(|c| c.exhaustive) {
                        t.exhaustive_points += 1;
                    }
                    for c2 in cs {
                        let mut d2 = c2.disk;
                        if let Some(why) = judge(&mut t, recover(&mut d2, cfg.mode, cfg.m), &c.mark, &states) {
                            t.first.get_or_insert(format!("seed {seed}, crash after op {p}, then after recovery op {q}: {why}"));
                        }
                    }
                }
            }
        }
        t.seeds += 1;
    }
    header();
    print_row("crash during recovery", &cfg, &t);
    println!("\nfirst recoveries that changed files: {recoveries_with_ops}");
    if let Some(f) = &t.first {
        println!("\nfirst violation: {f}");
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("canaries") => cmd_canaries(),
        Some("l1-canaries") => cmd_l1_canaries(),
        Some("l1-canary-child") => cmd_l1_canary_child(),
        Some("crash") => cmd_crash(),
        Some("matrix") => cmd_matrix(),
        Some("progress") => cmd_progress(),
        Some("rebuild") => cmd_rebuild(),
        Some("recovery-crash") => cmd_recovery_crash(),
        Some("l1") => cmd_l1(),
        Some("l1-child") => cmd_l1_child(),
        _ => eprintln!("usage: ab canaries | l1-canaries --dir D | crash [--mode ab|bonly --aof always|everysec|off --faults none|partial|sync|synclost --mutant NAME --order ordered|weak --seeds N --seed S --steps N --budget N --policy hold|reappend] | matrix [--seeds N] | progress | l1 --dir D [crash options] --points N"),
    }
}
