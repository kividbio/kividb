#!/usr/bin/env python3
"""Recomputes the tables in README.md from the raw samples.

Usage: python3 -I summarize-memory.py [raw]

Per-key figures are increments over each run's empty-server sample. The 60M rows come from the
reruns, which waited until used_memory held still; the hash-table columns are the growth rule's.
"""
import json
import os
import sys

RAW = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "raw")
SHARDS = 32
BUCKET = 9


def load(name):
    with open(os.path.join(RAW, name)) as f:
        recs = [json.loads(line) for line in f]
    base = recs[0]
    out = {}
    for r in recs[1:]:
        n = r["n"]
        used = (int(r["info"]["used_memory"]) - int(base["info"]["used_memory"])) / n
        rss = (r["proc"]["VmRSS"] - base["proc"]["VmRSS"]) / n
        out[n] = {"used": used, "rss": rss, "steady": r["proc"]["VmRSS"], "hwm": r["proc"]["VmHWM"],
                  "peak_used": int(r["info"]["used_memory_peak"]), "used_abs": int(r["info"]["used_memory"])}
    return out


def buckets(n):
    per, b = n / SHARDS, 1
    while b * 7 // 8 < per:
        b *= 2
    return b


def run(prefix):
    rows = load(f"{prefix}.jsonl")
    if os.path.exists(os.path.join(RAW, f"{prefix}-60m-rerun.jsonl")):
        rows.update(load(f"{prefix}-60m-rerun.jsonl"))
    return rows


current, compact = run("current-40b"), run("compact-32b")
with open(os.path.join(RAW, "extent-table.jsonl")) as f:
    extent = {(r["layout"], r["entry_bytes"], r["extents"]): r for r in map(json.loads, f)}

print("| Keys | Table load | Table B/key (rule) | 40 B entry: used_memory | RSS | 32 B entry: used_memory | RSS | Saving in RSS |")
print("|---|---|---|---|---|---|---|---|")
for n in sorted(current):
    b = buckets(n)
    a, c = current[n], compact[n]
    print(f"| {n / 1e6:.0f}M | {n / SHARDS / b:.3f} | {BUCKET * b * SHARDS / n:.2f} | {a['used']:.2f} | {a['rss']:.2f} | {c['used']:.2f} | {c['rss']:.2f} | {a['rss'] - c['rss']:.2f} |")

print("\n| Keys | Rule vs used_memory, 40 B | 32 B | RSS above used_memory, 40 B | 32 B |")
print("|---|---|---|---|---|")
for n in sorted(current):
    t = BUCKET * buckets(n) * SHARDS / n
    print(f"| {n / 1e6:.0f}M | {current[n]['used'] - 48 - t:+.3f} | {compact[n]['used'] - 32 - t:+.3f} | {current[n]['rss'] - current[n]['used']:.2f} | {compact[n]['rss'] - compact[n]['used']:.2f} |")

print("\n| Extents | chunked, 8 B slots | chunked, 12 B slots | doubling Vec, 8 B: RSS | capacity |")
print("|---|---|---|---|---|")
sizes = sorted(n for (layout, e, n) in extent if layout == "chunked" and e == 8)
for n in sizes:
    v = extent[("vec", 8, n)]
    print(f"| {n / 1e6:.0f}M | {extent[('chunked', 8, n)]['bytes_per_extent']:.2f} | {extent[('chunked', 12, n)]['bytes_per_extent']:.2f} | {v['bytes_per_extent']:.2f} | {v['capacity_bytes'] / n:.2f} |")

print("\n| Keys | Design's cold form, RSS + extent table | Compact form | Saving |")
print("|---|---|---|---|")
for n in [n for n in sizes if n in current and n in compact]:
    e = extent[("chunked", 8, n)]["bytes_per_extent"]
    print(f"| {n / 1e6:.0f}M | {current[n]['rss'] + e:.1f} | {compact[n]['rss'] + e:.1f} | {current[n]['rss'] - compact[n]['rss']:.2f} |")

top = max(current)
old = BUCKET * buckets(top) // 2 * SHARDS
print(f"\nAt {top / 1e6:.0f}M keys: steady RSS {current[top]['steady'] / 2**30:.2f} / {compact[top]['steady'] / 2**30:.2f} GiB, "
      f"peak RSS {current[top]['hwm'] / 2**30:.2f} / {compact[top]['hwm'] / 2**30:.2f} GiB (40 B / 32 B entries)")
print(f"Peak used_memory above steady at {top / 1e6:.0f}M: {(current[top]['peak_used'] - current[top]['used_abs']) / 1e6:,.0f} MB; the old tables: {old / 1e6:,.0f} MB")
half = buckets(top) // 2
grow = 7 * half // 8 * SHARDS
both = BUCKET * 3 * half * SHARDS
print(f"Tables double at {grow / 1e6:.1f}M keys; while old and new coexist the table costs {both / grow:.1f} B/key")

def block(size):
    return -(-size // 16) * 16


print("\n| Key bytes | Saving, no TTL | Saving, with TTL |")
print("|---|---|---|")
for k in (8, 12, 16, 20, 24, 25, 32, 36, 40, 48, 64):
    print(f"| {k} | {block(24 + k) - block(16 + k)} | {block(36 + k) - block(28 + k)} |")
share = sum(block(24 + k) != block(16 + k) for k in range(1, 256)) / 255
print(f"\nKey lengths 1-255 that save 16 B without a TTL: {share:.0%}")
