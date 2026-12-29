"""Aggregate the bare-metal session into all.csv, tables.md, summary.json and cpu.csv.

    python aggregate.py <unpacked-client-results-dir> <unpacked-server-vmstat-dir> <out-dir>

Labels: kividb130 = 1.3.0 with --threads 32; kividb130d = 1.3.0 with its default worker count; kividb122 = 1.2.2 with --threads 32.
CPU: from `vmstat 5` on each machine during each round; the figure is the mean of 100-idle over the samples that are above half of that machine's peak sample
(the measurement windows; the load phase and the gaps between scenarios are left out).
"""
import csv, glob, json, os, statistics, sys

res, vm, out = sys.argv[1:4]
rows = []
for path in sorted(glob.glob(os.path.join(res, "*", "summary.csv"))):
    rows += list(csv.DictReader(open(path)))
cols = list(rows[0].keys())
with open(os.path.join(out, "all.csv"), "w", newline="") as f:
    w = csv.DictWriter(f, cols, lineterminator="\n"); w.writeheader(); w.writerows(rows)
eng = lambda l: l.rsplit("-r", 1)[0]
rnd = lambda l: int(l.rsplit("-r", 1)[1])
cells = {}
for r in rows:
    cells.setdefault((eng(r["label"]), r["pipeline"], r["workload"]), []).append(r)
def stat(e, p, wl, field):
    return [float(r[field]) for r in sorted(cells.get((e, p, wl), []), key=lambda r: rnd(r["label"])) if r[field]]
M = lambda v: f"{v/1e6:.2f}M"
engines = [("kividb130", "1.3.0, 32 workers"), ("kividb122", "1.2.2, 32 workers"), ("kividb130d", "1.3.0, default workers")]
scen = [("GET, pipeline 16", "16", "0:1"), ("SET, pipeline 16", "16", "1:0"),
        ("GET, no pipelining", "1", "0:1"), ("SET, no pipelining", "1", "1:0")]
lat = [("p50", "p50_ms"), ("p99", "p99_ms"), ("p99.9", "p99_9_ms")]
summary = {}
L = ["### Ops/s per round\n", "| scenario | build | r1 | r2 | r3 | r4 |", "|---|---|---:|---:|---:|---:|"]
for name, p, wl in scen:
    for e, lab in engines:
        v = stat(e, p, wl, "ops_per_sec")
        L.append(f"| {name} | {lab} | " + " | ".join(M(x) for x in v) + " |")
L += ["", "### Ops/s, median and range (4 rounds)\n", "| scenario | " + " | ".join(l for _, l in engines) + " | 1.3.0 vs 1.2.2 (median) | 1.3.0 default vs 1.2.2 |", "|---|" + "---:|" * (len(engines) + 2)]
for name, p, wl in scen:
    med = {}; cellsout = []
    for e, lab in engines:
        v = stat(e, p, wl, "ops_per_sec"); med[e] = statistics.median(v)
        spread = 100 * (max(v) - min(v)) / statistics.median(v)
        cellsout.append(f"{M(med[e])} ({M(min(v))}-{M(max(v))}, spread {spread:.1f}%)")
        summary.setdefault(name, {})[e] = {"median": med[e], "min": min(v), "max": max(v), "spread_pct": spread, "rounds": v}
    d1 = 100 * (med["kividb130"] / med["kividb122"] - 1); d2 = 100 * (med["kividb130d"] / med["kividb122"] - 1)
    summary[name]["delta_130_vs_122_pct"] = d1; summary[name]["delta_130default_vs_122_pct"] = d2
    L.append(f"| {name} | " + " | ".join(cellsout) + f" | {d1:+.1f}% | {d2:+.1f}% |")
L += ["", "### Latency (ms), median of 4 rounds, pipeline 16 and no pipelining\n", "| scenario | metric | " + " | ".join(l for _, l in engines) + " | 1.3.0 vs 1.2.2 |", "|---|---|" + "---:|" * (len(engines) + 1)]
for name, p, wl in scen:
    for ln, f in lat:
        med = {e: statistics.median(stat(e, p, wl, f)) for e, _ in engines}
        for e, _ in engines:
            v = stat(e, p, wl, f)
            summary[name].setdefault(e, {})[f] = {"median": med[e], "min": min(v), "max": max(v)}
        L.append(f"| {name} | {ln} | " + " | ".join(f"{med[e]:.3f} ({min(stat(e,p,wl,f)):.3f}-{max(stat(e,p,wl,f)):.3f})" for e, _ in engines)
                 + f" | {100*(med['kividb130']/med['kividb122']-1):+.1f}% |")
mem = {e: statistics.mean(stat(e, "16", "0:1", "bytes_per_key")) for e, _ in engines}
L += ["", "### Bytes a key (10M keys of 100 B), mean of 4 rounds\n", "| " + " | ".join(l for _, l in engines) + " |", "|" + "---:|" * len(engines),
      "| " + " | ".join(f"{mem[e]:.1f}" for e, _ in engines) + " |"]
summary["bytes_per_key"] = mem

# CPU
def cpu(path):
    us = []
    for line in open(path, errors="replace"):
        t = line.split()
        if len(t) >= 15 and t[0].isdigit():
            idle = int(t[14]); busy = 100 - idle
            us.append(busy)
    act = [x for x in us if x > 0.5 * max(us or [0])]
    return (statistics.mean(act), max(us)) if act else (0.0, max(us or [0]))
crow = []
for lab in sorted({r["label"] for r in rows}):
    c = cpu(os.path.join(res, "results", lab + ".vmstat")) if os.path.exists(os.path.join(res, "results", lab + ".vmstat")) else cpu(os.path.join(res, lab + ".vmstat"))
    s = cpu(os.path.join(vm, "srvvm", f"srv-{lab}.vmstat")) if os.path.exists(os.path.join(vm, "srvvm", f"srv-{lab}.vmstat")) else (0, 0)
    crow.append((lab, c[0], c[1], s[0], s[1]))
with open(os.path.join(out, "cpu.csv"), "w", newline="") as f:
    w = csv.writer(f, lineterminator="\n"); w.writerow(["label", "client_busy_mean", "client_busy_max", "server_busy_mean", "server_busy_max"])
    for r in sorted(set(crow)): w.writerow([r[0]] + [f"{x:.1f}" for x in r[1:]])
L += ["", "### CPU busy % during the measurement windows (64 vCPU machines; load generator is not pinned, server is on cores 0-31)\n",
      "| build | client mean | client max | server mean | server max |", "|---|---:|---:|---:|---:|"]
for e, lab in engines:
    rs = [r for r in crow if eng(r[0]) == e]
    L.append(f"| {lab} | " + " | ".join(f"{statistics.mean(r[i] for r in rs):.1f}" for i in (1, 2, 3, 4)) + " |")
open(os.path.join(out, "tables.md"), "w").write("\n".join(L) + "\n")
json.dump(summary, open(os.path.join(out, "summary.json"), "w"), indent=1)
print("\n".join(L))
