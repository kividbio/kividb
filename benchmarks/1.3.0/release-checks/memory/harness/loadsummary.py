#!/usr/bin/env python3
"""Snapshot load table from loadtime.csv (written by loadtime.sh).

    python3 loadsummary.py <loadtime.csv> > section.md

One row per (dump written by, loaded by): median of the repetitions, with the range of the load time.
Columns follow the 1.2.1 suite: load s (engine log), start to first PONG, peak RSS during the load (VmHWM),
RSS after the load, used_memory, keys.
"""
import csv
import statistics as st
import sys
from collections import defaultdict

GIB = 1024 ** 3
NAMES = {"kividb-1.3.0": "1.3.0", "kividb-1.2.2": "1.2.2"}


def main(path):
    rows = list(csv.DictReader(open(path)))
    g = defaultdict(list)
    for r in rows:
        g[(r["writer"], r["reader"])].append(r)
    print("## Snapshot load: 30M keys x 1 KB, dump written by each build and loaded by each build\n")
    print("Medians of the repetitions; the load time also gives the range. *Load s* runs from the engine's "
          "\"Found dump.kdb\" log line to its \"Loaded N keys\" line; *start to first PONG* from `docker run` to the first "
          "answer; *peak RSS* is the process's VmHWM over the whole load; *RSS after* is 10 s after the first answer.\n")
    print("| dump written by | loaded by | runs | load s (engine log) | start to first PONG s | peak RSS during load GiB | RSS after load GiB | used_memory GiB | keys |")
    print("|---|---|---:|---|---:|---:|---:|---:|---:|")
    out = []
    for (w, rd), rs in sorted(g.items(), key=lambda kv: (kv[0][1] != "kividb-1.3.0", kv[0][0] != "kividb-1.3.0")):
        ok = [r for r in rs if r["start_to_pong_s"] != "FAIL"]
        ll = [float(r["log_load_s"]) for r in ok if r["log_load_s"]]
        sp = [float(r["start_to_pong_s"]) for r in ok]
        hw = [int(r["vmhwm_kb"]) * 1024 / GIB for r in ok]
        ra = [int(r["rss_10s_kb"]) * 1024 / GIB for r in ok]
        um = [int(r["used_10s"]) / GIB for r in ok]
        keys = sorted({r["dbsize"] for r in ok})
        print(f"| {NAMES[w]} | {NAMES[rd]} | {len(ok)} | {st.median(ll):.1f} ({min(ll):.1f}-{max(ll):.1f}) | "
              f"{st.median(sp):.1f} | {st.median(hw):.2f} | {st.median(ra):.2f} | {st.median(um):.2f} | {','.join(f'{int(k):,}' for k in keys)} |")
        out.append({"written_by": NAMES[w], "loaded_by": NAMES[rd], "runs": len(ok), "load_s_values": ll,
                    "start_to_pong_s_values": sp, "peak_rss_gib_values": hw, "rss_after_gib_values": ra,
                    "used_memory_gib_values": um, "keys": keys})
    import json
    json.dump(out, open(path.replace("loadtime.csv", "loadtime-summary.json"), "w"), indent=1)


main(sys.argv[1])
