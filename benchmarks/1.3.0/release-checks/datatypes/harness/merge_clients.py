"""merge_clients.py OUT_DIR NCLIENTS: combine the memtier results of the load-generator VMs.

OUT_DIR/client1 .. clientN hold one memtier JSON/txt per label (every client ran the
same run at the same time, each with 1/N of the threads). The merged OUT_DIR/<label>.json
has throughput and bandwidth summed, the request count summed, the percentile latencies
and the average latency averaged across the clients (the clients run the same load, so
their histograms are alike), the client CPU as the busiest client's, and the duration as
the longest. OUT_DIR/<label>.txt is the clients' text outputs one after the other.
"""
import copy
import json
import os
import sys

out, n = sys.argv[1], int(sys.argv[2])
dirs = [os.path.join(out, f"client{i + 1}") for i in range(n)]
labels = sorted(f[:-5] for f in os.listdir(dirs[0]) if f.endswith(".json"))
merged = 0
for label in labels:
    js = []
    for d in dirs:
        try:
            js.append(json.load(open(os.path.join(d, label + ".json"))))
        except (OSError, ValueError):
            break
    if len(js) != n:
        continue
    m = copy.deepcopy(js[0])
    a = m["ALL STATS"]
    ts = [j["ALL STATS"]["Totals"] for j in js]
    t = a["Totals"]
    for k in ("Ops/sec", "Count", "KB/sec", "KB/sec RX", "KB/sec TX", "Hits/sec", "Misses/sec"):
        if k in t:
            t[k] = sum(x.get(k, 0) for x in ts)
    for k in ("Average Latency", "Min Latency", "Max Latency"):
        if k in t:
            t[k] = sum(x[k] for x in ts) / n if k != "Max Latency" else max(x[k] for x in ts)
    pl = t.get("Percentile Latencies", {})
    for k in list(pl):
        if not isinstance(pl[k], (int, float)):
            del pl[k]
            continue
        pl[k] = sum(x["Percentile Latencies"][k] for x in ts) / n
    cpus = [j["ALL STATS"].get("CPU", {}).get("avg_cpu_utilization_pct") for j in js]
    cpus = [c for c in cpus if c is not None]
    if cpus and "CPU" in a:
        a["CPU"]["avg_cpu_utilization_pct"] = max(cpus)
    rts = [j["ALL STATS"].get("Runtime", {}).get("Total duration", 0) for j in js]
    if "Runtime" in a:
        a["Runtime"]["Total duration"] = max(rts)
    json.dump(m, open(os.path.join(out, label + ".json"), "w"))
    with open(os.path.join(out, label + ".txt"), "w") as fh:
        for d in dirs:
            p = os.path.join(d, label + ".txt")
            if os.path.exists(p):
                fh.write(open(p, errors="replace").read())
    merged += 1
print(f"merged {merged} runs from {n} clients")
