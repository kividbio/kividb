#!/usr/bin/env python3
"""Markdown tables from run.sh's CSVs.

  tables.py mem  memory.csv         RSS and used_memory over the empty server, per shape
  tables.py tput throughput.csv     median ops/s per build, and the spread over rounds
"""
import csv
import statistics
import sys


def mem(path):
    rows = list(csv.DictReader(open(path)))
    builds = list(dict.fromkeys(r["build"] for r in rows))
    shapes = {}
    for r in rows:
        shapes.setdefault(r["shape"], {})[r["build"]] = r
    head = " / ".join(builds)
    print(f"| shape | keys | encoding | RSS MiB ({head}) | used_memory B a key ({head}) | MEMORY USAGE of one key ({head}) |")
    print("|---|---:|---|---|---|---|")
    for shape, by in shapes.items():
        first = by[builds[0]]
        keys = int(first["keys"])
        rss = [(int(by[b]["rss_kb"]) - int(by[b]["rss_empty_kb"])) / 1024 for b in builds]
        used = [(int(by[b]["used"]) - int(by[b]["used_empty"])) / keys for b in builds]
        usage = [by[b]["memory_usage_key"] for b in builds]
        enc = by[builds[-1]]["encoding"]
        print(f"| {shape} | {keys:,} | {enc} | {' / '.join(f'{x:.1f}' for x in rss)} "
              f"| {' / '.join(f'{x:,.0f}' for x in used)} | {' / '.join(usage)} |")


def tput(path):
    rows = list(csv.DictReader(open(path)))
    builds = list(dict.fromkeys(r["build"] for r in rows))
    cells = {}
    for r in rows:
        key = (int(r["bytes"]), r["command"], int(r["pipeline"]))
        cells.setdefault(key, {}).setdefault(r["build"], []).append(float(r["ops_s"]))
    head = " | ".join(builds)
    rel = " | ".join(f"{b} / {builds[0]}" for b in builds[1:])
    print(f"| bytes | command | pipeline | {head} | {rel} |")
    print("|---:|---|---:|" + "---:|" * (len(builds) * 2 - 1))
    for key in sorted(cells):
        by = cells[key]
        med = {b: statistics.median(by[b]) for b in builds}
        spread = {b: (max(by[b]) - min(by[b])) / med[b] * 100 for b in builds}
        vals = " | ".join(f"{med[b] / 1000:,.0f}k ({spread[b]:.0f}%)" for b in builds)
        ratios = " | ".join(f"{med[b] / med[builds[0]]:.3f}" for b in builds[1:])
        print(f"| {key[0]} | {key[1].upper()} | {key[2]} | {vals} | {ratios} |")


if __name__ == "__main__":
    {"mem": mem, "tput": tput}[sys.argv[1]](sys.argv[2])
