#!/usr/bin/env python3
"""Markdown tables for the README and the report from summary.csv and runs.csv.

    python3 tables.py <results-dir>  > tables.md
"""
import csv
import os
import statistics
import sys

sys.stdout.reconfigure(encoding="utf-8")
ROOT = sys.argv[1]
rows = list(csv.DictReader(open(os.path.join(ROOT, "summary.csv"))))
runs = [r for r in csv.DictReader(open(os.path.join(ROOT, "runs.csv"))) if not r.get("error")]
D = {(r["engine"], r["size"], r["scenario"]): r for r in rows}
ENG = [("kividb-130", "KiviDB 1.3.0, --threads 32"), ("kividb-130d", "KiviDB 1.3.0, default workers (30)"),
       ("kividb-122", "KiviDB 1.2.2, --threads 32"), ("garnet", "Garnet 2.2.5"), ("dragonfly", "Dragonfly 2.0.2"),
       ("redis-cluster", "Redis Cluster 8.10.3 (32 shards)"), ("redis@24", "Redis 8.10.3, io-threads 24"),
       ("valkey@24", "Valkey 9.1.3, io-threads 24")]
SIZE = {"100": "100 B", "1024": "1 KB", "2048": "2 KB"}
WL = [("get_p1", "GET, pipeline 1"), ("get_p16", "GET, pipeline 16"), ("set_p1", "SET, pipeline 1"),
      ("set_p16", "SET, pipeline 16")]


def m(v):
    v = float(v)
    return f"{v / 1e6:.2f}M" if v >= 1e6 else f"{v / 1e3:.0f}K"


def limit(r):
    return r["limit"] if r else ""


def lat(r):
    return f"{float(r['p50_ms']):.2f} / {float(r['p99_ms']):.2f} / {float(r['p999_ms']):.2f}"


for size in ("100", "1024", "2048"):
    print(f"\n### {SIZE[size]} values\n")
    print("| Engine | Workload | ops/s | min-max | p50 / p99 / p99.9 ms | Server CPU | Client CPU | Limit |")
    print("|---|---|---:|---:|---:|---:|---:|---|")
    for sc, lab in WL:
        for e, label in ENG:
            r = D.get((e, size, sc))
            if not r:
                continue
            print(f"| {label} | {lab} | {m(r['ops_median'])} | {m(r['ops_min'])}-{m(r['ops_max'])} | "
                  f"{lat(r)} | {float(r['srv_busy']):.0f}% | {float(r['client_busy_max']):.0f}% | {limit(r)} |")

print("\n### MGET and MSET of 10 keys, 100 B, pipeline 1 (commands/s; keys/s is ten times that)\n")
print("| Engine | MGET10 | p50 / p99 / p99.9 ms | MSET10 | p50 / p99 / p99.9 ms | Client CPU (MGET / MSET) | Limit (MGET / MSET) |")
print("|---|---:|---:|---:|---:|---:|---|")
for e, label in ENG:
    if e == "redis-cluster":
        continue
    g, s = D.get((e, "100", "mget10_p1")), D.get((e, "100", "mset10_p1"))
    if not (g and s):
        continue
    print(f"| {label} | {m(g['ops_median'])} | {lat(g)} | {m(s['ops_median'])} | {lat(s)} | "
          f"{float(g['client_busy_max']):.0f}% / {float(s['client_busy_max']):.0f}% | {limit(g) or '-'} / {limit(s) or '-'} |")

DEPTH = (1, 4, 16, 64)


def drow(e, d):
    return D.get((e, "100", "get_p16" if d == 16 else f"sweep_get_p{d}"))


print("\n### GET throughput by pipeline depth, 100 B, 300 connections\n")
print("| Engine | depth 1 | depth 4 | depth 16 | depth 64 |")
print("|---|---:|---:|---:|---:|")
for e, label in ENG:
    vals = []
    for d in DEPTH:
        r = drow(e, d)
        vals.append((m(r["ops_median"]) + (f" ({limit(r)})" if limit(r) else "")) if r else "-")
    print(f"| {label} | " + " | ".join(vals) + " |")


def cpu(r):
    return (f"{float(r['us_per_op']):.2f} ({float(r['us_user_per_op']):.2f} / {float(r['us_kernel_per_op']):.2f})"
            if r else "-")


print("\n### Server CPU per request, GET 100 B, 300 connections (µs, total (user / kernel))\n")
print("| Engine | depth 1 | depth 4 | depth 16 | depth 64 |")
print("|---|---:|---:|---:|---:|")
for e, label in ENG:
    print(f"| {label} | " + " | ".join(cpu(drow(e, d)) for d in DEPTH) + " |")

print("\n### Server CPU per request, 100 B (µs, total (user / kernel))\n")
print("| Engine | GET p1 | GET p16 | SET p1 | SET p16 |")
print("|---|---:|---:|---:|---:|")
for e, label in ENG:
    print(f"| {label} | " + " | ".join(cpu(D.get((e, "100", sc))) for sc, _ in WL) + " |")


def rr(e, s, sc, k):
    return [float(r[k]) for r in runs if r["engine"] == e and r["size"] == s and r["scenario"] == sc and r[k] != ""]


def against(old, old_label, new, new_label):
    print(f"\n### {new_label} against {old_label} (median, [min - max] of the rounds)\n")
    print(f"| Scenario | {old_label} | {new_label} | Change | Beyond spread? | p99 ms, old → new | server µs/req, old → new |")
    print("|---|---:|---:|---:|---|---:|---:|")
    scs = [(s, sc) for s in ("100", "1024", "2048") for sc, _ in WL] + [("100", "mget10_p1"), ("100", "mset10_p1")]
    scs += [("100", f"sweep_get_p{d}") for d in (1, 4, 64)]
    for s, sc in scs:
        o, n = D.get((old, s, sc)), D.get((new, s, sc))
        if not (o and n):
            continue
        ch = 100 * (float(n["ops_median"]) / float(o["ops_median"]) - 1)
        worse = float(n["ops_max"]) < float(o["ops_min"])
        better = float(n["ops_min"]) > float(o["ops_max"])
        name = f"{SIZE[s]} {sc.replace('sweep_', '').split('_')[0].upper()} p{sc.split('_p')[1]}"
        nic = " (NIC)" if "nic" in n["limit"] and not (worse or better) else ""
        po, pn = rr(old, s, sc, "p99_ms"), rr(new, s, sc, "p99_ms")
        print(f"| {name} | {m(o['ops_median'])} [{m(o['ops_min'])} - {m(o['ops_max'])}] ({o['rounds']}) | "
              f"{m(n['ops_median'])} [{m(n['ops_min'])} - {m(n['ops_max'])}] ({n['rounds']}) | {ch:+.1f}% | "
              f"{'**slower**' if worse else 'faster' if better else 'no'}{nic} | "
              f"{statistics.median(po):.2f} → {statistics.median(pn):.2f} | "
              f"{float(o['us_per_op']):.2f} → {float(n['us_per_op']):.2f} |")


against("kividb-122", "1.2.2", "kividb-130", "1.3.0")
