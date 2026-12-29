#!/usr/bin/env python3
"""Vector suite table from <results>/vector/<engine>/<dataset>/tool.log (and the
tool's result JSON for p99): best-of-3 q/s and recall per (ef, clients), and
ingest = upload + index wait as the tool reports them.
    vecsum.py <results-dir>   (prints markdown)"""
import glob, json, os, re, sys
R = sys.argv[1]
ENG = ["kividb", "redis", "valkey", "dragonfly"]
NAME = {"kividb": "KiviDB 1.3.0", "redis": "Redis 8.12.2 + query engine", "valkey": "Valkey 9.2.2 bundle (valkey-search)",
        "dragonfly": "Dragonfly 2.2.0"}
DS = ["glove-25-angular", "dbpedia-openai-100K-1536-angular", "h-and-m-2048-angular-filters"]
out = {}
for e in ENG:
    for ds in DS:
        f = f"{R}/vector/{e}/{ds}/tool.log"
        if not os.path.exists(f): continue
        rows, cur, ing = [], None, {}
        for line in open(f, encoding="utf8", errors="replace"):
            if m := re.search(r"Upload time: ([\d.]+)s", line): ing["upload"] = float(m.group(1))
            if m := re.search(r"Index time: ([\d.]+)s", line): ing["index"] = float(m.group(1))
            if m := re.search(r"Running search \d+: ef=(\d+), parallel=(\d+)", line): cur = [int(m.group(1)), int(m.group(2))]
            if (m := re.search(r"→ QPS: ([\d.]+), Recall: ([\d.]+)", line)) and cur:
                rows.append(cur + [float(m.group(1)), float(m.group(2))]); cur = None
            if "EXIT" in line: ing["exit"] = line.split()[-1]
        p99 = {}
        for j in glob.glob(f"{R}/vector/{e}/{ds}/results/*search*.json"):
            try:
                d = json.load(open(j)); res = d.get("results", d)
                sp = d.get("params", {})
                ef = sp.get("search_params", {}).get("ef") or sp.get("ef"); par = sp.get("parallel")
                if ef and par and "p99_time" in res: p99[(int(ef), int(par))] = res["p99_time"] * 1000
            except Exception:
                pass
        out[(e, ds)] = (rows, ing, p99)
print("| dataset | ef | clients | " + " | ".join(NAME[e] for e in ENG) + " |")
print("|---|---:|---:|" + "---|" * len(ENG))
for ds in DS:
    keys = []
    for e in ENG:
        for r in out.get((e, ds), ([], {}, {}))[0]:
            if (r[0], r[1]) not in keys: keys.append((r[0], r[1]))
    for ef, par in keys:
        cells = []
        for e in ENG:
            rows, ing, p99 = out.get((e, ds), ([], {}, {}))
            hit = [r for r in rows if r[0] == ef and r[1] == par]
            if not hit: cells.append("-"); continue
            q, rec = hit[0][2], hit[0][3]
            cells.append("failed (0 results)" if q == 0 else f"{q:,.0f} q/s, recall {rec:.4f}" + (f", p99 {p99[(ef, par)]:.2f} ms" if (ef, par) in p99 else ""))
        print(f"| {ds} | {ef} | {par} | " + " | ".join(cells) + " |")
print("\nIngest (upload + index wait, s):\n")
print("| dataset | " + " | ".join(NAME[e] for e in ENG) + " |")
print("|---|" + "---:|" * len(ENG))
for ds in DS:
    c = []
    for e in ENG:
        ing = out.get((e, ds), ([], {}, {}))[1]
        c.append(f"{ing.get('upload', 0) + ing.get('index', 0):.1f}" if "upload" in ing else ("failed" if ing else "-"))
    print(f"| {ds} | " + " | ".join(c) + " |")
