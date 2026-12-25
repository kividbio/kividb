"""Analyses results from run-pipeline.sh, one results directory per filesystem and profile.

Usage: python3 -I analyze-pipeline.py work/matrix/linux-bench/results/<run> [more runs] > work/analysis.md

For each cell and contract (bgroup, bpipe, ab): throughput, append p99, durable p99, device bytes per
payload byte and records per sync, from valid runs only; and the ratios bpipe/ab, bgroup/ab and
bpipe/bgroup paired within each repeat. A results directory whose provenance doesn't match this
package, or that is incomplete, gets its tables but no readings. Standard library only.
"""
import json
import os
import statistics as st
import sys
from collections import defaultdict

SOURCE_SHA256 = {
    "616628cbfc41aa8d61019d4aa21449088ae133b23135bfaa4228fdcda821e0a8": "matrix",
    "b82486945eb96ad54a45ea8a978c56d34a7b03e4b46cab65917e08d1a4594940": "factors",
}
ROWS = {"matrix": 18, "factors": 27}
REPEATS = 5
MIN_VALID_PAIRS = 3
# The run settings run-pipeline.sh uses, as config.txt records them.
EXPECTED = {"profile": "targeted", "io": "direct", "repeats": "5", "duration": "10", "warmup": "3", "max_gib": "64",
            "prealloc": "no", "block_warmup": "1", "quiesce_s": "60", "force_busy": "no"}
RUN_OPTIONS = {"--profile", "--io", "--repeats", "--max-gib", "--target"}
CONTRACTS = ("bgroup", "bpipe", "ab")
RATIOS = (("bpipe", "ab"), ("bgroup", "ab"), ("bpipe", "bgroup"))


def config(path):
    out, repeated = {}, set()
    f = os.path.join(path, "config.txt")
    if not os.path.exists(f):
        return out, repeated
    with open(f) as lines:
        for line in lines:
            parts = line.split()
            if parts and all("=" in p for p in parts):
                pairs = [p.split("=", 1) for p in parts]
            elif "=" in line:
                pairs = [line.rstrip("\n").split("=", 1)]
            else:
                continue
            for k, v in pairs:
                if k in out:
                    repeated.add(k)
                out.setdefault(k, v)
    return out, repeated


def built_here(path, cfg):
    """Whether run-pipeline.sh recorded a build from the checked sources for this directory."""
    side = path.rstrip("/") + ".provenance"
    if not os.path.exists(side):
        return False
    with open(side) as f:
        rec = dict(line.rstrip("\n").split("=", 1) for line in f if "=" in line)
    return (rec.get("built_from_scratch") == "yes" and rec.get("source_sha256") == cfg.get("source_sha256")
            and rec.get("bench_binary_sha256") == cfg.get("bench_binary_sha256"))


def provenance(path, cfg, repeated, runs):
    """The profile this directory ran, and anything that keeps it from counting."""
    profile = SOURCE_SHA256.get(cfg.get("source_sha256"))
    problems = [] if profile else [f"source_sha256 is {cfg.get('source_sha256')}, not this package's"]
    problems += [f"{k}={cfg.get(k)}, expected {v}" for k, v in EXPECTED.items() if cfg.get(k) != v]
    problems += [f"config.txt records {k} more than once" for k in sorted(repeated)]
    if cfg.get("fstype") not in ("ext4", "xfs"):
        problems.append(f"fstype={cfg.get('fstype')}, expected ext4 or xfs")
    if "command" not in cfg:
        problems.append("config.txt has no command line")
    extra = sorted({t for t in cfg.get("command", "").split() if t.startswith("--") and t not in RUN_OPTIONS})
    if extra:
        problems.append(f"run.sh ran with extra options: {' '.join(extra)}")
    if not built_here(path, cfg):
        problems.append("no matching .provenance record: not built and run by run-pipeline.sh")
    if profile:
        want = ROWS[profile] * REPEATS
        keys = {cell(r) + (r["contract"], rep(r)) for r in runs}
        if len(runs) != want or len(keys) != want:
            problems.append(f"{len(runs)} runs ({len(keys)} distinct), expected {want}: incomplete")
    return profile, problems


def space(r):
    if r.get("grow"):
        return "grow"
    if r.get("recycle"):
        return "recycle"
    return "prealloc" if r.get("prealloc") else "no"


def cell(r):
    o = r["offered_appends_per_s"]
    rate = 0 if o in (None, "closed") else int(float(o))
    return (r["value"], r["producers"], r["depth"], r["group"], space(r), rate)


def cell_name(c):
    value, p, d, group, sp, rate = c
    return f"{value // 1024} KiB, {p}x{d}, cap {group}, {sp}, {f'{rate:,}/s' if rate else 'closed'}"


def rep(r):
    return int(r["label"].rsplit("-rep", 1)[1])


def why_invalid(r):
    why = [n for n, f in (("truncated", r["truncated"]), ("unfinished", r["unfinished_at_end"]), ("failed", r.get("failure"))) if f]
    resident = r.get("segment_pages_resident_fraction")
    if r["io"] != "direct" or not (isinstance(resident, (int, float)) and resident <= 0.01):
        why.append("not direct I/O")
    if r["contract"] == "ab":
        if not (r["not_durable_at_end"] == 0 and r["unsynced_bytes_max"] <= 2 * r["bg_flush_mib"] * 2**20 and r["roots"] >= 1 and r["flushes"] > 0):
            why.append(f"A+B flush fell behind (unsynced max {r['unsynced_bytes_max'] / 2**20:,.0f} MiB, never synced {r['not_durable_at_end']:,})")
    elif r.get("acks_before_durable") != 0 or not r.get("acks_checked_batches"):
        why.append(f"acknowledgements not covered by a sync: {r.get('acks_before_durable')}, batches checked {r.get('acks_checked_batches')}")
    if r.get("recycle_misses"):
        why.append(f"{r['recycle_misses']} segments not reused")
    return why


def med(xs):
    xs = [x for x in xs if x is not None]
    return st.median(xs) if xs else None


def cv(xs):
    return 100 * st.stdev(xs) / st.mean(xs) if len(xs) > 1 and st.mean(xs) else 0.0


def fmt(x, spec=",.0f", none="n/a"):
    return none if x is None else format(x, spec)


def ratio_text(r):
    if r is None:
        return "-"
    return f"{r['median']:.2f} ({r['min']:.2f}-{r['max']:.2f}, {r['n']} of {REPEATS})"


def order(c):
    return (c[5], c[0], c[1] * c[2], c[1], c[3], c[4])


def analyse(path):
    cfg, repeated = config(path)
    with open(os.path.join(path, "runs.jsonl")) as f:
        runs = [json.loads(line) for line in f]
    profile, problems = provenance(path, cfg, repeated, runs)
    fs = cfg.get("fstype", "?")
    print(f"\n## {fs}, {profile or 'unknown profile'}: {os.path.basename(path.rstrip('/'))}\n")
    print(f"- Device `{cfg.get('device')}`, mount options `{cfg.get('mount_options')}`, {len(runs)} runs")
    print(f"- Built by `{cfg.get('rustc', 'n/a')}`, bench binary sha256 `{cfg.get('bench_binary_sha256', 'n/a')}`")
    print("- Provenance: " + ("matches this package" if not problems else "; ".join(problems)))
    for r in runs:
        r["_why"] = why_invalid(r)
    bad = [r for r in runs if r["_why"]]
    print(f"- Invalid runs: {len(bad)} of {len(runs)}")
    for r in bad:
        print(f"  - `{r['label']}`: {'; '.join(r['_why'])}")

    cells = defaultdict(lambda: defaultdict(list))
    by = defaultdict(dict)
    for r in runs:
        cells[cell(r)][r["contract"]].append(r)
        by[cell(r) + (rep(r),)][r["contract"]] = r

    print("\n### Per cell and contract (medians of valid runs)\n")
    print("| Cell | Contract | Valid | Appends/s (min-max) | CV % | Append p99 ms | Durable p99 ms | Device B per payload B | Records per sync |")
    print("|---|---|---|---|---|---|---|---|---|")
    readings = {}
    for c in sorted(cells, key=order):
        for contract in CONTRACTS:
            rs = cells[c].get(contract, [])
            if not rs:
                continue
            ok = [r for r in rs if not r["_why"]]
            aps = [r["appends_per_s"] for r in ok]
            m = lambda f: med(f(r) for r in ok)
            print(f"| {cell_name(c)} | {contract} | {len(ok)} of {len(rs)} | "
                  f"{fmt(med(aps))} ({fmt(min(aps) if aps else None)}-{fmt(max(aps) if aps else None)}) | {cv(aps):.0f} | "
                  f"{fmt(m(lambda r: r['ack_ns']['p99'] / 1e6), '.3f')} | {fmt(m(lambda r: r['durable_ns']['p99'] / 1e6), '.3f')} | "
                  f"{fmt(m(lambda r: r['device_bytes_per_payload_byte']), '.2f')} | {fmt(m(lambda r: r['appends'] / max(r['syncs'], 1)), ',.0f')} |")
        if c[5]:
            continue
        for a, b in RATIOS:
            pairs = [v for k, v in by.items() if k[:6] == c and a in v and b in v]
            valid = [v[a]["appends_per_s"] / v[b]["appends_per_s"] for v in pairs if not v[a]["_why"] and not v[b]["_why"]]
            if len(valid) >= MIN_VALID_PAIRS:
                readings[(c, a, b)] = {"median": st.median(valid), "min": min(valid), "max": max(valid), "n": len(valid)}

    print("\n### Ratios of appends/s, paired within each repeat\n")
    print(f"Median of valid pairs (min-max, pairs); at least {MIN_VALID_PAIRS} of {REPEATS} pairs. Open-loop cells are for latency only.\n")
    print("| Cell | bpipe / ab | bgroup / ab | bpipe / bgroup |")
    print("|---|---|---|---|")
    for c in sorted(cells, key=order):
        row = [ratio_text(readings.get((c, a, b))) for a, b in RATIOS]
        if any(x != "-" for x in row):
            print(f"| {cell_name(c)} | {' | '.join(row)} |")
    return fs, profile, problems, readings


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    print("# Group-commit results")
    summary = [analyse(p) for p in sys.argv[1:]]
    print("\n## Readings\n")
    for fs, profile, problems, readings in summary:
        if problems:
            print(f"- **{fs} ({profile or 'unknown'}): no reading.** {'; '.join(problems)}. Its tables are diagnostics only.")
            continue
        lines = [(c, r) for (c, a, b), r in readings.items()
                 if (a, b) == ("bpipe", "ab") and (profile == "matrix" or (c[1], c[2]) == (16, 256))]
        for c, r in sorted(lines, key=lambda x: order(x[0])):
            print(f"- {fs}, {cell_name(c)}: pipelined group sync / A+B = {ratio_text(r)}")
        cells_wanted = ROWS["matrix"] // len(CONTRACTS)
        if profile == "matrix" and len(lines) < cells_wanted:
            print(f"- {fs}: {cells_wanted - len(lines)} of {cells_wanted} cells have fewer than {MIN_VALID_PAIRS} valid pairs: no reading for them")
        if profile == "factors":
            print(f"- {fs}: at 16x8, compare bgroup at cap 128 with bpipe at cap 64 in the per-cell table, to separate a larger sync group from pipelining")


if __name__ == "__main__":
    main()
