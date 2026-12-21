"""Machine-readable copy of every table row: results/summary.json.
Usage (from this folder): CAND=kividb-130 BASE=kividb-122 python make_summary.py <parse.py summary of the main session> <parse.py summary of the worker-count session> <out.json>"""
import json, os, statistics as st, sys
import charts as C
main = [r for r in json.load(open(sys.argv[1])) if r["pass"] in ("p1", "p2", "p3")]
thr = json.load(open(sys.argv[2]))
name = {"kividb-130": "1.3.0", "kividb-122": "1.2.2"}
out = {"search": [], "ingest_memory": [], "comparison": [], "worker_count_search": [], "worker_count_ingest": []}
for ds in C.DS:
    for e in (C.CAND, C.BASE):
        for k, s in sorted(C.search_agg(main, e, ds).items(), key=lambda kv: (kv[0][1], kv[0][0])):
            out["search"].append({"dataset": C.SHORT[ds], "build": name[e], "ef": s["ef"], "clients": s["parallel"], "qps_pass_medians": s["pass_meds"],
                "qps_median": s["median_rps"], "spread_pct": s["spread_pct"], "recall": s["recall"], "p50_ms": s["p50_ms"], "p95_ms": s["p95_ms"], "p99_ms": s["p99_ms"], "p999_ms": s["p999_ms"]})
        rr = sorted(C.pick(main, e, ds), key=lambda r: r["pass"])
        out["ingest_memory"].append({"dataset": C.SHORT[ds], "build": name[e], "ingest_s_by_pass": [r["ingest_s"] for r in rr],
            "rss_bytes_per_vector_by_pass": [r["post_rss"] / r["post_keys"] for r in rr], "peak_rss_bytes_by_pass": [r["peak_rss"] for r in rr],
            "after_delete_rss_bytes_pass3": [r.get("after_delete_rss") for r in rr if r["pass"] == "p3"]})
for r in C.regression_rows(main):
    out["comparison"].append({"dataset": C.SHORT[r["ds"]], "ef": r["ef"], "clients": r["par"], "qps_1.3.0": r["b"]["median_rps"], "qps_1.2.2": r["a"]["median_rps"],
        "ratio": r["ratio"], "spread_pct": r["noise"], "verdict": r["verdict"], "recall_1.3.0": r["b"]["recall"], "recall_1.2.2": r["a"]["recall"]})
cfg = {"kividb-130": "1.3.0 default", "kividb-130t32": "1.3.0 --threads 32", "kividb-122": "1.2.2 default"}
for x in thr:
    for s in x["searches"]:
        out["worker_count_search"].append({"dataset": C.SHORT[x["dataset"]], "config": cfg[x["engine"]], "pass": x["pass"], "ef": s["ef"], "clients": s["parallel"],
            "qps_median": s["median_rps"], "recall": s["recall"], "p99_ms": s["p99_ms"]})
    out["worker_count_ingest"].append({"dataset": C.SHORT[x["dataset"]], "config": cfg[x["engine"]], "pass": x["pass"], "ingest_s": x["ingest_s"]})
json.dump(out, open(sys.argv[3], "w"), indent=1)
print({k: len(v) for k, v in out.items()})
