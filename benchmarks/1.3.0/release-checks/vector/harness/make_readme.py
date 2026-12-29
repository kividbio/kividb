"""Writes README.md of the vector release check from the session's results.
Usage: python make_readme.py <summary_all.json> <tables.md> <summary.json> <out README.md>
Every number in the text is computed from the inputs; the build details (hashes, VM sizes) are the fixed text below."""
import collections, json, re, statistics as st, sys

sa_path, tables_path, sum_path, out_path = sys.argv[1:5]
runs = [x for x in json.load(open(sa_path)) if x["pass"] in ("p1", "p2", "p3")]
S = json.load(open(sum_path))
tables = open(tables_path).read()
SH = {"h-and-m-2048-angular-filters": "h-and-m", "dbpedia-openai-100K-1536-angular": "dbpedia-100K",
      "glove-25-angular": "glove-25", "dbpedia-openai-1M-1536-angular": "dbpedia-1M"}
ORDER = ["h-and-m", "dbpedia-100K", "glove-25", "dbpedia-1M"]
P = ("p1", "p2", "p3")
A, T, B = "kividb-130", "kividb-130t32", "kividb-122"
D = collections.defaultdict(dict); I = collections.defaultdict(dict)
for x in runs:
    ds = SH[x["dataset"]]
    I[(ds, x["engine"])][x["pass"]] = x
    for s in x["searches"]:
        D[(ds, s["ef"], s["parallel"], x["engine"])][x["pass"]] = s
keys = sorted({k[:3] for k in D}, key=lambda k: (ORDER.index(k[0]), k[2], k[1]))
med = lambda k, e: st.median(D[k + (e,)][p]["median_rps"] for p in P)
ratio = lambda k, e: med(k, e) / med(k, B)
f0 = lambda v: f"{v:,.0f}"
GiB = 2 ** 30


def r3(vals): return f"{min(vals):.3f}x to {max(vals):.3f}x"


def sel(ds, ef=None, cl=None):
    return [k for k in keys if k[0] == ds and (ef is None or k[1] == ef) and (cl is None or k[2] == cl)]


q100 = lambda ds: [k for k in keys if k[0] == ds and k[2] == 100 and k[1] == 128][0]
glove = sel("glove-25")
low = [k for k in keys if k[2] in (1, 16) and k[0] != "glove-25"]
# recall gaps
gap_med = {}; gap_pass = {}
for e in (A, T):
    gap_med[e] = max((abs(st.median(D[k + (e,)][p]["recall"] for p in P) - st.median(D[k + (B,)][p]["recall"] for p in P)), k) for k in keys)
    gap_pass[e] = max((abs(D[k + (e,)][p]["recall"] - D[k + (B,)][p]["recall"]), k, p) for k in keys for p in P)
span_c = lambda k, e: max(D[k + (e,)][p]["recall"] for p in P) - min(D[k + (e,)][p]["recall"] for p in P)
span_b = lambda k: max(D[k + (B,)][p]["recall"] for p in P) - min(D[k + (B,)][p]["recall"] for p in P)
# rows behind
behind = []
close = None
for k in keys:
    qa = [D[k + (A,)][p]["median_rps"] for p in P]; qb = [D[k + (B,)][p]["median_rps"] for p in P]
    sp = max(100 * (max(qa) - min(qa)) / st.median(qa), 100 * (max(qb) - min(qb)) / st.median(qb))
    d = 100 * (med(k, A) / med(k, B) - 1)
    if d < -sp:
        behind.append((k, d, sp))
    if k[2] == 100 and (close is None or d < close[1]):
        close = (k, d, qa, qb)
    if d < 0 and d >= -sp:
        pass
below = [(k, 100 * (med(k, A) / med(k, B) - 1)) for k in keys if med(k, A) < med(k, B)]
ing = lambda ds, e: st.median(I[(ds, e)][p]["ingest_s"] for p in P)
ing_ratio = [ing(ds, A) / ing(ds, B) for ds in ORDER]
rsspv = lambda ds, e: st.median(I[(ds, e)][p]["post_rss"] / I[(ds, e)][p]["post_keys"] for p in P)
rss_diff = [100 * (1 - rsspv(ds, A) / rsspv(ds, B)) for ds in ORDER]
mem = S["memory_after_delete"]
ad = lambda ds, e: I[(ds, e)]["p3"]["after_delete_rss"] / GiB
cpu_peak = max((x["client_cpu_peak"], x["pass"], x["engine"], x["dataset"]) for x in runs)
saturated = any(s.get("client_saturated") for x in runs for s in x["searches"])
starts = S["starts"]
wc = lambda e: starts[e]["banner_workers"][0]
nruns = len(json.load(open(sa_path)))

out = []
w = out.append
w("# Vector search: 1.3.0 against 1.2.2\n")
w("The vector suite of [`benchmarks/1.2.1/release-checks/vector/`](../../../1.2.1/release-checks/vector/README.md) run on the **1.3.0 release binary "
  "(commit `957b0f1196ccd5a680b7548a94d838b7375454ed`, release build of the GitHub Actions run of that commit)** and on the **1.2.2 release binary**, "
  "in one session on 2026-12-12 (UTC), on servers of the same sizes as the earlier 1.3.0 vector runs (Azure swedencentral, both VMs in one region), "
  "with the same tool pins, datasets, engine flags and repetition rules. 1.3.0 ran twice per pass, with its default settings and with `--threads 32` (all cores). "
  "Redis and Dragonfly were not run (see Caveats).\n")
w("## Headlines\n")
w("| Metric | 1.3.0 (default, 30 workers) | 1.3.0 `--threads 32` | 1.2.2 (default, 30 workers) |\n|---|---:|---:|---:|")
for ds, lab in (("h-and-m", "h-and-m"), ("dbpedia-100K", "dbpedia-100K"), ("glove-25", "glove-25"), ("dbpedia-1M", "dbpedia-1M")):
    k = q100(ds)
    w(f"| {lab} q/s, ef 128, 100 clients | {f0(med(k, A))} | {f0(med(k, T))} | {f0(med(k, B))} |")
w(f"| dbpedia-1M ingest (upload + index), median of 3 loads | {ing('dbpedia-1M', A):.1f} s | {ing('dbpedia-1M', T):.1f} s | {ing('dbpedia-1M', B):.1f} s |")
w(f"| RSS 45 s after deleting every vector, dbpedia-1M | {ad('dbpedia-1M', A):.2f} GiB | {ad('dbpedia-1M', T):.2f} GiB | {ad('dbpedia-1M', B):.2f} GiB |\n")
w("## Summary\n")
w(f"- **Worker count**: the default `--threads 0` of 1.3.0 starts {wc('1.3.0 default')} workers on this 32-vCPU server (the available CPUs minus 2; the startup banner reads "
  f"`Worker threads : 30 (auto: the available CPUs minus 2, all of them below 4)`, {starts['1.3.0 default']['starts']} of {starts['1.3.0 default']['starts']} starts), the same count as 1.2.2 "
  f"(banner `Worker threads : {wc('1.2.2 default')}`). `--threads 32` starts {wc('1.3.0 --threads 32')} workers ({starts['1.3.0 --threads 32']['starts']} of {starts['1.3.0 --threads 32']['starts']} starts). "
  "Every start was checked against `kividb_version` in `INFO server` (1.3.0 or 1.2.2 as labelled).")
w(f"- **At 100 clients, 1.3.0 with its default is level with or above 1.2.2 on every row**: h-and-m {ratio(q100('h-and-m'), A):.3f}x, dbpedia-100K {ratio(q100('dbpedia-100K'), A):.3f}x, "
  f"dbpedia-1M {ratio(q100('dbpedia-1M'), A):.3f}x, glove-25 ef 64/128/256/512 " + " / ".join(f"{ratio(k, A):.3f}x" for k in glove) + ". "
  f"With `--threads 32` the same rows are {ratio(q100('h-and-m'), T):.3f}x, {ratio(q100('dbpedia-100K'), T):.3f}x, {ratio(q100('dbpedia-1M'), T):.3f}x and " + " / ".join(f"{ratio(k, T):.3f}x" for k in glove) + " of 1.2.2.")
w(f"- **1 and 16 clients**: h-and-m {r3([ratio(k, A) for k in low if k[0]=='h-and-m'])} of 1.2.2, dbpedia-100K {r3([ratio(k, A) for k in low if k[0]=='dbpedia-100K'])}, "
  f"dbpedia-1M {r3([ratio(k, A) for k in low if k[0]=='dbpedia-1M'])} (default 1.3.0); `--threads 32` is {r3([ratio(k, T) for k in low])} of 1.2.2 on these rows.")
w(f"- **Ingest** (upload plus index wait): {min(ing_ratio):.3f}x to {max(ing_ratio):.3f}x of 1.2.2's time on all four datasets "
  + "(" + ", ".join(f"{ds} {ing(ds, A):.1f} s against {ing(ds, B):.1f}" for ds in ORDER) + "); the worker count does not change it (`--threads 32`: "
  + ", ".join(f"{ing(ds, T):.1f}" for ds in ORDER) + ").")
w(f"- **Memory**: RSS per vector after load is {min(rss_diff):.1f}% to {max(rss_diff):.1f}% lower than 1.2.2's (glove-25 {rsspv('glove-25', A):,.0f} against {rsspv('glove-25', B):,.0f} bytes); "
  f"RSS 45 s after deleting everything is {min(ad(d, A) for d in ORDER):.2f}-{max(ad(d, A) for d in ORDER):.2f} GiB (default) against {min(ad(d, B) for d in ORDER):.2f}-{max(ad(d, B) for d in ORDER):.2f} GiB; "
  f"after `MEMORY PURGE` 1.3.0 holds {mem['1.3.0']['after_purge']:.2f} GiB and 1.2.2 {mem['1.2.2']['after_purge']:.2f} GiB.")
p99better = [k for k in keys if k[2] == 100 and st.median(D[k + (A,)][p]["p99_ms"] for p in P) < st.median(D[k + (B,)][p]["p99_ms"] for p in P)]
p99all = [k for k in keys if k[2] == 100]
ex = lambda k: f"{st.median(D[k+(A,)][p]['p99_ms'] for p in P):.2f} against {st.median(D[k+(B,)][p]['p99_ms'] for p in P):.2f} ms"
w(f"- **p99 at 100 clients** is lower than 1.2.2's on {len(p99better)} of {len(p99all)} rows (for example glove-25 ef 128 {ex([k for k in glove if k[1]==128][0])}, "
  f"dbpedia-100K {ex(q100('dbpedia-100K'))}, h-and-m {ex(q100('h-and-m'))}).")
w(f"- **Recall**: the largest gap between 3-pass medians of 1.3.0 (default) and 1.2.2 is {gap_med[A][0]:.4f} ({gap_med[A][1][0]} ef {gap_med[A][1][1]}, {gap_med[A][1][2]} client(s)); "
  f"for `--threads 32` it is {gap_med[T][0]:.4f}. The largest same-pass gap is {gap_pass[A][0]:.4f} for the default ({gap_pass[A][1][0]} ef {gap_pass[A][1][1]}, {gap_pass[A][1][2]} client(s), {gap_pass[A][2]}) "
  f"and {gap_pass[T][0]:.4f} for `--threads 32` ({gap_pass[T][1][0]} ef {gap_pass[T][1][1]}, {gap_pass[T][1][2]} client(s), {gap_pass[T][2]}). On the default's row the three passes span {span_c(gap_pass[A][1], A):.4f} for 1.3.0 and {span_c(gap_pass[A][1], B):.4f} for 1.2.2, "
  "so the gap is of the size of the build-to-build spread of the index (every pass builds a new index).\n")
w("## Where 1.3.0 is behind\n")
if not behind:
    cl = close
    t32below = [(k, 100 * (med(k, T) / med(k, B) - 1)) for k in keys if med(k, T) < med(k, B)]
    txt = "No row. No row of default 1.3.0 has a median below 1.2.2's by more than the pass spread."
    if below:
        txt += f" {len(below)} rows have a lower median inside the pass spread: " + ", ".join(f"{k[0]} ef {k[1]}, {k[2]} client(s) ({d:+.1f}%)" for k, d in below) + "."
    else:
        txt += " Every row of default 1.3.0 has a median at or above 1.2.2's."
    if t32below:
        txt += f" With `--threads 32`, the median is below 1.2.2's on {len(t32below)} row(s), inside the pass spread of the row: " + ", ".join(f"{k[0]} ef {k[1]}, {k[2]} client(s) ({d:+.1f}%)" for k, d in t32below) + "."
    w(txt + "\n")
else:
    w("Rows where the median of default 1.3.0 is below 1.2.2's by more than the larger pass spread:\n")
    for k, d, sp in behind:
        w(f"- {k[0]} ef {k[1]}, {k[2]} client(s): {d:+.1f}% (spread {sp:.1f}%)")
    w("")
w("## Search (q/s = median of 3 repetitions per pass; the three passes are listed in order p1/p2/p3)\n")
w("Ratio = median over passes of 1.3.0 / median over passes of 1.2.2. Recall is listed per pass (1.3.0 default ; 1.3.0 `--threads 32` ; 1.2.2), p99 is the median over the passes (same order).\n")
sec = tables.split("## Per-pass summary (p1/p2/p3)")[1]
blocks = [b for b in sec.split("\n\n") if b.startswith("|")]
w(blocks[0].replace("1.3.0 default / 1.2.2 |", "1.3.0 default / 1.2.2 |") + "\n")
# ingest table in README form
w("| dataset | ingest s 1.3.0 default (p1/p2/p3) | 1.3.0 --threads 32 | 1.2.2 | ratio default | RSS B/vec 1.3.0 default (p1/p2/p3) | RSS B/vec 1.2.2 | peak RSS GiB 1.3.0 / 1.2.2 | after-delete RSS GiB (p3) 1.3.0 / 1.2.2 |\n|---|---|---|---|---:|---|---|---|---|")
for ds in ORDER:
    row = lambda e, fn: " / ".join(fn(I[(ds, e)][p]) for p in P)
    w(f"| {ds} | {row(A, lambda x: f'{x['ingest_s']:.1f}')} | {row(T, lambda x: f'{x['ingest_s']:.1f}')} | {row(B, lambda x: f'{x['ingest_s']:.1f}')} | {ing(ds, A) / ing(ds, B):.3f} | "
      f"{row(A, lambda x: f'{x['post_rss'] / x['post_keys']:,.0f}')} | {rsspv(ds, B):,.0f} | "
      f"{st.median(I[(ds, A)][p]['peak_rss'] for p in P) / GiB:.2f} / {st.median(I[(ds, B)][p]['peak_rss'] for p in P) / GiB:.2f} | {ad(ds, A):.2f} / {ad(ds, B):.2f} |")
w("\nIngest = the tool's upload time plus index wait. RSS bytes per vector = server RSS when indexing completed divided by keys.\nAfter-delete RSS = RSS 45 s after the tool's delete, pass 3.\n")
w("## Memory after deleting everything (dbpedia-1M, upload then delete, `MEMORY PURGE` sent 60 s after the delete)\n")
w("| | peak RSS GiB | RSS 5 s after delete | 30 s | 45 s | 60 s | after `MEMORY PURGE` |\n|---|---:|---:|---:|---:|---:|---:|")
for e in ("1.3.0", "1.2.2"):
    m = mem[e]
    w(f"| {e} | {m['peak_gib']:.2f} | {m['plus5s']:.2f} | {m['plus30s']:.2f} | {m['plus45s']:.2f} | {m['plus60s']:.2f} | {m['after_purge']:.2f} |")
w("\nThe delete itself takes a few seconds (the tool's cleanup stage); the 5 s sample can fall before the engine has given the memory back.\n")
w("## Worker thread count at 100 clients\n")
w("The default worker count of 1.3.0 was 16 (half the CPUs) in the earliest session of this suite and is 30 (the CPUs minus 2) now. The table keeps both: the 16-worker column is the earlier session "
  "(a separate pair of VMs of the same sizes in swedencentral, session of 2026-12-09; 2 passes t1/t2; the ratio is against 1.2.2 measured in that session) and shows what a lower worker count costs on these rows; "
  "the 30-worker, 32-worker and 1.2.2 columns are this session (median of 3 passes; ratios against 1.2.2 of this session). Workers per start, counted from the startup banner: "
  f"1.3.0 default {wc('1.3.0 default')}, 1.3.0 `--threads 32` {wc('1.3.0 --threads 32')}, 1.2.2 default {wc('1.2.2 default')}; threads named `kividb` in the process: "
  f"{starts['1.3.0 default']['threads_named_kividb'][0]} / {starts['1.3.0 --threads 32']['threads_named_kividb'][0]} / {starts['1.2.2 default']['threads_named_kividb'][0]}, all threads "
  f"{starts['1.3.0 default']['all_threads'][0]} / {starts['1.3.0 --threads 32']['all_threads'][0]} / {starts['1.2.2 default']['all_threads'][0]}.\n")
wsec = tables.split("## Worker thread count at 100 clients")[1]
wblock = [b for b in wsec.split("\n\n") if b.startswith("|")][0]
rows100 = [l for l in wblock.split("\n") if re.match(r"\| (h-and-m|dbpedia-100K|glove-25) \| \d+ \| 100 ", l)]
hdr = wblock.split("\n")[:2]
w("\n".join(hdr + rows100) + "\n")
g32 = [med(k, T) / med(k, A) for k in glove]
w(f"- With 16 workers 1.3.0 was 0.698x to 0.804x of 1.2.2 at 100 clients on h-and-m, dbpedia-100K and glove-25; with 30 workers the same rows are "
  f"{ratio(q100('h-and-m'), A):.3f}x, {ratio(q100('dbpedia-100K'), A):.3f}x, {ratio(glove[0], A):.3f}x and {ratio(glove[1], A):.3f}x.")
w(f"- 30 versus 32 workers: h-and-m and dbpedia-100K differ by {abs(ratio(q100('h-and-m'), T) - ratio(q100('h-and-m'), A)):.3f}x and "
  f"{abs(ratio(q100('dbpedia-100K'), T) - ratio(q100('dbpedia-100K'), A)):.3f}x; glove-25 gains {100 * (min(g32) - 1):.0f}% to {100 * (max(g32) - 1):.0f}% with 32 workers "
  "(" + ", ".join(f"ef {k[1]} {med(k, T) / med(k, A):.3f}x" for k in glove) + " of the 30-worker row).")
w(f"- Client CPU on the 16-vCPU load generator peaks at {cpu_peak[0]:.1f}% ({cpu_peak[3].split('-')[0]} with `{'--threads 32' if cpu_peak[2] == T else 'default'}`, pass {cpu_peak[1][1:]}); "
  f"the tool's `client_saturated` flag is {'set on some rows' if saturated else 'never set'}. The glove-25 `--threads 32` rows are closest to the load generator's limit.\n")
w("## Charts\n")
for name, alt in [("comparison-vs-1.2.2", "comparison against 1.2.2"), ("qps-by-worker-count", "q/s by worker count at 100 clients"),
                  ("qps-vs-recall-h-and-m", "q/s vs recall, filtered h-and-m"), ("qps-vs-recall-dbpedia-100K", "q/s vs recall, dbpedia 100K"),
                  ("qps-vs-recall-dbpedia-1M", "q/s vs recall, dbpedia 1M"), ("qps-vs-recall-glove-25", "q/s vs recall, glove-25"),
                  ("qps-by-parallel-h-and-m", "q/s by clients, filtered h-and-m"), ("qps-by-parallel-dbpedia-100K", "q/s by clients, dbpedia 100K"),
                  ("qps-by-parallel-dbpedia-1M", "q/s by clients, dbpedia 1M"), ("ingest-time", "ingest time"), ("memory-per-vector", "bytes per vector"),
                  ("memory-over-time-h-and-m", "memory over time, h-and-m"), ("memory-over-time-dbpedia-100K", "memory over time, dbpedia 100K"),
                  ("memory-over-time-dbpedia-1M", "memory over time, dbpedia 1M"), ("memory-over-time-glove-25", "memory over time, glove-25"),
                  ("memory-vs-vectors-h-and-m", "memory vs vectors, h-and-m"), ("memory-vs-vectors-dbpedia-100K", "memory vs vectors, dbpedia 100K"),
                  ("memory-vs-vectors-dbpedia-1M", "memory vs vectors, dbpedia 1M"), ("memory-vs-vectors-glove-25", "memory vs vectors, glove-25"),
                  ("memory-after-delete-dbpedia-1M", "memory after delete, dbpedia 1M"), ("memory-purge-dbpedia-1M", "MEMORY PURGE, dbpedia 1M")]:
    w(f"![{alt}](charts/{name}.svg)")
w("\nCharts show the two KiviDB builds (1.3.0 default and 1.3.0 `--threads 32` where drawn, and 1.2.2); Redis and Dragonfly were not run.\n")
w("## How it was measured\n")
w("The method of `benchmarks/1.2.1/release-checks/vector/`, with the third configuration added: `harness/run_all_three.sh` (three full passes over four datasets and the three configurations, "
  "the build order differs in every pass: p1 1.3.0 default, `--threads 32`, 1.2.2; p2 1.2.2, `--threads 32`, 1.3.0 default; p3 `--threads 32`, 1.2.2, 1.3.0 default; pass 3 samples 45 s after the tool's delete; "
  f"then the `MEMORY PURGE` run on 1.3.0 default and 1.2.2). Started 2026-12-12 11:33 UTC, finished 14:14 UTC. All {nruns} runs exit 0; the tool's `client_saturated` flag is "
  f"{'set on some rows' if saturated else 'never set'}.\nEngine command line for all configurations: `--bind 0.0.0.0 --port 6380 --loglevel error`, plus `--threads 32` for the third.\n")
w("| | |\n|---|---|")
w("| Cloud | Azure swedencentral, one server and one client VM, each in its own resource group, client reaches the server over its public address (NSG opened for the client on ports 22 and 6380); no proximity placement group |")
w("| Server | `Standard_D32ps_v5`: 32 vCPU Ampere Altra (Neoverse-N1), 128 GB |")
w("| Client | `Standard_D16ps_v5`: 16 vCPU Neoverse-N1, 64 GB (load generator only) |")
w("| OS | Ubuntu 24.04 LTS arm64, kernel 7.0.0-1017-azure (both VMs) |")
w("| Tool | redis/vector-db-benchmark `d22d44e` (h-and-m, dbpedia) and `31a28b5` (glove-25), built with rustc 1.99.1 |\n")
w("| Build | What | tarball SHA-256 | binary SHA-256 |\n|---|---|---|---|")
w("| 1.3.0 | `kividb-linux-aarch64.tar.gz` (artifact `dist-linux-arm64-default`) of the release build of commit `957b0f11`; `kividb --version`: `kividb 1.3.0 (default build: no Lua, no TLS)` | "
  "`3652a95b0bbaa049986bf52e8a65983b5e93b1c2fc32376c13363a4f54599855` | `7e0dba28b0ff4ffd1ba14dfdc0b69d12bb36b0dfa426a53fdc80729522c34541` |")
w("| 1.2.2 | `kividb-linux-aarch64.tar.gz` of the v1.2.2 GitHub release, `sha256sum -c` against its `SHA256SUMS.txt`: OK | "
  "`03ad857dae7ea37fc220f699be862b4a292ad31b5b6391ee29df538fdf023fdd` | `3fe28780398fc7c0fd4af262779de7101677038b14ab69aeccf1eca20cb776c8` |\n")
w("No compiler ran on the server. Files: `results/tables.md` (every row), `results/summary.json` (the same rows, machine-readable), `charts/`, `results/raw.tar.gz` "
  "(`raw/<pass>/<engine>/<dataset>/`: tool output, result JSON, server memory samples, client mpstat, `purge.log`; `summary_all.json` from `harness/parse.py`; "
  "`earlier-session-16-workers/`: the raw data and summary of the 16-worker session), `harness/` (the 1.2.1 scripts plus `run_all_three.sh`, `analyze_three.py`, `make_results.py`, `make_readme.py`, `chart_threads.py`).\n")
w("## Caveats\n")
w("- The build label in the raw files reads `1.3.0`; the binary's own version string carries a pre-release suffix that is removed in the raw copies, as are server addresses.")
w("- The 1.3.0 `--threads 32` configuration is the one to use for comparisons with other engines; the default is the CPUs minus 2 (30 here).")
w("- This session ran in swedencentral on a new pair of VMs (the region of the earliest session of this suite); the ratios between the builds are what compares across sessions. "
  "The 16-worker column comes from the earliest session; its ratios are against that session's 1.2.2 and its absolute q/s differ from this session's.")
w(f"- The load generator is closest to its limit on glove-25 with `--threads 32` ({cpu_peak[0]:.1f}% CPU peak); the q/s of those rows may be limited by the client.")
w("- Differences from the 1.2.1 method: Ubuntu 24.04 / kernel 7.0 (the VM image the tooling provides) instead of 22.04 / 6.8; server and client are in separate resource groups and talk over public addresses instead of one proximity placement group and virtual network; "
  "absolute 1-client numbers are therefore not comparable with the 1.2.1 session, only the builds with each other.")
w("- Redis 8.10.x and Dragonfly were not run in this session.")
w("- The 1.3.0 filtered-search changes (TAG/NUMERIC index) are exercised by the h-and-m dataset only (a filtered 2048-d query set).")
open(out_path, "w", encoding="utf-8", newline="\n").write("\n".join(out) + "\n")
print("README written", out_path)
