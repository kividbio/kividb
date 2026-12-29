"""Aggregate the Azure D32s_v5 session into all.csv, tables.md, summary.json and cpu.csv.

    python aggregate.py <unpacked-client-results-dir> <unpacked-server-vmstat-dir> <out-dir>

<client-results-dir> holds <label>-r<round>/summary.csv and <label>-r<round>.vmstat (client); <server-vmstat-dir>
holds srvvm/srv-<label>-r<round>.vmstat. CPU is the mean of 100 - idle over the vmstat samples above half of
that machine's peak sample (the measurement windows; the load phase and the gaps between scenarios are left out).
"""
import csv, glob, json, os, statistics, sys

res, vm, out = sys.argv[1:4]
ENG = [
    ("kividb130", "KiviDB 1.3.0, `--threads 32`"),
    ("kividb130d", "KiviDB 1.3.0, default workers (30)"),
    ("kividb122", "KiviDB 1.2.2, `--threads 32`"),
    ("kividb122d", "KiviDB 1.2.2, default workers (30)"),
    ("dragonfly", "Dragonfly 2.0.2, 32 proactor threads"),
    ("redis", "Redis 8.10.3, 32 io-threads"),
    ("rediscluster", "Redis 8.10.3 Cluster, 32 primaries"),
    ("valkey", "Valkey 9.1.3, 32 io-threads"),
    ("garnet", "Garnet 2.2.5, own thread pool"),
]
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
    out_ = []
    for r in sorted(cells.get((e, p, wl), []), key=lambda r: rnd(r["label"])):
        try:
            out_.append(float(r[field]))
        except ValueError:
            pass
    return out_
M = lambda v: f"{v/1e6:.2f}M"
scen = [("GET, pipeline 16", "16", "0:1"), ("SET, pipeline 16", "16", "1:0"),
        ("GET, no pipelining", "1", "0:1"), ("SET, no pipelining", "1", "1:0")]
present = [(e, l) for e, l in ENG if any(k[0] == e for k in cells)]
nr = max(rnd(r["label"]) for r in rows)
summary = {}
L = ["### Ops/s, median and range of the rounds\n", "| engine | " + " | ".join(n for n, _, _ in scen) + " |", "|---|" + "---:|" * len(scen)]
for e, lab in present:
    cellsout = []
    for name, p, wl in scen:
        v = stat(e, p, wl, "ops_per_sec")
        if not v:
            cellsout.append("-"); continue
        med = statistics.median(v)
        summary.setdefault(name, {})[e] = {"median": med, "min": min(v), "max": max(v), "rounds": v}
        cellsout.append(f"{M(med)} ({M(min(v))}-{M(max(v))})")
    L.append(f"| {lab} | " + " | ".join(cellsout) + " |")
L += ["", f"### Ops/s per round ({nr} rounds)\n", "| scenario | engine | " + " | ".join(f"r{i}" for i in range(1, nr + 1)) + " |", "|---|---|" + "---:|" * nr]
for name, p, wl in scen:
    for e, lab in present:
        L.append(f"| {name} | {lab} | " + " | ".join(M(x) for x in stat(e, p, wl, "ops_per_sec")) + " |")
L += ["", "### Latency (ms), median of the rounds: p50 / p99 / p99.9\n", "| engine | " + " | ".join(n for n, _, _ in scen) + " |", "|---|" + "---:|" * len(scen)]
for e, lab in present:
    cellsout = []
    for name, p, wl in scen:
        vals = []
        for f in ("p50_ms", "p99_ms", "p99_9_ms"):
            v = stat(e, p, wl, f)
            vals.append(statistics.median(v) if v else float("nan"))
            summary.setdefault(name, {}).setdefault(e, {})[f] = {"median": vals[-1], "min": min(v) if v else None, "max": max(v) if v else None}
        cellsout.append(" / ".join(f"{x:.3f}" for x in vals))
    L.append(f"| {lab} | " + " | ".join(cellsout) + " |")
L += ["", "### 1.2.2 -> 1.3.0 on the same machines (median of the rounds)\n", "| scenario | 1.2.2 `--threads 32` | 1.3.0 `--threads 32` | change | 1.2.2 default | 1.3.0 default | change |", "|---|---:|---:|---:|---:|---:|---:|"]
for name, p, wl in scen:
    s = summary.get(name, {})
    def g(e): return s.get(e, {}).get("median")
    def d(a, b): return f"{100*(b/a-1):+.1f}%" if a and b else "-"
    f = lambda x: M(x) if x else "-"
    L.append(f"| {name} | {f(g('kividb122'))} | {f(g('kividb130'))} | {d(g('kividb122'), g('kividb130'))} | {f(g('kividb122d'))} | {f(g('kividb130d'))} | {d(g('kividb122d'), g('kividb130d'))} |")
mem = {}
for e, lab in present:
    v = stat(e, "16", "0:1", "bytes_per_key")
    if v:
        mem[e] = statistics.mean(v)
L += ["", "### Bytes a key after the load (10M keys of 100 B), mean of the rounds (where the engine reports used_memory)\n", "| engine | bytes a key |", "|---|---:|"]
for e, lab in present:
    L.append(f"| {lab} | {mem[e]:.1f} |" if e in mem else f"| {lab} | not reported |")
summary["bytes_per_key"] = mem

def cpu(path):
    us = []
    for line in open(path, errors="replace"):
        t = line.split()
        if len(t) >= 15 and t[0].isdigit():
            us.append(100 - int(t[14]))
    act = [x for x in us if x > 0.5 * max(us or [0])]
    return (statistics.mean(act), max(us)) if act else (0.0, max(us or [0]))
crow = []
for lab in sorted({r["label"] for r in rows}):
    cp = os.path.join(res, lab + ".vmstat")
    if not os.path.exists(cp):
        cp = os.path.join(res, "results", lab + ".vmstat")
    sp = os.path.join(vm, "srvvm", f"srv-{lab}.vmstat")
    c = cpu(cp) if os.path.exists(cp) else (0, 0)
    s = cpu(sp) if os.path.exists(sp) else (0, 0)
    crow.append((lab, c[0], c[1], s[0], s[1]))
with open(os.path.join(out, "cpu.csv"), "w", newline="") as f:
    w = csv.writer(f, lineterminator="\n"); w.writerow(["label", "client_busy_mean", "client_busy_max", "server_busy_mean", "server_busy_max"])
    for r in crow: w.writerow([r[0]] + [f"{x:.1f}" for x in r[1:]])
L += ["", "### CPU busy % over the measurement windows (32 vCPU server, 32 vCPU load generator)\n", "| engine | load generator mean / max | server mean / max |", "|---|---:|---:|"]
for e, lab in present:
    rs = [r for r in crow if eng(r[0]) == e]
    if rs:
        L.append(f"| {lab} | " + f"{statistics.mean(r[1] for r in rs):.1f} / {statistics.mean(r[2] for r in rs):.1f}" + " | " + f"{statistics.mean(r[3] for r in rs):.1f} / {statistics.mean(r[4] for r in rs):.1f}" + " |")
open(os.path.join(out, "tables.md"), "w").write("\n".join(L) + "\n")
json.dump(summary, open(os.path.join(out, "summary.json"), "w"), indent=1)
print("\n".join(L))
