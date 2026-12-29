import json
import sys
from collections import defaultdict

rows = defaultdict(list)
for path in sys.argv[1:]:
    for line in open(path):
        if not line.startswith("RESULT"):
            continue
        d = json.loads(line[7:])
        server = d["label"].split(" ")[0]
        rows[(server, d["variant"], d["rate"])].append(d)
        print("%-22s %-9s %5d qps=%7.0f wps=%6.0f sp50=%6.1f sp99=%6.1f wp50=%6.1f wp99=%7.1f werr=%d serr=%d" % (
            d["label"], d["variant"], d["rate"], d["qps"], d["wps"], d["s_p50"], d["s_p99"],
            d["w_p50"], d["w_p99"], d["w_err"], d["s_err"]))
print()
print("server variant rate : qps range | wps range | s_p99 range")
for k in sorted(rows):
    v = rows[k]
    q = [x["qps"] for x in v]
    w = [x["wps"] for x in v]
    p = [x["s_p99"] for x in v]
    print("%-16s %-9s %5d : %5.0f-%5.0f | %5.0f-%5.0f | %5.1f-%5.1f (n=%d)" % (
        k[0], k[1], k[2], min(q), max(q), min(w), max(w), min(p), max(p), len(v)))
