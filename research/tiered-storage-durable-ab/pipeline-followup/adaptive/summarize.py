"""Summarize runs.jsonl from run.sh: medians across repeats, spread, and the contracts side by side.

Usage: python3 -I summarize.py results/<host>-<ts>/runs.jsonl > summary.md
"""
import json
import statistics
import sys
from collections import defaultdict

KEY = ("io", "value", "producers", "depth", "group", "root_ms", "bg_flush_mib", "queue", "offered_appends_per_s", "prealloc", "recycle", "depth_schedule")


def load(path):
    runs = []
    with open(path) as f:
        for line in f:
            line = line.strip()
            if line.startswith("{"):
                runs.append(json.loads(line))
    return runs


def ms(ns):
    return ns / 1e6


def med(xs):
    return statistics.median(xs) if xs else 0.0


def spread(xs):
    if len(xs) < 2:
        return "n=1"
    m = statistics.mean(xs)
    cv = statistics.stdev(xs) / m * 100 if m else 0.0
    return f"{min(xs):.0f}-{max(xs):.0f} (cv {cv:.0f}%)"


def cv(xs):
    if len(xs) < 2:
        return 0.0
    m = statistics.mean(xs)
    return statistics.stdev(xs) / m * 100 if m else 0.0


def main():
    runs = load(sys.argv[1])
    if not runs:
        print("no runs")
        return
    groups = defaultdict(lambda: defaultdict(list))
    for r in runs:
        r.setdefault("offered_appends_per_s", "closed")
        r.setdefault("bg_flush_ms", 0)
        r["bg"] = f'{r["bg_flush_mib"]}+{r["bg_flush_ms"]}ms' if r["bg_flush_ms"] else r["bg_flush_mib"]
        k = tuple(str(r.get(x)) for x in KEY)
        groups[k][(r["contract"], r["group"], r["bg"])].append(r)

    print("# X06 append-contract comparison\n")
    print(f"{len(runs)} runs. Medians across repeats; spread is min-max and coefficient of variation of append rate.")
    print("Append = when the caller may proceed; durable = when a crash can no longer lose the record.")
    print("bsync1/bgroup are durable at append. ab is durable at the root (or background flush) that covers it.")
    print("Offered 'closed' = closed loop (latency from submission, at saturation). A number = open loop at that")
    print("rate: latency runs from each append's due time, and appends never sent count as completing at the end.\n")
    buffered_direct = [r["label"] for r in runs if r["io"] == "direct" and isinstance(r.get("segment_pages_resident_fraction"), (int, float)) and r["segment_pages_resident_fraction"] > 0.01]
    if buffered_direct:
        print(f"**Direct runs whose segments stayed in the page cache (not direct I/O; discard) ({len(buffered_direct)}):** " + ", ".join(buffered_direct[:10]) + "\n")
    lower = [f"{r['label']} ({r.get('unsent_in_window', 0)} unsent, {r.get('unfinished_at_end', 0)} unfinished)" for r in runs if r.get("unsent_in_window") or r.get("unfinished_at_end")]
    if lower:
        print(f"**Runs whose latency includes lower bounds for appends never sent or never completed ({len(lower)}):** " + ", ".join(lower[:10]) + "\n")
    over = [r["label"] for r in runs if r.get("overloaded")]
    if over:
        print(f"**Overloaded (achieved below 95% of offered; latency includes the backlog) ({len(over)}):** " + ", ".join(over[:10]) + "\n")
    trunc = [r["label"] for r in runs if r["truncated"]]
    late = [r["label"] for r in runs if r["not_durable_at_end"]]
    if trunc:
        print(f"**Truncated by the disk budget; throughput and latency not valid ({len(trunc)}):** " + ", ".join(trunc[:10]) + "\n")
    if late:
        print(f"**Runs with appends never covered by a root before the end ({len(late)}):** " + ", ".join(late[:10]) + "\n")

    early = [f"{r['label']} ({r['acks_before_durable']})" for r in runs if r["contract"] != "ab" and r.get("acks_before_durable")]
    if early:
        print(f"**INVALID: B-contract runs that acknowledged records before a sync covered them ({len(early)}):** " + ", ".join(early[:10]) + "\n")

    print("## Throughput and latency\n")
    print("| io | value | producers x depth | offered/s | root ms | contract | group | bg flush MiB(+age) | appends/s (median) | spread | x vs bgroup | append p50/p99/p99.9 ms | durable p50/p99/p99.9 ms | append p99 ms during / outside root | syncs/s | sync p99 ms | root p99 ms | unsynced max MiB | queued max (MiB) | blocked % | CPU us/append |")
    print("|" + "---|" * 21)
    storage = []
    unstable = []
    for k in sorted(groups):
        io, value, producers, depth, _group, root_ms, _bg, queue, offered, prealloc, recycle, schedule = k
        if schedule not in ("", "None"):
            depth = f"({schedule.replace(':', '/')} changing)"
        producers = f"{producers}{' prealloc' if prealloc == 'True' else ''}{' recycle' if recycle == 'True' else ''}"
        byc = groups[k]
        base = [r["appends_per_s"] for (c, _, _), rs in byc.items() if c == "bgroup" for r in rs]
        base_med = med(base)
        for (contract, group, bg) in sorted(byc, key=lambda x: ({"bsync1": 0, "bgroup": 1, "bpipe": 2, "badapt": 3, "ab": 4}[x[0]], x[1], str(x[2]))):
            rs = byc[(contract, group, bg)]
            rate = [r["appends_per_s"] for r in rs]
            if cv(rate) > 10:
                unstable.append(f"{io} v{value} p{producers}x{depth} offered {offered} {contract} g{group} f{bg}: cv {cv(rate):.0f}%")

            def m(f):
                return med([f(r) for r in rs])

            ratio = f"{med(rate) / base_med:.2f}" if base_med else "-"
            print(
                f"| {io} | {value} | {producers}x{depth} | {offered} | {root_ms} | {contract} | {group} | {bg} | "
                f"{med(rate):.0f} | {spread(rate)} | {ratio} | "
                f"{ms(m(lambda r: r['ack_ns']['p50'])):.3f} / {ms(m(lambda r: r['ack_ns']['p99'])):.3f} / {ms(m(lambda r: r['ack_ns']['p999'])):.3f} | "
                f"{ms(m(lambda r: r['durable_ns']['p50'])):.3f} / {ms(m(lambda r: r['durable_ns']['p99'])):.3f} / {ms(m(lambda r: r['durable_ns']['p999'])):.3f} | "
                f"{ms(m(lambda r: r['ack_ns_during_root']['p99'])):.3f} / {ms(m(lambda r: r['ack_ns_outside_root']['p99'])):.3f} | "
                f"{m(lambda r: r['syncs_per_s']):.0f} | {ms(m(lambda r: r['sync_ns']['p99'])):.3f} | {ms(m(lambda r: r['root_ns']['p99'])):.3f} | "
                f"{m(lambda r: r['unsynced_bytes_max']) / 2**20:.1f} | {m(lambda r: r['queued_max']):.0f} ({m(lambda r: r.get('queued_bytes_max', 0)) / 2**20:.2f}) | "
                f"{m(lambda r: r['producer_blocked_fraction']) * 100:.1f} | {m(lambda r: r['cpu_us_per_append']):.1f} |"
            )
            dev = [r.get("device_bytes_per_payload_byte") for r in rs if r.get("device_bytes_per_payload_byte") is not None]
            storage.append(
                f"| {io} | {value} | {producers}x{depth} | {offered} | {contract} | {group} | {bg} | "
                f"{m(lambda r: r['records_per_write']):.2f} | {m(lambda r: r['write_amplification']):.3f} | "
                f"{m(lambda r: r.get('wa_record_overhead', 0)):.3f} | {m(lambda r: r.get('wa_batch_padding', 0)):.3f} | "
                f"{med(dev):.3f} |" if dev else
                f"| {io} | {value} | {producers}x{depth} | {offered} | {contract} | {group} | {bg} | "
                f"{m(lambda r: r['records_per_write']):.2f} | {m(lambda r: r['write_amplification']):.3f} | "
                f"{m(lambda r: r.get('wa_record_overhead', 0)):.3f} | {m(lambda r: r.get('wa_batch_padding', 0)):.3f} | n/a |"
            )
    print("\n## Batches, outstanding appends, syncs and durability\n")
    print("Batch = records per segment write (window). Outstanding = appends submitted and not yet acknowledged (sampled every 2 ms).")
    print("acks before durable = B-contract acknowledgements sent before a sync covered the record; must be 0.\n")
    print("| io | value | producers x depth | offered/s | contract | bg flush MiB(+age) | batch p50 / p99 / max | outstanding mean / max | syncs/s | age flushes | durable p50 / p99 ms | acks before durable |")
    print("|" + "---|" * 12)
    for k in sorted(groups):
        io, value, producers, depth, _group, root_ms, _bg, queue, offered, prealloc, recycle, schedule = k
        if schedule not in ("", "None"):
            depth = f"({schedule.replace(':', '/')} changing)"
        producers = f"{producers}{' prealloc' if prealloc == 'True' else ''}{' recycle' if recycle == 'True' else ''}"
        for (contract, group, bg), rs in sorted(groups[k].items(), key=lambda x: ({"bsync1": 0, "bgroup": 1, "bpipe": 2, "badapt": 3, "ab": 4}[x[0][0]], x[0][1], str(x[0][2]))):
            def m(f):
                return med([f(r) for r in rs])
            b = lambda f: m(lambda r: r.get("batch_records", {}).get(f, 0))
            print(
                f"| {io} | {value} | {producers}x{depth} | {offered} | {contract} | {bg} | "
                f"{b('p50'):.0f} / {b('p99'):.0f} / {b('max'):.0f} | {m(lambda r: r['queued_mean']):.1f} / {m(lambda r: r['queued_max']):.0f} | "
                f"{m(lambda r: r['syncs_per_s']):.0f} | {m(lambda r: r.get('age_flushes', 0)):.0f} | "
                f"{ms(m(lambda r: r['durable_ns']['p50'])):.3f} / {ms(m(lambda r: r['durable_ns']['p99'])):.3f} | "
                f"{sum(r.get('acks_before_durable', 0) for r in rs) if contract != 'ab' else '-'} |"
            )

    print("\n## Bytes written per payload byte\n")
    print("Segment-file bytes / payload = 1 + record overhead (header and CRC) + batch padding (alignment). Device bytes come from")
    print("/sys/class/block/<dev>/stat over the window: they add filesystem metadata and journal, checkpoint files and anything else on the device.\n")
    print("| io | value | producers x depth | offered/s | contract | group | bg flush MiB | records per write | segment bytes / payload | record overhead | batch padding | device bytes / payload |")
    print("|" + "---|" * 12)
    for line in storage:
        print(line)
    if unstable:
        print("\n**Unstable (append-rate cv above 10%):**\n")
        for u in unstable:
            print(f"- {u}")


if __name__ == "__main__":
    main()
