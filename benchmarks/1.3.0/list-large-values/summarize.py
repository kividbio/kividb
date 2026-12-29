"""Median table of run.sh's results.

    python summarize.py results/1.2.2.txt results/master.txt results/branch.txt

Each file is one build's (named by the file), rounds as run.sh wrote them.
Prints a Markdown table: for every row the median ops/s of the rounds (the
lowest and highest in brackets), and the server's CPU microseconds an
operation; then used_memory per key of the small lists.
"""

import re
import statistics
import sys
from pathlib import Path

ROW = re.compile(
    r"^(?P<cmd>[a-z]+)-(?P<v>\d+) p(?P<p>\d+) (?P<ops>[\d.]+) ops/s .*cpu_us_per_op=(?P<us>[\d.]+)"
)
HEAD = re.compile(r"^== round (?P<r>\d+) \S+ (?P<set>[A-Z0-9]+)")
MEM = re.compile(r"^memsmall-(?P<v>\d+) .* per_key=(?P<per>\d+)")


def read(path):
    rows, mem = {}, {}
    current = None
    for line in Path(path).read_text().splitlines():
        if m := HEAD.match(line):
            current = m["set"]
            continue
        if m := ROW.match(line):
            label = f'{m["cmd"].upper()} {m["v"]} B p{m["p"]}'
            if current == "HIST":
                label += " after SADD + FLUSHALL"
            rows.setdefault(label, []).append((float(m["ops"]), float(m["us"])))
        elif m := MEM.match(line):
            mem.setdefault(f'10 x {m["v"]} B', []).append(int(m["per"]))
    return rows, mem


def cell(values):
    ops = [o for o, _ in values]
    us = statistics.median(u for _, u in values)
    return (
        f"{statistics.median(ops) / 1000:,.0f}k ({min(ops) / 1000:,.0f}-{max(ops) / 1000:,.0f}),"
        f" {us:.2f} us"
    )


def main(paths):
    builds = [(Path(p).stem, *read(p)) for p in paths]
    labels = []
    for _, rows, _ in builds:
        labels += [label for label in rows if label not in labels]
    names = [name for name, _, _ in builds]
    print("| row | " + " | ".join(names) + f" | {names[-1]} / {names[0]} | {names[-1]} / {names[1]} |")
    print("|---" * (len(names) + 3) + "|")
    for label in labels:
        cells, medians = [], []
        for _, rows, _ in builds:
            values = rows.get(label)
            cells.append(cell(values) if values else "-")
            medians.append(statistics.median(o for o, _ in values) if values else None)
        ratios = []
        for base in (medians[0], medians[1]):
            ratios.append(
                f"{(medians[-1] / base - 1) * 100:+.1f} %" if base and medians[-1] else "-"
            )
        print(f"| {label} | " + " | ".join(cells) + " | " + " | ".join(ratios) + " |")
    print()
    print("| used_memory per key | " + " | ".join(names) + " |")
    print("|---" * (len(names) + 1) + "|")
    sizes = []
    for _, _, mem in builds:
        sizes += [s for s in mem if s not in sizes]
    for size in sizes:
        cells = []
        for _, _, mem in builds:
            values = mem.get(size)
            cells.append(f"{statistics.median(values):,.0f}" if values else "-")
        print(f"| {size} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main(sys.argv[1:])
