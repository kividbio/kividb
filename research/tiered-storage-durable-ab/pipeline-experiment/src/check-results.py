"""Checks a run.sh results directory before its numbers are used.

Usage: python3 -I check-results.py results/<host>-<UTC time>

ERROR   the result set is incomplete or a run broke the durability contract; exit 1
RERUN   a run is not a valid measurement (truncated, direct I/O not confirmed); exit 2
FLAG    worth investigating before drawing conclusions (variability, overload, slow quiesce);
        flags never fail the check and never mean "discard"
"""
import csv
import json
import os
import statistics
import sys
from collections import defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
findings = {"ERROR": [], "RERUN": [], "FLAG": []}


def note(level, msg):
    findings[level].append(msg)


def load_jsonl(path):
    if not os.path.exists(path):
        return []
    with open(path) as f:
        return [json.loads(line) for line in f if line.strip().startswith("{")]


def profile_rows(name):
    path = os.path.join(HERE, "profiles", f"{name}.tsv")
    with open(path) as f:
        return [line.split() for line in f if line.strip() and not line.startswith("#")]


def main(d):
    d = d.rstrip("/")
    for f in ("config.txt", "env.txt", "direct-io-probe.txt", "runs.jsonl", "summary.md", "order.tsv"):
        if not os.path.exists(f"{d}/{f}"):
            note("ERROR", f"missing {f}")
    if findings["ERROR"]:
        return
    config = dict(kv.split("=", 1) for line in open(f"{d}/config.txt") for kv in line.split() if "=" in kv)
    profile, repeats = config["profile"], int(config["repeats"])
    with open(f"{d}/config.txt") as f:
        ios = f.readline().split("io=")[1].split(" repeats=")[0].split()  # "buffered direct" for --io both
    rows = profile_rows(profile)
    runs = load_jsonl(f"{d}/runs.jsonl")
    warm = load_jsonl(f"{d}/warmup.jsonl")
    want = len(rows) * repeats * len(ios)
    if len(runs) != want:
        note("ERROR", f"{len(runs)} recorded runs, expected {want} ({len(rows)} rows x {repeats} repeats x {len(ios)} I/O modes)")
    block_warmup = int(config.get("block_warmup", 0))
    if len(warm) != block_warmup * repeats * len(ios):
        note("ERROR", f"{len(warm)} warm-up runs, expected {block_warmup * repeats * len(ios)}")

    order = list(csv.DictReader(open(f"{d}/order.tsv"), delimiter="\t"))
    if len(order) != len(runs) + len(warm):
        note("ERROR", f"order.tsv has {len(order)} rows, expected {len(runs) + len(warm)}")
    for o in order:
        if o.get("quiesce_timed_out") == "yes":
            note("FLAG", f"device not quiet after {o['quiesce_s']} s before {o['id']}")

    for r in runs:
        raw = f"{d}/raw/{r['label']}"
        missing = [f for f in ("appends.csv", "syncs.csv", "roots.csv", "series.csv") if not os.path.exists(f"{raw}/{f}")]
        if missing:
            note("ERROR", f"{r['label']}: raw files missing: {', '.join(missing)}")
        if r["contract"] != "ab":
            if r.get("acks_before_durable", 0):
                note("ERROR", f"{r['label']}: {r['acks_before_durable']} acknowledgements before a sync covered the record")
            if r["durable_ns"] != r["ack_ns"]:
                note("ERROR", f"{r['label']}: group-sync durable latency differs from append latency")
            if "acks_checked_batches" in r and r["acks_checked_batches"] == 0:
                note("ERROR", f"{r['label']}: no acknowledged batch was checked against the syncs")
        if r.get("failure"):
            note("ERROR", f"{r['label']}: the run stopped on a failure: {r['failure']}")
        if r.get("recycle"):
            if not r.get("preseed_bytes"):
                note("ERROR", f"{r['label']}: segment reuse without a pre-filled pool")
            if r.get("recycle_misses"):
                note("RERUN", f"{r['label']}: {r['recycle_misses']} segments were fresh files because the reuse pool ran dry")
        if r["truncated"]:
            note("RERUN", f"{r['label']}: truncated by --max-gib")
        resident = r.get("segment_pages_resident_fraction")
        if r["io"] == "direct" and not (isinstance(resident, (int, float)) and resident <= 0.01):
            note("RERUN", f"{r['label']}: segment pages resident ({resident}); not direct I/O")
        if r.get("overloaded") or r.get("unsent_in_window") or r.get("unfinished_at_end"):
            note("FLAG", f"{r['label']}: overloaded or incomplete in window (latency includes lower bounds)")
        if r.get("not_durable_at_end"):
            note("FLAG", f"{r['label']}: {r['not_durable_at_end']} appends never covered by a root or flush")
        # The analysis rule for A+B: a flush that falls behind measures writes, not durable appends.
        if r["contract"] == "ab" and r.get("bg_flush_mib") and not (
                r["unsynced_bytes_max"] <= 2 * r["bg_flush_mib"] * 2**20 and r["roots"] >= 1 and r["flushes"] > 0):
            note("RERUN", f"{r['label']}: A+B flush fell behind (unsynced max {r['unsynced_bytes_max'] / 2**20:,.0f} MiB, {r['flushes']} flushes, {r['roots']} roots)")

    # Rows that set prealloc or an age trigger must be identifiable in the results.
    def col(row, i, default):
        return row[i] if len(row) > i else default
    pre_rows = sum(1 for row in rows if col(row, 9, "-") in ("yes", "grow"))
    age_rows = sum(1 for row in rows if col(row, 10, "0") != "0")
    pre = [r for r in runs if r["prealloc"]]
    if config.get("prealloc", "no") == "no" and len(pre) != pre_rows * repeats * len(ios):
        note("ERROR", f"{len(pre)} preallocated runs, expected {pre_rows * repeats * len(ios)}")
    if any("-ayes-" not in r["label"] and "-agrow-" not in r["label"] for r in pre):
        note("ERROR", "a preallocated run is not labelled -ayes- or -agrow-")
    age = [r for r in runs if r.get("bg_flush_ms")]
    if len(age) != age_rows * repeats * len(ios):
        note("ERROR", f"{len(age)} size+age flush runs, expected {age_rows * repeats * len(ios)}")
    for r in age:
        if r["offered_appends_per_s"] != "closed" and not r.get("age_flushes"):
            note("FLAG", f"{r['label']}: age trigger never fired at an offered load")

    # Variability: flagged for investigation, never discarded.
    groups = defaultdict(list)
    for r in runs:
        groups[r["label"].rsplit("-rep", 1)[0]].append(r)
    for key, rs in sorted(groups.items()):
        rates = [r["appends_per_s"] for r in rs]
        if len(rates) > 1 and statistics.mean(rates):
            cv = statistics.stdev(rates) / statistics.mean(rates) * 100
            if cv > 10:
                worst = min(rs, key=lambda r: r["appends_per_s"])
                note("FLAG", f"{key}: cv {cv:.0f}% (lowest {worst['appends_per_s']:.0f}/s in {worst['label']}); check order.tsv and raw/series.csv")

    if not (os.path.exists(d + ".tar.gz") and os.path.exists(d + ".tar.gz.sha256")):
        note("ERROR", "the results archive (.tar.gz and .sha256 next to the directory) is missing")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(64)
    main(sys.argv[1])
    for level in ("ERROR", "RERUN", "FLAG"):
        for msg in findings[level]:
            print(f"{level:5} {msg}")
    status = 1 if findings["ERROR"] else 2 if findings["RERUN"] else 0
    print({0: "OK", 1: "ERRORS: the result set can't be used as is", 2: "RERUN the runs listed"}[status]
          + f" ({len(findings['FLAG'])} flags to investigate)")
    sys.exit(status)
