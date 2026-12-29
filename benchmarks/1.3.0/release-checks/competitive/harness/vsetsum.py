#!/usr/bin/env python3
"""VSIM table from vset_bench.py JSON (two passes): per engine and size, load rate,
and q/s + recall per (clients, ef). Prints pass 1 / pass 2 and the mean.
    vsetsum.py <pass1-dir> <pass2-dir>"""
import json, os, sys
P = sys.argv[1:]
NAME = {"kividb": "KiviDB 1.3.0", "redis": "Redis 8.12.2", "garnet": "Garnet 2.2.15"}
print("| engine | vectors | load VADD/s | clients | EF | q/s (pass 1 / pass 2) | recall@10 | p99 ms |")
print("|---|---:|---:|---:|---|---|---:|---:|")
for n in (100000, 1000000):
    for e in ("kividb", "redis", "garnet"):
        runs = []
        for p in P:
            f = os.path.join(p, f"{e}-n{n}.json")
            if os.path.exists(f): runs.append(json.load(open(f)))
        if not runs: continue
        load = " / ".join(f"{r['load']['vectors_per_sec']:,.0f}" for r in runs)
        for i, v in enumerate(runs[0]["vsim"]):
            qs = []
            for r in runs:
                m = [x for x in r["vsim"] if x["clients"] == v["clients"] and x["ef"] == v["ef"]]
                if m: qs.append(f"{m[0]['ops_per_sec']:,.0f}")
            print(f"| {NAME[e]} | {n:,} | {load if i == 0 else ''} | {v['clients']} | {v['ef'] or 'default'} | {' / '.join(qs)} | {v.get('recall_at_10', 0):.3f} | {v.get('p99_ms', 0):.2f} |")
