"""Checks the output of tests/functional-adaptive.sh. Usage: python3 -I check-adaptive.py adaptive.jsonl"""
import json
import sys

bad = n = 0
for line in open(sys.argv[1]):
    r = json.loads(line)
    n += 1
    lab = r["label"].split("-", 1)[1]
    why = []
    if "exit" in r:
        why.append(f"exited {r['exit']} (124: still running after 60 s)")
    elif lab.startswith("neg-"):
        if not (isinstance(r["acks_before_durable"], int) and r["acks_before_durable"] > 0):
            why.append("negative control not flagged")
    else:
        if r["failure"] or r["unfinished_at_end"] or r["not_durable_at_end"]:
            why.append("not clean")
        if not (r["acks_before_durable"] == 0 and r["acks_checked_batches"] > 0):
            why.append("acknowledgement not covered")
        if r["recycle_misses"]:
            why.append(f"{r['recycle_misses']} segments not reused")
        if r["contract"] != "badapt" or r["adaptive_plain_batches"] is None:
            why.append("not adaptive")
        elif lab.startswith("changing") and not (r["adaptive_switches"] and r["adaptive_plain_batches"] and r["adaptive_pipelined_batches"]):
            why.append("changing load never switched")
        if lab == "bound-1mib" and r["unsynced_bytes_max"] > 2 * r["pipe_max_bytes"]:
            why.append("unsynced past twice the bound")
    bad += bool(why)
    extra = "" if "exit" in r else (f"  (plain {r.get('adaptive_plain_batches')}, pipelined {r.get('adaptive_pipelined_batches')}, "
                                    f"switches {r.get('adaptive_switches')}, records per write {r.get('records_per_write')}, "
                                    f"uncovered {r.get('acks_before_durable')})")
    print(("ok   " if not why else "FAIL ") + r["label"] + (": " + "; ".join(why) if why else "") + extra)
print(f"{n - bad} of {n} as expected")
sys.exit(1 if bad or n != 26 else 0)
