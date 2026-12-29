"""prof_ir.py RESULTS_DIR

Reads ir-kividb.txt (measure.sh's "LABEL TAG INSTRUCTIONS" lines, two passes: v130 = KiviDB 1.3.0,
v122 = KiviDB 1.2.2) and ir-redis.txt (callgrind-redis.sh, two passes) from RESULTS_DIR; writes ir.md
and adds "instructions_per_command" to summary.json. Each count is the mean of the two passes."""
import json
import os
import sys

RES = sys.argv[1]
ROWS = ["GET-100", "SET-100", "GET-1K", "SET-1K", "MIX-100", "INCR", "DEL", "GET-100-TTL"]
acc = {}
for fn in ("ir-kividb.txt", "ir-redis.txt"):
    for line in open(os.path.join(RES, fn)):
        p = line.split()
        if len(p) == 3 and p[2].isdigit() and p[0] in ROWS:
            acc.setdefault((p[0], p[1]), []).append(int(p[2]))


def m(label, tag):
    v = acc.get((label, tag), [])
    return sum(v) / len(v) if v else None, (min(v), max(v)) if v else None


pct = lambda a, b: f"{(a - b) * 100.0 / b:+.1f}%"
out = ["| workload | KiviDB 1.2.2 | KiviDB 1.3.0 | 1.3.0 vs 1.2.2 | Redis 8.10.3 | 1.3.0 vs Redis | passes (1.2.2 / 1.3.0 / Redis) |", "|---|---:|---:|---:|---:|---:|---|"]
js = {}
for r in ROWS:
    a, ar = m(r, "v122")
    b, br = m(r, "v130")
    c, cr = m(r, "redis-8.10.3")
    js[r] = {"kividb_1_2_2": a, "kividb_1_3_0": b, "redis_8_10_3": c}
    out.append(f"| {r} | {a:,.0f} | {b:,.0f} | {pct(b, a)} | {c:,.0f} | {pct(b, c)} | "
               f"{'/'.join(str(x) for x in acc[(r, 'v122')])} ; {'/'.join(str(x) for x in acc[(r, 'v130')])} ; {'/'.join(str(x) for x in acc[(r, 'redis-8.10.3')])} |")
open(os.path.join(RES, "ir.md"), "w", newline="\n").write("\n".join(out) + "\n")
sj = os.path.join(RES, "summary.json")
s = json.load(open(sj))
s["instructions_per_command"] = js
json.dump(s, open(sj, "w", newline="\n"), indent=1, sort_keys=True)
print("\n".join(out))
