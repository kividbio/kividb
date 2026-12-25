"""Analyses results from run-followup.sh, one results directory per filesystem, device, profile and attempt.

Usage: python3 -I analyze-followup.py work/reuse/linux-bench/results/<run> [more runs] > work/reuse-analysis.md

It applies the published analysis's rules, imported from ../pipeline-experiment/analyze-pipeline.py
after its hash is checked: which runs are valid, the build record, the run settings. It adds:
- the exact set of configurations and repeats the profile defines;
- the device records, with what is known about its write cache and where from;
- sync calls and device flushes; for the adaptive profile, its contract, switching and changing load;
- every directory as its own attempt on its own device;
- the predeclared choice of a method, which refuses when a required comparison is missing or attempts disagree.

A directory whose provenance doesn't match, or that is incomplete, gets its tables but no readings.
Standard library only.
"""
import hashlib
import importlib.util
import json
import os
import statistics as st
import sys
from collections import Counter, defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
PUBLISHED = os.path.join(HERE, os.pardir, "pipeline-experiment", "analyze-pipeline.py")
PUBLISHED_SHA256 = "8fcaa313101dea41a3dc224f90d2fa08b7db365546921a83cb30eb979a55b205"


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def published():
    if sha256(PUBLISHED) != PUBLISHED_SHA256:
        sys.exit(f"{PUBLISHED} differs from the published analysis")
    spec = importlib.util.spec_from_file_location("analyze_pipeline", PUBLISHED)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


ap = published()
SOURCE_SHA256 = {
    "e1df2c205fe4ee93db13616996e552053461a8c308828544f59a51687db26f6f": "reuse",
    "832e0d7328ee6074e8fbac937154820ecaf62135bd46bb485d3ae0d12a05621d": "adaptive",
}
# The profile files those work trees were built from.
PROFILE_SHA256 = {
    "reuse": "8a3cdbe2e4262037af7c4eb10857f83f9585efba8d549350e89fde7a4b61b10f",
    "adaptive": "21222848709205659b801d294dd9bd84ff8b060c0610ee890dcabd1bf9a21518",
}
CONTRACTS = ("bgroup", "bpipe", "badapt", "ab")
RATIOS = {
    "reuse": (("bpipe", "ab"), ("bgroup", "ab"), ("bpipe", "bgroup")),
    "adaptive": (("bpipe", "ab"), ("bgroup", "ab"), ("bpipe", "bgroup"), ("badapt", "ab"), ("badapt", "bgroup"),
                 ("badapt", "bpipe"), ("badapt", "best")),
}
FILESYSTEMS = ("ext4", "xfs")
POLICY = {"write back": "the kernel sends flush and FUA requests", "write through": "the kernel sends no flush or FUA requests"}
SPACE = {"-": "no", "no": "no", "yes": "prealloc", "grow": "grow", "recycle": "recycle"}


def profile_rows(profile):
    """The selected profile's rows, or None if its file isn't the one the source hash was built from."""
    path = os.path.join(HERE, f"{profile}.tsv")
    if not os.path.exists(path) or sha256(path) != PROFILE_SHA256[profile]:
        return None
    with open(path) as f:
        return [line.split() for line in f if line.strip() and not line.startswith("#")]


def row_key(row):
    """A profile row as the configuration a run of it reports."""
    contract, value, producers, depth, group, root_ms, bg, queue, rate, pa, bgms = row
    d = max(int(x) for x in depth.split(":"))
    return (contract, int(value), int(producers), d, depth if ":" in depth else "", int(group), int(root_ms), int(bg),
            int(queue) or int(producers) * d, int(float(rate)), SPACE[pa], int(bgms))


def run_key(r):
    o = r["offered_appends_per_s"]
    rate = 0 if o in (None, "closed") else int(float(o))
    return (r["contract"], r["value"], r["producers"], r["depth"], r.get("depth_schedule", ""), r["group"], r["root_ms"],
            r["bg_flush_mib"], r["queue"], rate, ap.space(r), r.get("bg_flush_ms", 0))


def key_cell(k):
    return (k[1], k[2], k[3], k[4], k[5], k[10], k[9])


def key_text(k):
    contract, value, p, d, sched, group, root_ms, bg, queue, rate, space, bgms = k[:12]
    load = f"{p}x({sched})" if sched else f"{p}x{d}"
    text = f"{contract} {value} B {load} cap {group} root {root_ms} ms flush {bg} MiB/{bgms} ms queue {queue} {space} {rate or 'closed'}"
    return text + (f" rep {k[12]}" if len(k) > 12 else "")


def matrix_problems(profile, runs):
    """Every configuration and repeat the profile defines, each run exactly once, and nothing else."""
    rows = profile_rows(profile)
    if rows is None:
        return [f"{profile}.tsv differs from the profile its source hash was built from"]
    want = Counter(row_key(row) + (rep,) for row in rows for rep in range(1, ap.REPEATS + 1))
    got, unreadable = Counter(), 0
    for r in runs:
        try:
            got[run_key(r) + (ap.rep(r),)] += 1
        except (KeyError, ValueError, IndexError, TypeError):
            unreadable += 1
    problems = []
    missing = sorted(want - got)
    unexpected = sorted(k for k in got if k not in want)
    repeated = sorted(k for k, n in got.items() if n > 1)
    if unreadable:
        problems.append(f"{unreadable} runs without a readable configuration")
    if missing:
        problems.append(f"{len(missing)} runs of the profile missing, such as {key_text(missing[0])}")
    if unexpected:
        problems.append(f"{sum(got[k] for k in unexpected)} runs not in the profile, such as {key_text(unexpected[0])}")
    if repeated:
        problems.append(f"{len(repeated)} configurations run more than once, such as {key_text(repeated[0])}")
    return problems


def record(path, suffix):
    """The key=value lines of a device record next to a results directory, or {}."""
    f = path.rstrip("/") + suffix
    if not os.path.exists(f):
        return {}
    out = {}
    with open(f) as lines:
        for line in lines:
            if line.startswith("#") or not line.strip():
                break
            if "=" in line:
                k, v = line.rstrip("\n").split("=", 1)
                out.setdefault(k, v)
    return out


def identity(path, dev):
    """Host, device name, model and firmware: which drive a directory ran on."""
    host = os.path.basename(path.rstrip("/")).rsplit("-", 1)[0]
    model = dev.get("nvme_mn") or dev.get("model") or "n/a"
    firmware = dev.get("nvme_fr") or dev.get("firmware") or "n/a"
    return f"{host}:{dev.get('device', '?')} ({model}, firmware {firmware})"


def bit0(v):
    try:
        return int(v.split()[0], 0) & 1
    except (AttributeError, IndexError, ValueError):
        return None


def cache_facts(dev, root, runs):
    """The four things known about the write cache, each from its own source, and any contradiction."""
    notes = []
    if root and root.get("device") != dev.get("device"):
        notes.append(f"the root record names {root.get('device')}, not {dev.get('device')}: ignored")
        root = {}
    policy = dev.get("queue_write_cache")
    if not dev.get("device", "").startswith("nvme"):
        vwc = feature = "not an NVMe device"
    else:
        nvme = root if root.get("nvme_vwc") else dev
        vwc = {1: "present", 0: "absent"}.get(bit0(nvme.get("nvme_vwc")), "unverified (no root record)")
        feature = {1: "enabled", 0: "disabled"}.get(bit0(nvme.get("nvme_vwc_feature")), "unverified (no root record)")
    rates = [r["device_flushes_in_window"] / r["duration_s"] for r in runs
             if r["contract"] != "ab" and not r["_why"] and isinstance(r.get("device_flushes_in_window"), int)]
    flushes = "not reported" if not rates else "none" if not sum(rates) else f"{st.median(rates):,.0f} a second (median of valid B runs)"
    issues = []
    if policy == "write through" and rates and sum(rates):
        issues.append("the block layer reports write through, yet flush requests were counted")
    if policy == "write back" and rates and not sum(rates):
        issues.append("the block layer reports write back, yet no flush request was counted")
    if vwc == "present" and feature == "enabled" and policy == "write through":
        issues.append("the drive reports an enabled volatile write cache, but the block layer sends it no flushes")
    if policy == "write back" and (vwc == "absent" or feature == "disabled"):
        issues.append("the block layer sends flushes to a drive that reports no enabled volatile write cache")
    if issues:
        state = "contradictory: " + "; ".join(issues)
    elif "unverified" in vwc or "unverified" in feature:
        state = "unverified: the NVMe cache needs a root record"
    else:
        state = "consistent"
    return {"policy": policy, "vwc": vwc, "feature": feature, "flushes": flushes, "state": state, "notes": notes}


def cell(r):
    return key_cell(run_key(r))


def cell_name(c):
    value, p, d, sched, group, sp, rate = c
    load = f"{p}x({sched.replace(':', '/')} changing)" if sched else f"{p}x{d}"
    return f"{value // 1024} KiB, {load}, cap {group}, {sp}, {f'{rate:,}/s' if rate else 'closed'}"


def order(c):
    return (c[6], c[3] != "", c[0], c[1] * c[2], c[1], c[4], c[5])


def provenance(path, cfg, repeated, runs, dev):
    """The profile this directory ran, and anything that keeps it from counting."""
    profile = SOURCE_SHA256.get(cfg.get("source_sha256"))
    problems = [] if profile else [f"source_sha256 is {cfg.get('source_sha256')}, not this package's"]
    problems += [f"{k}={cfg.get(k)}, expected {v}" for k, v in ap.EXPECTED.items() if cfg.get(k) != v]
    problems += [f"config.txt records {k} more than once" for k in sorted(repeated)]
    if cfg.get("fstype") not in FILESYSTEMS:
        problems.append(f"fstype={cfg.get('fstype')}, expected ext4 or xfs")
    if "command" not in cfg:
        problems.append("config.txt has no command line")
    extra = sorted({t for t in cfg.get("command", "").split() if t.startswith("--") and t not in ap.RUN_OPTIONS})
    if extra:
        problems.append(f"run.sh ran with extra options: {' '.join(extra)}")
    if not ap.built_here(path, cfg):
        problems.append("no matching .provenance record: not built and run by run-followup.sh")
    if not dev:
        problems.append("no .device-before.txt record from run-followup.sh")
    elif dev.get("queue_write_cache") not in POLICY:
        problems.append(f"the device record has no write-cache state ({dev.get('queue_write_cache')})")
    if dev and dev.get("device") != cfg.get("device"):
        problems.append(f"the device record names {dev.get('device')}, but the runs read the counters of {cfg.get('device')}")
    if profile:
        problems += matrix_problems(profile, runs)
    return profile, problems


def per(r, k):
    v = r.get(k)
    return None if v is None else v / r["duration_s"]


def ratio(a, b):
    return None if a is None or b is None or not b else a / b


def flush_per_call(r):
    return ratio(r.get("device_flushes_in_window"), r.get("sync_calls_in_window"))


def flush_ms(r):
    return ratio(r.get("device_flush_ms_in_window"), r.get("device_flushes_in_window"))


def switches_per_s(r):
    return None if r.get("adaptive_switches") is None else r["adaptive_switches"] / r["duration_s"]


def plain_share(r):
    p, q = r.get("adaptive_plain_batches"), r.get("adaptive_pipelined_batches")
    return None if p is None or not (p + q) else 100 * p / (p + q)


def ratio_text(x):
    if x is None:
        return "-"
    return f"{x['median']:.2f} ({x['min']:.2f}-{x['max']:.2f}, {x['n']} of {ap.REPEATS})"


def paired(by, c, a, b):
    """appends/s of a over b, paired within each repeat; b may be "best" (the faster of bgroup and bpipe)."""
    vals = []
    for k, v in by.items():
        if k[:7] != c or a not in v:
            continue
        if b == "best":
            fixed = [v[x] for x in ("bgroup", "bpipe") if x in v]
            if len(fixed) < 2 or any(x["_why"] for x in fixed):
                continue
            base = max(x["appends_per_s"] for x in fixed)
        elif b in v and not v[b]["_why"]:
            base = v[b]["appends_per_s"]
        else:
            continue
        if not v[a]["_why"] and base:
            vals.append(v[a]["appends_per_s"] / base)
    if len(vals) < ap.MIN_VALID_PAIRS:
        return None
    return {"median": st.median(vals), "min": min(vals), "max": max(vals), "n": len(vals)}


def verdict(x):
    """Every valid pair on one side of 1.0, or not."""
    if x is None:
        return "too few pairs"
    if x["min"] > 1.0:
        return "higher in every pair"
    if x["max"] < 1.0:
        return "lower in every pair"
    return "no clear difference"


def analyse(path):
    cfg, repeated = ap.config(path)
    with open(os.path.join(path, "runs.jsonl")) as f:
        runs = [json.loads(line) for line in f]
    dev = record(path, ".device-before.txt")
    profile, problems = provenance(path, cfg, repeated, runs, dev)
    fs = cfg.get("fstype", "?")
    for r in runs:
        r["_why"] = ap.why_invalid(r)
    facts = cache_facts(dev, record(path, ".device-root.txt"), runs)
    device = identity(path, dev)
    attempt = os.path.basename(path.rstrip("/"))
    print(f"\n## {fs}, block layer {facts['policy']}, {profile or 'unknown profile'}: {attempt}\n")
    print(f"- Device {device}, kernel `{dev.get('kernel', 'n/a')}`, mount options `{cfg.get('mount_options')}`, {len(runs)} runs")
    print(f"- Write cache, each fact from its own source:")
    print(f"  - block layer (`queue/write_cache`): `{facts['policy']}`" + (f": {POLICY[facts['policy']]}" if facts["policy"] in POLICY else ""))
    print(f"  - NVMe volatile write cache (`vwc` bit 0): {facts['vwc']}")
    print(f"  - its current state (feature 0x06): {facts['feature']}")
    print(f"  - device flush requests counted: {facts['flushes']}")
    print(f"  - together: {facts['state']}" + "".join(f"; {n}" for n in facts["notes"]))
    print(f"- Built by `{cfg.get('rustc', 'n/a')}`, bench binary sha256 `{cfg.get('bench_binary_sha256', 'n/a')}`")
    print("- Provenance: " + ("matches this package" if not problems else "; ".join(problems)))
    bad = [r for r in runs if r["_why"]]
    print(f"- Invalid runs: {len(bad)} of {len(runs)}")
    for r in bad:
        print(f"  - `{r['label']}`: {'; '.join(r['_why'])}")

    cells = defaultdict(lambda: defaultdict(list))
    by = defaultdict(dict)
    for r in runs:
        try:
            c = cell(r)
        except (KeyError, ValueError, TypeError):
            continue
        cells[c][r["contract"]].append(r)
        by[c + (ap.rep(r),)][r["contract"]] = r
    rows = [(c, contract, cells[c][contract]) for c in sorted(cells, key=order) for contract in CONTRACTS if cells[c].get(contract)]

    def m(rs, f):
        return ap.med(f(r) for r in rs if not r["_why"])

    print("\n### Throughput and latency (medians of valid runs)\n")
    print("| Cell | Contract | Valid | Appends/s (min-max) | CV % | Append p99 ms | Append p99.9 ms | Durable p99 ms | CPU us per append | Device B per payload B |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    for c, contract, rs in rows:
        aps = [r["appends_per_s"] for r in rs if not r["_why"]]
        print(f"| {cell_name(c)} | {contract} | {len(aps)} of {len(rs)} | {ap.fmt(ap.med(aps))} "
              f"({ap.fmt(min(aps) if aps else None)}-{ap.fmt(max(aps) if aps else None)}) | {ap.cv(aps):.0f} | "
              f"{ap.fmt(m(rs, lambda r: r['ack_ns']['p99'] / 1e6), '.3f')} | {ap.fmt(m(rs, lambda r: r['ack_ns']['p999'] / 1e6), '.3f')} | "
              f"{ap.fmt(m(rs, lambda r: r['durable_ns']['p99'] / 1e6), '.3f')} | {ap.fmt(m(rs, lambda r: r['cpu_us_per_append']), '.2f')} | "
              f"{ap.fmt(m(rs, lambda r: r['device_bytes_per_payload_byte']), '.2f')} |")

    print("\n### Syncs, batches and device flushes (medians of valid runs)\n")
    print("Segment syncs are the contract's own fdatasync calls; sync calls are every fsync and fdatasync the bench made "
          "(directories and checkpoints too); device flushes are flush requests the block layer counted for the whole device, "
          "from any process. n/a means not reported (no device counter, or a kernel without flush counters), never zero.\n")
    print("| Cell | Contract | Segment syncs/s | Sync p50 / p99 us | Records per write | Records per sync | Queued max | Unsynced max KiB | Sync calls/s | Device flushes/s | Flushes per sync call | Flush ms |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    for c, contract, rs in rows:
        print(f"| {cell_name(c)} | {contract} | {ap.fmt(m(rs, lambda r: r['syncs_per_s']))} | "
              f"{ap.fmt(m(rs, lambda r: r['sync_ns']['p50'] / 1e3))} / {ap.fmt(m(rs, lambda r: r['sync_ns']['p99'] / 1e3))} | "
              f"{ap.fmt(m(rs, lambda r: r['records_per_write']), '.1f')} | {ap.fmt(m(rs, lambda r: r['appends'] / max(r['syncs'], 1)), '.1f')} | "
              f"{ap.fmt(m(rs, lambda r: r['queued_max']))} | {ap.fmt(m(rs, lambda r: r['unsynced_bytes_max'] / 1024))} | "
              f"{ap.fmt(m(rs, lambda r: per(r, 'sync_calls_in_window')))} | {ap.fmt(m(rs, lambda r: per(r, 'device_flushes_in_window')))} | "
              f"{ap.fmt(m(rs, flush_per_call), '.2f')} | {ap.fmt(m(rs, flush_ms), '.3f')} |")

    adaptive = [(c, rs) for c, contract, rs in rows if contract == "badapt"]
    if adaptive:
        print("\n### Adaptive group sync: how it ran (medians of valid runs)\n")
        print("| Cell | Plain batches % | Switches/s | Plain wait p99 us |")
        print("|---|---|---|---|")
        for c, rs in adaptive:
            print(f"| {cell_name(c)} | {ap.fmt(m(rs, plain_share), '.1f')} | {ap.fmt(m(rs, switches_per_s), ',.1f')} | "
                  f"{ap.fmt(m(rs, lambda r: r['adaptive_wait_ns']['p99'] / 1e3))} |")

    readings = {}
    pairs = RATIOS.get(profile, RATIOS["reuse"])
    for c in sorted(cells, key=order):
        if c[6]:
            continue
        for a, b in pairs:
            if any(a in v and (b in v or b == "best") for k, v in by.items() if k[:7] == c):
                readings[(c, a, b)] = paired(by, c, a, b)
    print("\n### Ratios of appends/s, paired within each repeat\n")
    print(f"Median of valid pairs (min-max, pairs); at least {ap.MIN_VALID_PAIRS} of {ap.REPEATS} pairs. "
          "\"best\" is the faster of bgroup and bpipe in the same repeat.\n")
    print("| Cell | " + " | ".join(f"{a} / {b}" for a, b in pairs) + " |")
    print("|---|" + "---|" * len(pairs))
    for c in sorted(cells, key=order):
        row = [ratio_text(readings.get((c, a, b))) for a, b in pairs]
        if any(x != "-" for x in row):
            print(f"| {cell_name(c)} | {' | '.join(row)} |")
    p999 = {(c, contract): m(rs, lambda r: r["ack_ns"]["p999"]) for c, contract, rs in rows}
    checker = all(r.get("acks_before_durable") == 0 and r.get("acks_checked_batches") for r in runs if r["contract"] == "badapt")
    return {"path": path, "attempt": attempt, "fs": fs, "profile": profile, "problems": problems, "device": device,
            "facts": facts, "readings": readings, "p999": p999, "badapt_checked": checker,
            "has_badapt": any(r["contract"] == "badapt" for r in runs)}


def required_cells():
    """The six fixed cells every decision needs, and the changing load adaptive needs; None if a profile file changed."""
    reuse, adaptive = profile_rows("reuse"), profile_rows("adaptive")
    if reuse is None or adaptive is None:
        return None, None
    fixed = sorted({key_cell(row_key(r)) for r in reuse}, key=order)
    changing = sorted({key_cell(row_key(r)) for r in adaptive if ":" in r[3]}, key=order)
    return fixed, changing


def combine(attempts, c, a, b):
    """The verdict all attempts with a reading agree on; (None, why) if none has one or they disagree."""
    found = {verdict(x["readings"][(c, a, b)]): x["attempt"] for x in attempts if (c, a, b) in x["readings"]}
    found.pop("too few pairs", None)
    if not found:
        return None, f"no {a}/{b} verdict for {cell_name(c)}"
    if len(found) > 1:
        return None, f"attempts disagree on {a}/{b} for {cell_name(c)}: " + ", ".join(f"{v} in {k}" for v, k in sorted(found.items()))
    return next(iter(found)), None


def adaptive_holds(attempts, fixed, changing):
    """Rule 3's conditions for adaptive group sync: (True, None), or (False, why)."""
    if not any(x["has_badapt"] for x in attempts):
        return False, "was not run (reuse profile only)"
    for fs in FILESYSTEMS:
        on = [x for x in attempts if x["fs"] == fs]
        for c in fixed:
            v, why = combine(on, c, "badapt", "best")
            if v is None:
                return False, f"can't be judged: {fs}, {why}"
            if v == "lower in every pair":
                return False, f"is below the faster fixed method in every pair at {fs}, {cell_name(c)}"
        for c in changing:
            for b in ("bgroup", "bpipe"):
                v, why = combine(on, c, "badapt", b)
                if v is None:
                    return False, f"can't be judged: {fs}, {why}"
                if v == "lower in every pair":
                    return False, f"is below {b} in every pair under the changing load on {fs}"
    if not all(x["badapt_checked"] for x in attempts if x["has_badapt"]):
        return False, "had a run that failed the event checker"
    for x in attempts:
        if not x["has_badapt"]:
            continue
        for c in fixed:
            ad, g, p = (x["p999"].get((c, k)) for k in ("badapt", "bgroup", "bpipe"))
            if None in (ad, g, p):
                return False, f"can't be judged: no append p99.9 for every method at {x['fs']}, {cell_name(c)} in {x['attempt']}"
            if ad > max(g, p):
                return False, f"has a higher median append p99.9 than both fixed methods at {x['fs']}, {cell_name(c)}"
    return True, None


def decide(attempts):
    """The README's predeclared rules for one device: (method, why), or (None, what is missing or conflicting)."""
    fixed, changing = required_cells()
    if fixed is None:
        return None, "a profile file differs from the one its source hash was built from"
    gaps, verdicts = [], {}
    for fs in FILESYSTEMS:
        on = [x for x in attempts if x["fs"] == fs]
        if not on:
            gaps.append(f"no valid {fs} results")
            continue
        for c in fixed:
            v, why = combine(on, c, "bpipe", "bgroup")
            if v is None:
                gaps.append(f"{fs}, {why}")
            else:
                verdicts[(fs, c)] = v
    if gaps:
        return None, "; ".join(gaps)
    lower = [k for k, v in verdicts.items() if v == "lower in every pair"]
    higher = [k for k, v in verdicts.items() if v == "higher in every pair"]
    if not lower and not higher:
        return "bgroup", "rule 2: no clear difference between bpipe and bgroup in any cell, so the simpler method"
    if not lower:
        return "bpipe", "rule 2: bpipe is never below bgroup in every pair"
    if not higher:
        return "bgroup", "rule 2: bpipe is never above bgroup in every pair"
    ok, why = adaptive_holds(attempts, fixed, changing)
    if ok:
        return "badapt", "rule 3: the fixed methods split, and adaptive group sync meets every condition"

    def worst(keys, invert):
        vals = [x["readings"][(c, "bpipe", "bgroup")]["median"] for fs, c in keys for x in attempts
                if x["fs"] == fs and x["readings"].get((c, "bpipe", "bgroup"))]
        return min(1 / v if invert else v for v in vals)
    method = "bpipe" if worst(lower, False) > worst(higher, True) else "bgroup"
    return method, f"rule 3: the fixed methods split and adaptive group sync {why}, so the method whose worst cell is better"


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    print("# Group-commit follow-up results")
    summary = [analyse(p) for p in sys.argv[1:]]
    valid = [x for x in summary if not x["problems"]]
    print("\n## Readings\n")
    for x in summary:
        if x["problems"]:
            print(f"- **{x['fs']}, {x['device']}, {x['attempt']} ({x['profile'] or 'unknown'}): no reading.** "
                  f"{'; '.join(x['problems'])}. Its tables are diagnostics only.")
            continue
        for (c, a, b), r in sorted(x["readings"].items(), key=lambda kv: (order(kv[0][0]), kv[0][1:])):
            if (a, b) in (("bpipe", "bgroup"), ("badapt", "best")):
                print(f"- {x['fs']}, {x['device']}, {x['attempt']}, {cell_name(c)}: {a} / {b} = {ratio_text(r)}, {verdict(r)}")
    if not valid:
        print("\n## Choice of a method\n\nNo recommendation: no directory has a reading.")
        return
    print("\n## Decision inputs\n")
    print("Every valid directory is its own column, retries and other devices included. A cell decides only if every "
          "attempt on that device and filesystem with a verdict gives the same one (README.md, \"Choosing a method\").\n")
    cols = sorted(valid, key=lambda x: (x["device"], x["fs"], x["attempt"]))
    cells = sorted({k[0] for x in valid for k in x["readings"]}, key=order)
    print("| Cell | Comparison | " + " | ".join(f"{x['fs']}, {x['device']}, {x['attempt']}" for x in cols) + " |")
    print("|---|---|" + "---|" * len(cols))
    for c in cells:
        for a, b in (("bpipe", "bgroup"), ("badapt", "best"), ("badapt", "bgroup"), ("badapt", "bpipe")):
            if not any((c, a, b) in x["readings"] for x in cols):
                continue
            if (a, b) in (("badapt", "bgroup"), ("badapt", "bpipe")) and not c[3]:
                continue
            print(f"| {cell_name(c)} | {a} / {b} | " + " | ".join(
                verdict(x["readings"][(c, a, b)]) if (c, a, b) in x["readings"] else "-" for x in cols) + " |")
    print("\n## Choice of a method\n")
    by_device = defaultdict(list)
    for x in valid:
        by_device[x["device"]].append(x)
    choices = {}
    for device, attempts in sorted(by_device.items()):
        method, why = decide(attempts)
        choices[device] = method
        states = sorted({f"{x['fs']}: {x['facts']['state']}" for x in attempts})
        print(f"- **{device}:** " + (f"{method} ({why})." if method else f"no recommendation: {why}.")
              + f" Attempts: {', '.join(sorted(x['attempt'] for x in attempts))}. Write cache: {'; '.join(states)}.")
    if None in choices.values():
        print("- **Overall: no recommendation.** A device lacks a required comparison, or its attempts disagree.")
    elif len(set(choices.values())) > 1:
        print("- **Overall: the choice differs by device** (rule 5); report each.")
    else:
        print(f"- **Overall: {next(iter(choices.values()))}** on every device measured. Whether it is close enough to A+B is the maintainer's decision (rule 4).")


if __name__ == "__main__":
    main()
