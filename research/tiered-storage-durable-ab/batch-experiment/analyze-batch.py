"""Analyses large-batch results from run-batch.sh, one results directory per filesystem.

Usage: python3 -I analyze-batch.py work/linux-bench/results/<ext4 run> work/linux-bench/results/<xfs run> > work/analysis.md

Applies the rules in README.md: A+B validity, R paired within each repeat, the write/sync split
with mean sync time from raw/*/syncs.csv, the device-bound check, the per-record cost fit and
the load-generator check. Standard library only.
"""
import csv
import json
import os
import statistics as st
import sys
from collections import defaultdict

WORK_SOURCE_SHA256 = "eaf82ee3912335f2287207b6d4dcc621f24fc0ed249ed9a122932911f271676a"
REPEATS = 5
MIN_VALID_PAIRS = 3
# The profile's run settings, as config.txt records them.
EXPECTED = {"duration": "10", "warmup": "3", "max_gib": "64", "prealloc": "no", "block_warmup": "1", "quiesce_s": "60"}
CAPS = (64, 256, 1024)
VALUES = (1024, 4096)


def config(path):
    out = {}
    f = os.path.join(path, "config.txt")
    if not os.path.exists(f):
        return out
    with open(f) as lines:
        for line in lines:
            parts = line.split()
            if parts and all("=" in p for p in parts):
                for p in parts:
                    out.setdefault(*p.split("=", 1))
            elif "=" in line:
                k, v = line.rstrip("\n").split("=", 1)
                out.setdefault(k, v)
    return out


def offered(r):
    o = r["offered_appends_per_s"]
    return 0 if o in (None, "closed") else int(float(o))


def rep(r):
    return int(r["label"].rsplit("-rep", 1)[1])


def cell(r):
    return (r["value"], r["producers"], r["depth"], r["group"], offered(r))


def cell_name(c):
    value, p, d, group, rate = c
    return f"{value // 1024} KiB, {p}x{d}, cap {group}, {f'{rate:,}/s' if rate else 'closed'}"


def valid_ab(r):
    return (r["not_durable_at_end"] == 0 and r["unsynced_bytes_max"] <= 2 * r["bg_flush_mib"] * 2**20
            and r["roots"] >= 1 and r["flushes"] > 0)


def mean_sync_ns(path, r):
    # Mean, not p50: the sync tail is part of group sync's cost.
    f = os.path.join(path, "raw", r["label"], "syncs.csv")
    if not os.path.exists(f):
        return None
    w0, w1 = r["warmup_s"] * 1e9, (r["warmup_s"] + r["duration_s"]) * 1e9
    with open(f) as rows:
        d = [int(x["end_ns"]) - int(x["start_ns"]) for x in csv.DictReader(rows) if w0 <= int(x["start_ns"]) < w1]
    return st.mean(d) if d else None


def med(xs):
    xs = [x for x in xs if x is not None]
    return st.median(xs) if xs else None


def cv(xs):
    return 100 * st.stdev(xs) / st.mean(xs) if len(xs) > 1 and st.mean(xs) else 0.0


def fmt(x, spec=",.0f", none="n/a"):
    return none if x is None else format(x, spec)


def solve3(a, b):
    m = [row[:] + [v] for row, v in zip(a, b)]
    for i in range(3):
        p = max(range(i, 3), key=lambda k: abs(m[k][i]))
        m[i], m[p] = m[p], m[i]
        if abs(m[i][i]) < 1e-30:
            return None
        for k in range(3):
            if k != i:
                f = m[k][i] / m[i][i]
                m[k] = [x - f * y for x, y in zip(m[k], m[i])]
    return [m[i][3] / m[i][i] for i in range(3)]


def provenance_problems(cfg):
    # A missing key counts as a mismatch, so an incomplete config.txt blocks the reading.
    problems = []
    if cfg.get("source_sha256") != WORK_SOURCE_SHA256:
        problems.append(f"source_sha256 is {cfg.get('source_sha256')}, expected {WORK_SOURCE_SHA256}")
    if cfg.get("profile") != "targeted" or cfg.get("io") != "direct":
        problems.append(f"profile={cfg.get('profile')} io={cfg.get('io')}, expected targeted and direct")
    if cfg.get("repeats") != str(REPEATS):
        problems.append(f"repeats={cfg.get('repeats')}, expected {REPEATS}")
    for k, v in EXPECTED.items():
        if cfg.get(k) != v:
            problems.append(f"{k}={cfg.get(k)}, expected {v}")
    if cfg.get("force_busy") != "no":
        problems.append(f"force_busy={cfg.get('force_busy')} (load at start {cfg.get('load_at_start')}), expected no")
    return problems


def analyse(path):
    cfg = config(path)
    with open(os.path.join(path, "runs.jsonl")) as f:
        runs = [json.loads(line) for line in f]
    fs = cfg.get("fstype", "?")
    print(f"\n## {fs}: {os.path.basename(path.rstrip('/'))}\n")

    problems = provenance_problems(cfg)
    print(f"- Device `{cfg.get('device')}`, mount options `{cfg.get('mount_options')}`, {len(runs)} runs, "
          f"commit `{cfg.get('git_commit', 'n/a')}`, rustc `{cfg.get('rustc', 'n/a')}`")
    print("- Provenance: " + ("matches this package" if not problems else "; ".join(problems)))

    bad = []
    for r in runs:
        why = [n for n, f in (("truncated", r["truncated"]), ("early ack", r["acks_before_durable"]),
                              ("unfinished", r["unfinished_at_end"])) if f]
        if r["contract"] == "ab" and not valid_ab(r):
            why.append(f"A+B flush fell behind (unsynced max {r['unsynced_bytes_max'] / 2**20:,.0f} MiB, "
                       f"never synced {r['not_durable_at_end']:,})")
        if r["io"] != "direct" or (r["segment_pages_resident_fraction"] or 0) > 0.01:
            why.append("not direct I/O")
        r["_why"] = why
        if why:
            bad.append((r["label"], why))
    print(f"- Invalid runs: {len(bad)} of {len(runs)}")
    for label, why in bad:
        print(f"  - `{label}`: {'; '.join(why)}")
    print("\nEverything below uses valid runs only, except the load-generator check.")

    by = defaultdict(dict)
    cells = defaultdict(list)
    groups = defaultdict(list)
    for r in runs:
        k = (r["contract"],) + cell(r)
        by[cell(r) + (rep(r),)][r["contract"]] = r
        cells[k].append(r)
        r["_mean_sync"] = mean_sync_ns(path, r) if r["contract"] == "bgroup" else None
        if not r["_why"]:
            groups[k].append(r)

    print("\n### Closed loop: medians of repeats\n")
    print("| Contract | Cell | Valid runs | Appends/s (min-max) | CV % | Batch p50/p99 | records/write | queued mean / outstanding | "
          "Append p50/p95/p99 ms | Durable p50/p95/p99 ms | Syncs/s | Sync mean ms | Write per batch ms | MB/s | Device B per payload B | CPU cores | RSS MB |")
    print("|" + "---|" * 17)
    split = {}
    for k in sorted(cells, key=lambda k: (k[1], k[2] * k[3], k[4], k[0])):
        if k[5]:
            continue
        rs = groups.get(k)
        if not rs:
            print(f"| {k[0]} | {cell_name(k[1:])} | 0 of {len(cells[k])} |" + " |" * 15)
            continue
        aps = [r["appends_per_s"] for r in rs]
        m = lambda f: med(f(r) for r in rs)
        ms = lambda f, p: m(lambda r: r[f][p] / 1e6)
        if k[0] == "bgroup":
            sync = m(lambda r: r["_mean_sync"])
            write = m(lambda r: 1e9 / r["syncs_per_s"] - r["_mean_sync"] if r["_mean_sync"] and r["syncs_per_s"] else None)
        else:
            sync = None
            write = m(lambda r: 1e9 * r["records_per_write"] / r["appends_per_s"])
        split[k] = (sync, write)
        print(f"| {k[0]} | {cell_name(k[1:])} | {len(rs)} of {len(cells[k])} | {st.median(aps):,.0f} ({min(aps):,.0f}-{max(aps):,.0f}) | {cv(aps):.0f} | "
              f"{m(lambda r: r['batch_records']['p50']):.0f}/{m(lambda r: r['batch_records']['p99']):.0f} | "
              f"{m(lambda r: r['records_per_write']):,.0f} | {m(lambda r: r['queued_mean']):,.0f} / {k[2] * k[3]:,} | "
              f"{ms('ack_ns', 'p50'):.2f}/{ms('ack_ns', 'p95'):.2f}/{ms('ack_ns', 'p99'):.2f} | "
              f"{ms('durable_ns', 'p50'):.2f}/{ms('durable_ns', 'p95'):.2f}/{ms('durable_ns', 'p99'):.2f} | "
              f"{m(lambda r: r['syncs_per_s']):,.0f} | {fmt(sync and sync / 1e6, '.3f')} | {fmt(write and write / 1e6, '.3f')} | "
              f"{m(lambda r: r['payload_mb_per_s']):,.0f} | {fmt(m(lambda r: r['device_bytes_per_payload_byte']), '.2f')} | "
              f"{m(lambda r: r['cpu_cores']):.2f} | {m(lambda r: r['maxrss']) / 1024:.0f} |")

    print("\n### Load generator (closed loop)\n")
    starved = [f"{k[0]} {cell_name(k[1:])}" for k, rs in cells.items()
               if not k[5] and med(r["records_per_write"] for r in rs) < 0.99 * k[4]]
    print("Saturated in every closed-loop cell (records/write at least 0.99 of the cap)." if not starved else
          "Not saturated: " + "; ".join(starved) + ". Their throughput is limited by the producers, not the contract.")

    print("\n### R = group sync / A+B appends/s, paired within each repeat\n")
    print("| Cell | R per repeat (* = a run of the pair is invalid) | Median R, valid pairs | Valid pairs |")
    print("|---|---|---|---|")
    medians = {}
    for c in sorted({k[:5] for k in by}):
        if c[4]:
            continue
        rs, valid = [], []
        for rp in range(1, int(cfg.get("repeats", REPEATS)) + 1):
            v = by.get(c + (rp,), {})
            if "ab" in v and "bgroup" in v:
                r = v["bgroup"]["appends_per_s"] / v["ab"]["appends_per_s"]
                ok = not v["ab"]["_why"] and not v["bgroup"]["_why"]
                rs.append(f"{r:.2f}{'' if ok else '*'}")
                if ok:
                    valid.append(r)
        medians[c] = st.median(valid) if len(valid) >= MIN_VALID_PAIRS else None
        print(f"| {cell_name(c)} | {' '.join(rs)} | {fmt(medians[c], '.2f', f'fewer than {MIN_VALID_PAIRS} valid')} | {len(valid)} of {len(rs)} |")
    print("\nA cell with few valid pairs needs the invalid-run list above: usually A+B's flush fell behind.")

    print("\n### Device-bound check (A+B MB/s, closed loop, 16x128)\n")
    print("| Cap | 1 KiB | 4 KiB | Reading |")
    print("|---|---|---|---|")
    for cap in CAPS:
        mb = [med(r["payload_mb_per_s"] for r in groups.get(("ab", v, 16, 128, cap, 0), [])) for v in VALUES]
        same = None not in mb and abs(mb[1] - mb[0]) <= 0.1 * max(mb)
        print(f"| {cap} | {fmt(mb[0])} | {fmt(mb[1])} | "
              f"{'device-bound: an R near 1 here says nothing about sync cost' if same else 'not device-bound'} |")

    rows = []
    for v in VALUES:
        for cap in CAPS:
            sw = split.get(("ab", v, 16, 128, cap, 0))
            if sw and sw[1]:
                rows.append((cap, cap * v, sw[1]))
    print("\n### A+B write time per batch: t = a + n * c_rec + bytes * c_byte\n")
    fit = None
    if len(rows) >= 4:
        x = [(1.0, n, b) for n, b, _ in rows]
        a = [[sum(p[i] * p[j] for p in x) for j in range(3)] for i in range(3)]
        b = [sum(p[i] * t for p, (_, _, t) in zip(x, rows)) for i in range(3)]
        fit = solve3(a, b)
    if fit:
        print(f"a = {fit[0] / 1e3:.1f} us per batch, c_rec = {fit[1]:.1f} ns per record, c_byte = {fit[2]:.3f} ns per byte "
              f"(over {len(rows)} cells). A cost per record rather than per batch raises R at large caps.")
        if min(fit) < 0:
            print("A negative coefficient means the cells are too noisy for this fit; don't use it.")
    else:
        print("Not enough valid A+B cells to fit.")

    print("\n### Open loop\n")
    print("| Contract | Cell | Achieved/s, median | Overloaded runs | Append p50/p95/p99 ms | Durable p50/p95/p99 ms | Unsynced max MiB |")
    print("|---|---|---|---|---|---|---|")
    for k in sorted(groups, key=lambda k: (k[5], k[0])):
        if not k[5]:
            continue
        rs = groups[k]
        ms = lambda f, p: med(r[f][p] / 1e6 for r in rs)
        print(f"| {k[0]} | {cell_name(k[1:])} | {med(r['appends_per_s'] for r in rs):,.0f} | "
              f"{sum(1 for r in rs if r['overloaded'])} of {len(rs)} | "
              f"{ms('ack_ns', 'p50'):.2f}/{ms('ack_ns', 'p95'):.2f}/{ms('ack_ns', 'p99'):.2f} | "
              f"{ms('durable_ns', 'p50'):.2f}/{ms('durable_ns', 'p95'):.2f}/{ms('durable_ns', 'p99'):.2f} | "
              f"{med(r['unsynced_bytes_max'] for r in rs) / 2**20:,.0f} |")
    print("\nAn overloaded contract can't sustain that rate; its latency is a lower bound, not a comparison.")
    return medians.get((1024, 16, 128, 1024, 0)), medians.get((4096, 16, 128, 1024, 0)), problems


def reading(r):
    if r is None:
        return f"no reading: fewer than {MIN_VALID_PAIRS} valid pairs"
    if r >= 0.85:
        return "throughput no longer separates the contracts"
    if r >= 0.7:
        return "A+B keeps a modest lead"
    return "A+B keeps a large lead (the cap-64 reading stands)"


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    print("# Large-batch results")
    summary = [(config(p).get("fstype", "?"), analyse(p)) for p in sys.argv[1:]]
    print("\n## Readings at cap 1,024 (median paired R, valid pairs only)\n")
    print("| Filesystem | 1 KiB | Reading | 4 KiB | Reading |")
    print("|---|---|---|---|---|")
    for fs, (r1, r4, problems) in summary:
        if problems:
            print(f"| {fs} | - | no reading: provenance doesn't match this package | - | no reading: provenance doesn't match this package |")
        else:
            print(f"| {fs} | {fmt(r1, '.2f')} | {reading(r1)} | {fmt(r4, '.2f')} | {reading(r4)} |")
    for fs, (_, _, problems) in summary:
        if problems:
            print(f"\n{fs} blocked: {'; '.join(problems)}. Its tables above are diagnostics only.")
    bands = {reading(r1) for _, (r1, _, problems) in summary if r1 is not None and not problems}
    if len(bands) > 1:
        print("\n**At 1 KiB the filesystems land in different bands.** Report both: the deployment filesystem decides.")
    print("A+B's figure is an upper bound (no backpressure) and group sync's a lower bound (not pipelined).")


if __name__ == "__main__":
    main()
