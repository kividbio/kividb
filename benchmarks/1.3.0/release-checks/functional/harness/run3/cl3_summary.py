#!/usr/bin/env python3
"""cl3_summary.py <dir with res-<build>-c<cycle>/ dirs>: one JSON line per row (kill -9, manual failover, reshard) per pass."""
import glob, json, os, re, sys

root = sys.argv[1]
rows = []

def clw(d):
    try:
        last = [l for l in open(os.path.join(d, "clw.out")) if l.startswith("{")][-1]
        return json.loads(last)
    except Exception:
        return {}

for rd in sorted(glob.glob(os.path.join(root, "res-*-c*"))):
    m = re.match(r"res-(.*)-c(\d+)$", os.path.basename(rd))
    build = "1.3.0" if m.group(1) in ("130", "1.3.0-rc3") else "1.2.2"
    cyc = int(m.group(2))
    for sd in sorted(glob.glob(os.path.join(rd, "p3-f[12]-*")) + glob.glob(os.path.join(rd, "p2a-r*-*"))):
        name = os.path.basename(sd)
        ev = open(os.path.join(sd, "events.log")).read() if os.path.exists(os.path.join(sd, "events.log")) else ""
        c = clw(sd)
        row = {"build": build, "cycle": cyc, "scenario": name.split("-")[0] + "-" + name.split("-")[1],
               "acked": c.get("acked_writes"), "unknown": c.get("unknown_writes"), "not_found": c.get("lost"),
               "stale": c.get("stale"), "wrong_value": c.get("wrong"), "list_lost": c.get("list_lost"),
               "list_dup": c.get("list_dup"), "read_errors": c.get("read_errors")}
        mm = re.search(r"promoted (\S+) after ([\d.]+) s", ev)
        if mm:
            row["promoted"] = mm.group(1)
            row["promoted_after_s"] = float(mm.group(2))
        mm = re.search(r"link up after ([\d.]+) s", ev)
        if mm:
            row["rejoin_s"] = float(mm.group(1))
        mm = re.search(r"reshard-end round (\d) rc=(\d+) seconds=([\d.]+)", ev)
        if mm:
            row["round"] = int(mm.group(1)); row["rc"] = int(mm.group(2)); row["seconds"] = round(float(mm.group(3)), 2)
        bc = os.path.join(sd, "bigcheck.txt")
        if os.path.exists(bc):
            row["bigcheck"] = open(bc).read().strip().splitlines()[-1]
        rows.append(row)
print(json.dumps(rows, indent=1))
