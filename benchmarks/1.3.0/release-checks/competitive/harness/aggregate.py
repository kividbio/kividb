#!/usr/bin/env python3
"""Tables from an unpacked results directory (the load generator's ~/results).

    aggregate.py <results> <out-dir>    -> <out-dir>/tables.md, summary.json

Medians over rounds; ranges as min-max; spread = (max - min) / median.
"""
import csv, glob, json, os, re, statistics, sys

RES, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
NAMES = {"kividb32": "KiviDB 1.3.0 (32 workers)", "kividbdef": "KiviDB 1.3.0 (default, 30 workers)",
         "kividbfull": "KiviDB 1.3.0 full build (32 workers)", "garnet": "Garnet 2.2.15",
         "garnetlua": "Garnet 2.2.15 (--lua)", "dragonfly": "Dragonfly 2.2.0", "redis": "Redis 8.12.2 (io-threads 8)",
         "valkey": "Valkey 9.2.2 (io-threads 8)", "rcluster": "Redis 8.12.2 Cluster (32 primaries)",
         "kividb": "KiviDB 1.3.0", "valkeybundle": "Valkey 9.2.2 bundle"}
ORDER = ["kividb32", "kividbdef", "kividbfull", "garnet", "garnetlua", "dragonfly", "valkey", "redis", "rcluster"]
md, summary = [], {}

def med(xs):
    xs = [x for x in xs if x is not None]
    return statistics.median(xs) if xs else None

def totals(path):
    try:
        t = json.load(open(path))["ALL STATS"]["Totals"]
    except Exception:
        return None
    p = t.get("Percentile Latencies", {})
    return {"ops": t.get("Ops/sec"), "p50": p.get("p50.00"), "p99": p.get("p99.00"), "p999": p.get("p99.90"),
            "p9999": p.get("p99.99"), "p100": p.get("p100.00", p.get("p100.0")), "avg": t.get("Average Latency", t.get("Latency"))}

def fmt_ops(x):
    if x is None: return "-"
    return f"{x/1e6:.2f}M" if x >= 1e6 else f"{x/1e3:.0f}K"

def fmt_ms(x):
    return "-" if x is None else f"{x:.3f}"

def kv(path):
    try:
        return dict(p.split("=", 1) for p in open(path).read().split() if "=" in p)
    except OSError:
        return {}

def labels_in(base):
    found = {os.path.basename(p) for p in glob.glob(f"{base}/r*/*")}
    return [l for l in ORDER if l in found] + sorted(found - set(ORDER))

# ── core ──────────────────────────────────────────────────────────────────────
SCEN = [("d100", "d100_p1_r0-1", "GET, no pipelining"), ("d100", "d100_p1_r1-0", "SET, no pipelining"),
        ("d100", "d100_p16_r0-1", "GET, pipeline 16"), ("d100", "d100_p16_r1-0", "SET, pipeline 16"),
        ("d100", "d100_p64_r0-1", "GET, pipeline 64"), ("d100", "d100_p64_r1-0", "SET, pipeline 64"),
        ("d1k", "d1024_p1_r0-1", "GET 1 KB, no pipelining"), ("d1k", "d1024_p1_r1-0", "SET 1 KB, no pipelining"),
        ("d1k", "d1024_p16_r0-1", "GET 1 KB, pipeline 16"), ("d1k", "d1024_p16_r1-0", "SET 1 KB, pipeline 16"),
        ("mk", "mget10_d100", "MGET of 10 keys (commands/s)"), ("mk", "mset10_d100", "MSET of 10 keys (commands/s)")]
base = f"{RES}/core"
if os.path.isdir(base):
    labs = labels_in(base)
    rounds = sorted(glob.glob(f"{base}/r*"))
    core = {}
    for l in labs:
        for sub, name, title in SCEN:
            vals = [totals(f"{r}/{l}/{sub}/{name}.json") for r in rounds]
            vals = [v for v in vals if v and v["ops"]]
            if not vals: continue
            ops = [v["ops"] for v in vals]
            core.setdefault(title, {})[l] = {
                "ops": med(ops), "min": min(ops), "max": max(ops), "n": len(ops), "rounds": ops,
                "p50": med([v["p50"] for v in vals]), "p99": med([v["p99"] for v in vals]), "p999": med([v["p999"] for v in vals])}
    summary["core"] = core
    md.append(f"## Core strings: median of {len(rounds)} rounds, ops/s\n")
    md.append("| scenario | " + " | ".join(NAMES.get(l, l) for l in labs) + " |")
    md.append("|---|" + "---:|" * len(labs))
    for _, _, title in SCEN:
        if title not in core: continue
        row = core[title]
        best = max(v["ops"] for v in row.values())
        cells = []
        for l in labs:
            v = row.get(l)
            cells.append("-" if not v else (f"**{fmt_ops(v['ops'])}**" if v["ops"] == best else fmt_ops(v["ops"])))
        md.append(f"| {title} | " + " | ".join(cells) + " |")
    md.append("\nLatency, ms, median of the rounds (p50 / p99 / p99.9):\n")
    md.append("| scenario | " + " | ".join(NAMES.get(l, l) for l in labs) + " |")
    md.append("|---|" + "---:|" * len(labs))
    for _, _, title in SCEN:
        if title not in core: continue
        md.append(f"| {title} | " + " | ".join(
            (f"{fmt_ms(v['p50'])} / {fmt_ms(v['p99'])} / {fmt_ms(v['p999'])}" if (v := core[title].get(l)) else "-") for l in labs) + " |")
    md.append("\nEvery round, ops/s (range, spread):\n")
    md.append("| scenario | engine | rounds | median | range | spread |")
    md.append("|---|---|---|---:|---|---:|")
    for _, _, title in SCEN:
        for l in labs:
            v = core.get(title, {}).get(l)
            if not v: continue
            md.append(f"| {title} | {NAMES.get(l, l)} | {' / '.join(fmt_ops(x) for x in v['rounds'])} | {fmt_ops(v['ops'])} | "
                      f"{fmt_ops(v['min'])}-{fmt_ops(v['max'])} | {100*(v['max']-v['min'])/v['ops']:.1f}% |")
    # memory after load
    md.append("\n### Memory after the load (bytes a key; RSS growth of the server process over the load / keys; `used_memory` / keys where reported)\n")
    md.append("| engine | 10M x 100 B, RSS | 10M x 100 B, used_memory | 10M x 1 KB, RSS | 10M x 1 KB, used_memory |")
    md.append("|---|---:|---:|---:|---:|")
    mem = {}
    for l in labs:
        row = []
        for sub, size in (("d100", "100"), ("d1k", "1024")):
            rss, um = [], []
            for r in rounds:
                b, a = kv(f"{r}/{l}/{sub}/rss-before-{size}.txt"), kv(f"{r}/{l}/{sub}/rss-after-{size}.txt")
                m = {}
                try:
                    m = dict(x.strip().split(":", 1) for x in open(f"{r}/{l}/{sub}/memory-{size}.txt") if ":" in x)
                except OSError:
                    pass
                keys = int(m.get("keys", "0") or 0)
                if keys and a.get("rss_kb") and b.get("rss_kb") and l != "rcluster":
                    rss.append((int(a["rss_kb"]) - int(b["rss_kb"])) * 1024 / keys)
                if keys and m.get("used_memory", "").isdigit():
                    um.append(int(m["used_memory"]) / keys)
            row += [med(rss), med(um)]
        mem[l] = row
        md.append(f"| {NAMES.get(l, l)} | " + " | ".join("-" if x is None else f"{x:.1f}" for x in row) + " |")
    summary["bytes_per_key"] = mem

# ── latency at the same offered load ─────────────────────────────────────────
base = f"{RES}/latency"
if os.path.isdir(base):
    labs = labels_in(base); rounds = sorted(glob.glob(f"{base}/r*"))
    names = sorted({os.path.basename(p)[:-5] for p in glob.glob(f"{base}/r*/*/rate*.json")},
                   key=lambda n: (int(n.split("_")[1][1:]) == 1, int(n.split("_")[0][4:]), n))
    lat = {}
    md.append(f"\n## Latency at the same offered load (memtier --rate-limiting), median of {len(rounds)} rounds\n")
    md.append("Achieved ops/s and p50 / p99 / p99.9 / max, ms. An engine that cannot reach the offered load shows the rate it reached.\n")
    md.append("| offered load | " + " | ".join(NAMES.get(l, l) for l in labs) + " |")
    md.append("|---|" + "---|" * len(labs))
    for n in names:
        rate, pipe, ratio = n.split("_")
        title = f"{'GET' if ratio == 'r0-1' else 'SET'} {int(rate[4:])/1e6:g}M/s, {'pipeline 16' if pipe == 'p16' else 'no pipelining'}"
        cells = []
        for l in labs:
            vals = [totals(f"{r}/{l}/{n}.json") for r in rounds]
            vals = [v for v in vals if v and v["ops"]]
            if not vals: cells.append("-"); continue
            v = {k: med([x[k] for x in vals]) for k in ("ops", "p50", "p99", "p999", "p100")}
            lat.setdefault(title, {})[l] = v
            cells.append(f"{fmt_ops(v['ops'])}: {fmt_ms(v['p50'])} / {fmt_ms(v['p99'])} / {fmt_ms(v['p999'])} / {fmt_ms(v['p100'])}")
        md.append(f"| {title} | " + " | ".join(cells) + " |")
    summary["latency"] = lat

# ── Lua ───────────────────────────────────────────────────────────────────────
base = f"{RES}/lua"
if os.path.isdir(base):
    labs = labels_in(base); rounds = sorted(glob.glob(f"{base}/r*"))
    lua = {}
    md.append(f"\n## Lua: EVALSHA of a one-key rate limiter (INCR + PEXPIRE on KEYS[1]), 100,000 keys, median of {len(rounds)} rounds\n")
    md.append("| engine | 64 connections ops/s | p99 ms | 512 connections ops/s | p99 ms |")
    md.append("|---|---:|---:|---:|---:|")
    for l in labs:
        row = []
        for c in (64, 512):
            vals = [totals(f"{r}/{l}/evalsha_c{c}.json") for r in rounds]
            vals = [v for v in vals if v and v["ops"]]
            v = {k: med([x[k] for x in vals]) for k in ("ops", "p99")} if vals else None
            lua.setdefault(l, {})[c] = v
            row += [fmt_ops(v["ops"]) if v else "-", fmt_ms(v["p99"]) if v else "-"]
        md.append(f"| {NAMES.get(l, l)} | " + " | ".join(row) + " |")
    summary["lua"] = lua

# ── snapshot memory ─────────────────────────────────────────────────────────
base = f"{RES}/memory"
if os.path.isdir(base):
    labs = labels_in(base); rounds = sorted(glob.glob(f"{base}/r*"))
    snap = {}
    md.append(f"\n## Snapshot of 10M x 1 KB under 100k SET/s ({len(rounds)} rounds, median)\n")
    md.append("Memory = PSS of the engine process and its children (a forked child included), sampled 5 times a second.\n")
    md.append("| engine | loaded, GiB | memory added by the snapshot, GiB | snapshot time, s | writes p99 / p99.9 / max, ms | writes ops/s |")
    md.append("|---|---:|---:|---:|---|---:|")
    for l in labs:
        added, secs, loaded, w = [], [], [], []
        for r in rounds:
            d = f"{r}/{l}"
            b = kv(f"{d}/bgsave.txt")
            try:
                t0 = float(b["bgsave_start"]); t1 = float(b["bgsave_end"]) if b.get("bgsave_end") else None
                rows = [(float(x["t"]), int(x["pss_kb"] or 0)) for x in csv.DictReader(open(f"{d}/mem.csv")) if x.get("pss_kb")]
            except Exception:
                continue
            pre = [p for t, p in rows if t0 - 5 <= t < t0]
            during = [p for t, p in rows if t0 <= t <= (t1 or t0 + 600) + 1]
            if pre and during:
                added.append((max(during) - med(pre)) / 2**20)
                loaded.append(med(pre) / 2**20)
            if t1: secs.append(t1 - t0)
            v = totals(f"{d}/writes.json")
            if v: w.append(v)
        row = [f"{med(loaded):.2f}" if loaded else "-", f"{med(added):.2f}" if added else "-", f"{med(secs):.1f}" if secs else "-"]
        if w:
            row += [f"{fmt_ms(med([x['p99'] for x in w]))} / {fmt_ms(med([x['p999'] for x in w]))} / {fmt_ms(med([x['p100'] for x in w]))}",
                    fmt_ops(med([x['ops'] for x in w]))]
        else:
            row += ["-", "-"]
        snap[l] = {"loaded_gib": med(loaded), "added_gib": med(added), "seconds": med(secs), "added_rounds": added}
        md.append(f"| {NAMES.get(l, l)} | " + " | ".join(row) + " |")
    summary["snapshot"] = snap

# ── compatibility ──────────────────────────────────────────────────────────
base = f"{RES}/compat"
if os.path.isdir(base):
    files = sorted(glob.glob(f"{base}/*.json"))
    data = [json.load(open(f)) for f in files]
    if data:
        md.append("\n## Command families answered (compat.py; evidence in compat/*.json)\n")
        md.append("| family | " + " | ".join(d["label"] for d in data) + " |")
        md.append("|---|" + "---|" * len(data))
        for i, fam in enumerate(data[0]["families"]):
            md.append(f"| {fam['family']} | " + " | ".join("yes" if d["families"][i]["ok"] else "no" for d in data) + " |")
        md.append("| **total** | " + " | ".join(f"{d['passed']}/{d['of']}" for d in data) + " |")
        summary["compat"] = {d["label"]: {"passed": d["passed"], "of": d["of"]} for d in data}

# ── vector sets ─────────────────────────────────────────────────────────────
base = f"{RES}/vset"
if os.path.isdir(base):
    files = sorted(glob.glob(f"{base}/*-n*.json"))
    if files:
        md.append("\n## Vector sets: VADD / VSIM, glove-100 (cosine), Q8, x86 pair\n")
        md.append("| engine | vectors | load VADD/s | ef | VSIM/s 1 / 16 / 100 clients | p99 ms at 100 | recall@10 |")
        md.append("|---|---:|---:|---|---|---:|---:|")
        vs = {}
        for f in files:
            d = json.load(open(f)); lab = d["label"]; n = d["config"]["n"]
            cells = {}
            for c in d.get("vsim", []):
                cells.setdefault(c["ef"], {})[c["clients"]] = c
            for ef, cs in cells.items():
                rec = next(iter(cs.values()))["recall_at_10"]
                md.append(f"| {lab} | {n:,} | {d.get('load', {}).get('vectors_per_sec', 0):,.0f} | {ef or 'default'} | "
                          + " / ".join(f"{cs[c]['ops_per_sec']:,.0f}" if c in cs else "-" for c in (1, 16, 100))
                          + f" | {cs[100]['p99_ms']:.2f} | {rec:.4f} |" if 100 in cs else " | - | - |")
                vs.setdefault(lab, {}).setdefault(n, {})[str(ef)] = {c: cs[c]["ops_per_sec"] for c in cs} | {"recall": rec}
        summary["vset"] = vs

open(f"{OUT}/tables.md", "w", encoding="utf8").write("\n".join(md) + "\n")
json.dump(summary, open(f"{OUT}/summary.json", "w"), indent=1, default=str)
print("\n".join(md))
