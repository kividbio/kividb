"""prof_summary.py RESULTS_DIR CHARTS_DIR

RESULTS_DIR holds one directory per engine and round (<engine>-r<round>, profile.sh's
output), and cpu-split.csv / cpu-split-threads.csv (categorize.py over all of them).
Writes summary.json and tables.md into RESULTS_DIR and the charts into CHARTS_DIR.
Every number is the median over the rounds; the range over the rounds is kept.
"""
import csv
import json
import os
import re
import statistics as st
import sys

RES, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)

ENGINES = [  # (dir prefix, label)
    ("kividb-1.3.0-t16", "KiviDB 1.3.0, --threads 16"),
    ("kividb-1.3.0", "KiviDB 1.3.0, default workers"),
    ("kividb-1.2.2-t16", "KiviDB 1.2.2, --threads 16"),
    ("kividb-1.2.2", "KiviDB 1.2.2, default workers"),
    ("redis", "Redis 8.10.3, io-threads 8"),
]
WL = ["get-p1", "get-p16", "set-p1", "set-p16"]
CATS = [
    ("kernel: network I/O (syscalls, io_uring, TCP, softirq)", "#4d4d4d", "kernel: network I/O"),
    ("kernel: thread sleep/wake (futex, scheduler)", "#9a9a9a", "kernel: sleep/wake"),
    ("event loop and connection handling (user space)", "#7fb8d8", "event loop (user)"),
    ("parsing requests", "#e6c27a", "parsing"),
    ("command execution (lookup, read/write the value)", "#2a7f62", "command execution"),
    ("building replies", "#b5d99c", "building replies"),
    ("memory allocation", "#c58fb0", "allocation"),
    ("locks and atomics", "#d4775a", "locks/atomics"),
    ("other user space", "#dddddd", "other"),
]
CATORDER = [c for c, _, _ in CATS]
CATSHORT = {c: c.split(" (")[0] for c, _, _ in CATS}


def wname(w):
    c, p = w.split("-p")
    return f"{c.upper()}, pipeline {p}"


def split_dir(name):
    m = re.match(r"^(.*)-r(\d+)$", name)
    return (m.group(1), int(m.group(2))) if m else (name, 0)


# cpu.csv rows: (engine, workload) -> list over rounds
cpu = {}
threads = {}
client = {}
for d in sorted(os.listdir(RES)):
    p = os.path.join(RES, d)
    if not os.path.isdir(p) or not os.path.exists(os.path.join(p, "cpu.csv")):
        continue
    eng, rnd = split_dir(d)
    for r in csv.DictReader(open(os.path.join(p, "cpu.csv"))):
        tag = f"{r['workload']}-p{r['pipeline']}"
        cpu.setdefault((eng, tag), []).append((rnd, {k: float(v) for k, v in r.items() if k not in ("workload",)}))
        tp = os.path.join(p, f"{tag}.threads.csv")
        if os.path.exists(tp):
            th = [t for t in csv.DictReader(open(tp))]
            threads.setdefault((eng, tag), []).append((rnd, th))
    cp = os.path.join(p, "client-cpu.csv")
    if os.path.exists(cp):
        for r in csv.DictReader(open(cp)):
            client.setdefault((eng, f"{r['workload']}-p{r['pipeline']}"), []).append(float(r["client_busy_pct"]))

split = {}
for r in csv.DictReader(open(os.path.join(RES, "cpu-split.csv"))):
    eng, rnd = split_dir(r["engine"])
    split.setdefault((eng, r["workload"], r["category"]), []).append(float(r["us_per_op"]))
nostack = {}
for r in csv.DictReader(open(os.path.join(RES, "cpu-split.csv"))):
    eng, rnd = split_dir(r["engine"])
    nostack.setdefault((eng, r["workload"]), []).append(float(r["no_stack_pct"]))


def med(xs):
    return st.median(xs) if xs else float("nan")


def rng(xs):
    return (min(xs), max(xs)) if xs else (float("nan"), float("nan"))


summary = {}
lines = []
lines.append("### CPU time per request (median of the rounds)\n")
lines.append("| engine, workload | ops/s | CPU us / request (range over rounds) | user | kernel | system calls / request | busiest thread | threads busy (cores in all) | load generator busy |")
lines.append("|---|---|---|---|---|---|---|---|---|")
for e, label in ENGINES:
    for w in WL:
        rows = cpu.get((e, w))
        if not rows:
            continue
        g = lambda k: [x[k] for _, x in rows]
        tot = g("total_us_per_op")
        # the busiest thread and the busy count come from the round with the median total
        mid = sorted(rows, key=lambda t: t[1]["total_us_per_op"])[len(rows) // 2][0]
        th = dict(threads.get((e, w), [])).get(mid, [])
        th = [t for t in th if t["cores"].replace(".", "").isdigit()]
        th.sort(key=lambda t: -float(t["cores"]))
        busy = [t for t in th if float(t["cores"]) >= 0.05]
        tname = th[0]["thread"] if th else ""
        if tname.startswith("kividb"):
            tname = "worker"
        bt = f"{tname} {float(th[0]['cores']):.2f} cores" if th else ""
        allc = sum(float(t["cores"]) for t in busy)
        cl = med(client.get((e, w), []))
        summary[f"{e}/{w}"] = {
            "ops_per_sec": med(g("ops_per_sec")), "us_per_request": med(tot), "us_range": rng(tot),
            "user_us": med(g("user_us_per_op")), "kernel_us": med(g("sys_us_per_op")),
            "syscalls_per_request": med(g("syscalls_per_op")), "ctxsw_per_request": med(g("ctxsw_per_op")),
            "busiest_thread": bt, "threads_busy": len(busy), "cores_in_all": round(allc, 1),
            "client_busy_pct": cl, "rounds": len(rows),
        }
        lines.append(f"| {label}, {wname(w)} | {med(g('ops_per_sec')) / 1e6:.2f}M | {med(tot):.2f} ({rng(tot)[0]:.2f}-{rng(tot)[1]:.2f}) | "
                     f"{med(g('user_us_per_op')):.2f} | {med(g('sys_us_per_op')):.2f} | {med(g('syscalls_per_op')):.2f} | {bt} | "
                     f"{len(busy)} ({allc:.1f}) | {cl:.0f}% |")

lines.append("\n### Where the CPU goes (microseconds of CPU per request, median of the rounds; share of the total in brackets)\n")
keys = [(e, l, w) for e, l in ENGINES for w in WL if (e, w) in cpu]
for e, label in ENGINES:
    ws = [w for w in WL if (e, w) in cpu]
    if not ws:
        continue
    lines.append(f"**{label}**\n")
    lines.append("| Where | " + " | ".join(w for w in ws) + " |")
    lines.append("|---|" + "---:|" * len(ws))
    for c in CATORDER:
        vals = []
        for w in ws:
            v = med(split.get((e, w, c), []))
            tot = summary[f"{e}/{w}"]["us_per_request"]
            summary[f"{e}/{w}"].setdefault("split_us", {})[CATSHORT[c]] = round(v, 3)
            vals.append(f"{v:.2f} ({v * 100 / tot:.0f}%)")
        lines.append(f"| {c} | " + " | ".join(vals) + " |")
    lines.append("| **total** | " + " | ".join(f"**{summary[f'{e}/{w}']['us_per_request']:.2f}**" for w in ws) + " |")
    lines.append("")

lines.append("### Samples without a call chain\n")
lines.append("| engine | " + " | ".join(WL) + " |")
lines.append("|---|" + "---:|" * len(WL))
for e, label in ENGINES:
    lines.append(f"| {label} | " + " | ".join(f"{med(nostack.get((e, w), [])):.1f}%" if (e, w) in nostack else "-" for w in WL) + " |")

open(os.path.join(RES, "tables.md"), "w", newline="\n").write("\n".join(lines) + "\n")
json.dump(summary, open(os.path.join(RES, "summary.json"), "w", newline="\n"), indent=1, sort_keys=True)

# chart: split per engine and workload
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

plt.rcParams.update({
    "svg.fonttype": "none", "font.family": "DejaVu Sans", "font.size": 10,
    "axes.facecolor": "white", "figure.facecolor": "white", "savefig.facecolor": "white",
    "axes.edgecolor": "#444444", "axes.labelcolor": "#222222", "text.color": "#222222",
    "xtick.color": "#333333", "ytick.color": "#333333",
    "axes.grid": True, "grid.color": "#e3e3e3", "grid.linewidth": 0.6, "axes.axisbelow": True,
    "axes.spines.top": False, "axes.spines.right": False,
})
order = [(e, l, w) for w in WL for e, l in ENGINES if (e, w) in cpu]
fig, ax = plt.subplots(figsize=(12, 0.34 * len(order) + 2.4))
ys = list(range(len(order)))[::-1]
for cat, color, short in CATS:
    left, vals = [], []
    for e, l, w in order:
        left.append(sum(med(split.get((e, w, c2), [])) for c2 in CATORDER[:CATORDER.index(cat)]))
        vals.append(med(split.get((e, w, cat), [])))
    ax.barh(ys, vals, left=left, color=color, edgecolor="white", linewidth=0.8, height=0.72, label=short)
for y, (e, l, w) in zip(ys, order):
    tot = summary[f"{e}/{w}"]["us_per_request"]
    ax.text(tot, y, f" {tot:.2f}", va="center", fontsize=8)
ax.set_yticks(ys)
ax.set_yticklabels([f"{l.replace(', default workers', ' (default)').replace(', --threads 16', ' (16 threads)').replace(', io-threads 8', '')}  {wname(w)}"
                    for e, l, w in order], fontsize=8)
ax.set_xlabel("server CPU microseconds per request (all threads, user + kernel; median of 3 rounds)")
ax.set_xlim(left=0)
ax.legend(loc="upper center", bbox_to_anchor=(0.5, -0.08), ncol=5, frameon=False, fontsize=8)
ax.set_title("Server CPU per request, split by where it goes", loc="left", fontsize=12)
fig.tight_layout()
fig.savefig(os.path.join(OUT, "cpu-per-request-split.svg"))
plt.close(fig)

# chart: ops/s
fig, ax = plt.subplots(figsize=(10, 4.2))
w0 = 0.16
cols = ["#0072B2", "#56B4E9", "#009E73", "#8fd3b8", "#D55E00"]
for i, (e, l) in enumerate(ENGINES):
    xs, vs = [], []
    for j, w in enumerate(WL):
        if (e, w) in cpu:
            xs.append(j + (i - 2) * w0)
            vs.append(summary[f"{e}/{w}"]["ops_per_sec"] / 1e6)
    ax.bar(xs, vs, width=w0 * 0.95, color=cols[i], label=l)
ax.set_xticks(range(len(WL)))
ax.set_xticklabels([wname(w) for w in WL])
ax.set_ylabel("million ops/s (10 s window, median of 3 rounds)")
ax.legend(frameon=False, fontsize=8)
ax.set_title("Throughput during the profiled windows", loc="left", fontsize=12)
fig.tight_layout()
fig.savefig(os.path.join(OUT, "ops-per-second.svg"))
plt.close(fig)
print("ok", len(summary))
