"""Assemble results/tables.md and results/summary.json for the three-configuration session.
Usage: python make_results.py <summary_all.json (parse.py, main session)> <summary_threads.json (earlier 16-worker session)>
                              <tables_main.md (charts.py)> <raw dir of the main session> <out tables.md> <out summary.json>
Also writes the data for chart_threads.py to <out summary.json> (key worker_count_search)."""
import collections, glob, json, os, re, statistics as st, sys
sys.argv_saved = list(sys.argv)
main_path, thr_path, main_md, rawdir, out_md, out_json = sys.argv[1:7]
runs = json.load(open(main_path))
thr = json.load(open(thr_path))
SH = {"h-and-m-2048-angular-filters": "h-and-m", "dbpedia-openai-100K-1536-angular": "dbpedia-100K",
      "glove-25-angular": "glove-25", "dbpedia-openai-1M-1536-angular": "dbpedia-1M"}
ORDER = ["h-and-m", "dbpedia-100K", "glove-25", "dbpedia-1M"]
NAME = {"kividb-130": "1.3.0 default", "kividb-130t32": "1.3.0 --threads 32", "kividb-122": "1.2.2 default"}
P = ("p1", "p2", "p3")
f0 = lambda v: f"{v:,.0f}"
D = collections.defaultdict(dict); I = collections.defaultdict(dict)
for x in runs:
    if x["pass"] not in P:
        continue
    ds = SH[x["dataset"]]
    I[(ds, x["engine"])][x["pass"]] = x
    for s in x["searches"]:
        D[(ds, s["ef"], s["parallel"], x["engine"])][x["pass"]] = s
keys = sorted({k[:3] for k in D}, key=lambda k: (ORDER.index(k[0]), k[2], k[1]))
E3 = ["kividb-130", "kividb-130t32", "kividb-122"]

L = open(main_md).read().rstrip("\n").split("\n")
# the first heading of charts.py output is '### ...'; put a header above it
hdr = ["# Tables: vector search, 1.3.0 against 1.2.2", "",
       "Session of 2026-12-12 (UTC), 3 passes over four datasets, three configurations: 1.3.0 default (30 workers), 1.3.0 `--threads 32` (32 workers) and 1.2.2 default (30 workers).",
       "q/s = median over the passes of each pass's median of 3 repetitions. In the per-dataset tables 1.3.0 is first, 1.3.0 `--threads 32` second, 1.2.2 third. "
       "The comparison table at the end of this block is 1.3.0 default against 1.2.2.", ""]
out = hdr + L + [""]

out += ["## Per-pass summary (p1/p2/p3)", "",
        "Build order per pass: p1 1.3.0 default, `--threads 32`, 1.2.2; p2 1.2.2, `--threads 32`, 1.3.0 default; p3 `--threads 32`, 1.2.2, 1.3.0 default.", "",
        "| dataset | ef | clients | 1.3.0 default q/s (p1/p2/p3) | 1.3.0 --threads 32 q/s | 1.2.2 default q/s | 1.3.0 default / 1.2.2 | 1.3.0 --threads 32 / 1.2.2 | spread 1.3.0 default / 1.2.2 | recall (1.3.0 default, 1.3.0 t32, 1.2.2; p1/p2/p3) | p99 ms (same order; median of 3) |",
        "|---|---:|---:|---|---|---|---:|---:|---|---|---|"]
rows = []
for k in keys:
    g = {e: D[k + (e,)] for e in E3}
    q = {e: [g[e][p]["median_rps"] for p in P] for e in E3}
    m = {e: st.median(q[e]) for e in E3}
    sp = {e: 100 * (max(q[e]) - min(q[e])) / m[e] for e in E3}
    rc = {e: [g[e][p]["recall"] for p in P] for e in E3}
    p99 = {e: st.median(g[e][p]["p99_ms"] for p in P) for e in E3}
    rows.append(dict(k=k, q=q, m=m, sp=sp, rc=rc, p99=p99))
    out.append(f"| {k[0]} | {k[1]} | {k[2]} | {' / '.join(map(f0, q['kividb-130']))} | {' / '.join(map(f0, q['kividb-130t32']))} | {' / '.join(map(f0, q['kividb-122']))} | "
               f"{m['kividb-130']/m['kividb-122']:.3f} | {m['kividb-130t32']/m['kividb-122']:.3f} | {sp['kividb-130']:.1f}% / {sp['kividb-122']:.1f}% | "
               f"{' | '.join('/'.join(f'{v:.4f}' for v in rc[e]) for e in E3).replace(' | ', ' ; ')} | {' / '.join(f'{p99[e]:.2f}' for e in E3)} |")
out += ["", "| dataset | build | ingest s (p1/p2/p3) | RSS B/vector (p1/p2/p3) | peak RSS GiB (median) | after-delete RSS GiB (p3, 45 s after the delete) |", "|---|---|---|---|---:|---:|"]
for ds in ORDER:
    for e in E3:
        r = [I[(ds, e)][p] for p in P]
        out.append(f"| {ds} | {NAME[e]} | {' / '.join(f'{x['ingest_s']:.1f}' for x in r)} | {' / '.join(f0(x['post_rss']/x['post_keys']) for x in r)} | "
                   f"{st.median(x['peak_rss'] for x in r)/2**30:.2f} | {r[2].get('after_delete_rss', 0)/2**30:.2f} |")

# purge
out += ["", "## Memory after deleting everything (dbpedia-1M, upload then delete; `MEMORY PURGE` 60 s after the delete)", "",
        "| build | peak RSS GiB | RSS +5 s | +30 s | +45 s | +60 s | after `MEMORY PURGE` |", "|---|---:|---:|---:|---:|---:|---:|"]
purge = {}
for x in runs:
    if x["pass"] != "purge":
        continue
    ms, cr = x["mem_series"], x["cleanup_rel"]
    at = lambda dt: next(m[1] for m in ms if m[0] >= cr + dt) / 2**30
    vals = [x["peak_rss"] / 2**30, at(5), at(30), at(45), at(60), ms[-1][1] / 2**30]
    purge[x["engine"]] = vals
for e, nm in (("kividb-130", "1.3.0"), ("kividb-122", "1.2.2")):
    out.append(f"| {nm} | " + " | ".join(f"{v:.2f}" for v in purge[e]) + " |")

# thread counts
tc = collections.defaultdict(set)
for lg in sorted(glob.glob(os.path.join(rawdir, "p*", "suite.log"))):
    lab = None
    for line in open(lg, errors="replace"):
        m = re.match(r"(kividb-\w+): Threads:\s*(\d+).*threads-named-kividb=(\d+)", line)
        if m:
            tc[m.group(1)].add((int(m.group(3)), int(m.group(2))))
        m = re.match(r"(kividb-\w+): kividb_version=(\S+) workers-banner=\[\s*\*?\s*Worker threads : (\d+)", line)
        if m:
            tc[m.group(1) + "-w"].add(int(m.group(3)))
            tc[m.group(1) + "-v"].add(m.group(2))
nstarts = collections.Counter()
for lg in sorted(glob.glob(os.path.join(rawdir, "p*", "suite.log"))):
    for line in open(lg, errors="replace"):
        m = re.match(r"(kividb-\w+): kividb_version=", line)
        if m:
            nstarts[m.group(1)] += 1
out += ["", "## Worker count and threads per start (main session)", "",
        "| configuration | starts | `kividb_version` in INFO | workers in the startup banner | threads named `kividb` | all threads of the process |", "|---|---:|---|---|---|---|"]
for e in E3:
    named = sorted({a for a, b in tc[e]}); allt = sorted({b for a, b in tc[e]})
    out.append(f"| {NAME[e]} | {nstarts[e]} | {', '.join(sorted(tc[e+'-v']))} | {', '.join(map(str, sorted(tc[e+'-w'])))} | {', '.join(map(str, named))} | {', '.join(map(str, allt))} |")

# worker count section: rows of the earlier 16-worker session
WK = [("h-and-m", 128, 16), ("h-and-m", 128, 100), ("dbpedia-100K", 128, 16), ("dbpedia-100K", 128, 100), ("glove-25", 64, 100), ("glove-25", 128, 100)]
T = collections.defaultdict(dict); TI = collections.defaultdict(dict)
for x in thr:
    ds = SH[x["dataset"]]
    TI[(ds, x["engine"])][x["pass"]] = x["ingest_s"]
    for s in x["searches"]:
        T[(ds, s["ef"], s["parallel"], x["engine"])][x["pass"]] = s["median_rps"]
out += ["", "## Worker thread count at 100 clients", "",
        "Four configurations on the same rows. 30 workers (1.3.0 default), 32 workers (`--threads 32`) and 1.2.2's 30 workers are from the main session above "
        "(3 passes). The 16-worker column is the earlier session on a separate pair of VMs of the same sizes (session of 2026-12-09, also swedencentral), in which 1.3.0's default was 16 workers "
        "(half the CPUs), with 1.2.2's default measured in that session (2 passes, t1/t2); its ratio is against that session's 1.2.2.", "",
        "| dataset | ef | clients | 16 workers (earlier session) q/s (t1/t2) | 1.2.2 in that session | 16 workers / 1.2.2 | 30 workers (1.3.0 default) q/s (p1/p2/p3) | 32 workers (`--threads 32`) | 1.2.2 default (30) | 30 workers / 1.2.2 | 32 workers / 1.2.2 |",
        "|---|---:|---:|---|---|---:|---|---|---|---:|---:|"]
wrows = []
for k in WK:
    a16 = [T[k + ("kividb-130",)][p] for p in ("t1", "t2")]; b16 = [T[k + ("kividb-122",)][p] for p in ("t1", "t2")]
    r = next(x for x in rows if x["k"] == k)
    wrows.append(dict(k=k, a16=a16, b16=b16, r=r))
    out.append(f"| {k[0]} | {k[1]} | {k[2]} | {' / '.join(map(f0, a16))} | {' / '.join(map(f0, b16))} | {st.mean(a16)/st.mean(b16):.3f} | {' / '.join(map(f0, r['q']['kividb-130']))} | "
               f"{' / '.join(map(f0, r['q']['kividb-130t32']))} | {' / '.join(map(f0, r['q']['kividb-122']))} | {r['m']['kividb-130']/r['m']['kividb-122']:.3f} | {r['m']['kividb-130t32']/r['m']['kividb-122']:.3f} |")
open(out_md, "w", newline="\n").write("\n".join(out) + "\n")

# summary.json
S = {"search": [], "ingest_memory": [], "comparison_1.3.0_default_vs_1.2.2": [], "memory_after_delete": {}, "worker_count_search": [], "starts": {}}
for x in rows:
    k = x["k"]
    for e in E3:
        S["search"].append({"dataset": k[0], "config": NAME[e], "ef": k[1], "clients": k[2], "qps_pass_medians": x["q"][e], "qps_median": x["m"][e],
                            "spread_pct": x["sp"][e], "recall_by_pass": x["rc"][e], "p99_ms_median": x["p99"][e]})
    S["comparison_1.3.0_default_vs_1.2.2"].append({"dataset": k[0], "ef": k[1], "clients": k[2], "qps_1.3.0_default": x["m"]["kividb-130"], "qps_1.3.0_threads32": x["m"]["kividb-130t32"],
        "qps_1.2.2": x["m"]["kividb-122"], "ratio_default": x["m"]["kividb-130"] / x["m"]["kividb-122"], "ratio_threads32": x["m"]["kividb-130t32"] / x["m"]["kividb-122"],
        "spread_pct_1.3.0_default": x["sp"]["kividb-130"], "spread_pct_1.2.2": x["sp"]["kividb-122"]})
for ds in ORDER:
    for e in E3:
        r = [I[(ds, e)][p] for p in P]
        S["ingest_memory"].append({"dataset": ds, "config": NAME[e], "ingest_s_by_pass": [x["ingest_s"] for x in r], "rss_bytes_per_vector_by_pass": [x["post_rss"] / x["post_keys"] for x in r],
                                   "peak_rss_bytes_by_pass": [x["peak_rss"] for x in r], "after_delete_rss_bytes_pass3": r[2].get("after_delete_rss")})
S["memory_after_delete"] = {("1.3.0" if e == "kividb-130" else "1.2.2"): dict(zip(["peak_gib", "plus5s", "plus30s", "plus45s", "plus60s", "after_purge"], v)) for e, v in purge.items()}
for w in wrows:
    k = w["k"]
    S["worker_count_search"].append({"dataset": k[0], "ef": k[1], "clients": k[2], "workers": 16, "session": "earlier", "qps_by_pass": w["a16"], "qps_1.2.2_same_session": w["b16"]})
    for e, nm, wk in (("kividb-130", "1.3.0 default", 30), ("kividb-130t32", "1.3.0 --threads 32", 32), ("kividb-122", "1.2.2 default", 30)):
        S["worker_count_search"].append({"dataset": k[0], "ef": k[1], "clients": k[2], "workers": wk, "config": nm, "session": "main", "qps_by_pass": w["r"]["q"][e]})
S["starts"] = {NAME[e]: {"starts": nstarts[e], "banner_workers": sorted(tc[e + "-w"]), "threads_named_kividb": sorted({a for a, b in tc[e]}), "all_threads": sorted({b for a, b in tc[e]})} for e in E3}
json.dump(S, open(out_json, "w"), indent=1)
print(json.dumps({"behind": [(x["k"], x["m"]["kividb-130"] / x["m"]["kividb-122"], max(x["sp"]["kividb-130"], x["sp"]["kividb-122"])) for x in rows if x["m"]["kividb-130"] < x["m"]["kividb-122"]]}))
print(S["starts"]); print(S["memory_after_delete"])
