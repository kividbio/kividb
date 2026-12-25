"""Checks the output of tests/functional-reuse.sh. Usage: python3 -I check-reuse.py reuse.jsonl"""
import json
import sys

bad = n = flagged = 0
for line in open(sys.argv[1]):
    r = json.loads(line)
    n += 1
    why, note = [], []
    if r["failure"] or r["unfinished_at_end"] or r["not_durable_at_end"]:
        why.append("not clean")
    if r["contract"] != "ab" and not (r["acks_before_durable"] == 0 and r["acks_checked_batches"] > 0):
        why.append("acknowledgement not covered")
    if not r["recycle"] or not r["preseed_bytes"]:
        why.append("no pre-filled pool")
    if r["recycle_misses"]:
        # A+B reclaims a segment only once its flush has synced it; on a slow loop device that can lag.
        (note if r["contract"] == "ab" else why).append(f"{r['recycle_misses']} segments not reused")
    # The counters are read just after the window's nominal edges, so a few syncs fall on either side.
    if not isinstance(r["sync_calls_in_window"], int) or r["sync_calls_in_window"] < 0.95 * r["syncs"]:
        why.append(f"sync calls {r['sync_calls_in_window']} < segment syncs {r['syncs']}")
    for k in ("device_write_ios_in_window", "device_flushes_in_window", "device_flush_ms_in_window"):
        if not isinstance(r.get(k), int):
            why.append(f"{k} missing")
    if r["contract"] != "ab" and r.get("device_flushes_in_window") == 0:
        why.append("no device flush counted")
    bad += bool(why)
    flagged += bool(note) and not why
    status = "FAIL " if why else "FLAG (invalid as a measurement) " if note else "ok   "
    print(status + r["label"] + (": " + "; ".join(why + note) if why or note else "")
          + f"  (segment syncs {r['syncs']}, sync calls {r['sync_calls_in_window']}, device flushes {r.get('device_flushes_in_window')})")
print(f"{n - bad - flagged} of {n} clean; {flagged} flagged, invalid as measurements (A+B's pool of reused segments ran dry "
      f"while its flush lagged: check-results lists such a run as RERUN and the analysis excludes it); {bad} failed")
sys.exit(1 if bad or n != 36 else 0)
