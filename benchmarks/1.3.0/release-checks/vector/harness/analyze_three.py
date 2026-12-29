"""Tables for the three-configuration session (1.3.0 default, 1.3.0 --threads 32, 1.2.2 default), 3 passes.
Usage: python analyze_three.py <parse.py summary> > tables-part.md ; also prints the rows behind 1.2.2."""
import json, statistics as st, collections, sys
r = [x for x in json.load(open(sys.argv[1])) if x["pass"] in ("p1", "p2", "p3")]
short = {"h-and-m-2048-angular-filters": "h-and-m", "dbpedia-openai-100K-1536-angular": "dbpedia-100K",
         "glove-25-angular": "glove-25", "dbpedia-openai-1M-1536-angular": "dbpedia-1M"}
E = {"kividb-130": "A", "kividb-130t32": "T", "kividb-122": "B"}
order = ["h-and-m", "dbpedia-100K", "glove-25", "dbpedia-1M"]
P = ("p1", "p2", "p3")
D = collections.defaultdict(dict); I = collections.defaultdict(dict)
for x in r:
    ds = short[x["dataset"]]; e = E[x["engine"]]
    I[(ds, e)][x["pass"]] = x
    for s in x["searches"]:
        D[(ds, s["ef"], s["parallel"], e)][x["pass"]] = s
keys = sorted({k[:3] for k in D}, key=lambda k: (order.index(k[0]), k[2], k[1]))
f = lambda v: f"{v:,.0f}"
rows = []
for k in keys:
    g = {e: D[k + (e,)] for e in "ATB"}
    q = {e: [g[e][p]["median_rps"] for p in P] for e in g}
    m = {e: st.median(q[e]) for e in q}
    rc = {e: [g[e][p]["recall"] for p in P] for e in g}
    p99 = {e: st.median(g[e][p]["p99_ms"] for p in P) for e in g}
    spread = {e: 100 * (max(q[e]) - min(q[e])) / m[e] for e in g}
    rows.append(dict(k=k, q=q, m=m, rc=rc, p99=p99, spread=spread))
if __name__ == "__main__":
    print("| dataset | ef | clients | 1.3.0 default q/s (p1/p2/p3) | 1.3.0 --threads 32 q/s | 1.2.2 default q/s | 1.3.0 default / 1.2.2 | 1.3.0 --threads 32 / 1.2.2 | recall (1.3.0 default, 1.3.0 t32, 1.2.2; median of 3) | p99 ms (same order; median) |")
    print("|---|---:|---:|---|---|---|---:|---:|---|---|")
    for x in rows:
        k = x["k"]
        print(f"| {k[0]} | {k[1]} | {k[2]} | {' / '.join(map(f, x['q']['A']))} | {' / '.join(map(f, x['q']['T']))} | {' / '.join(map(f, x['q']['B']))} | {x['m']['A']/x['m']['B']:.3f} | {x['m']['T']/x['m']['B']:.3f} | "
              f"{' / '.join(f'{st.median(x['rc'][e]):.4f}' for e in 'ATB')} | {' / '.join(f'{x['p99'][e]:.2f}' for e in 'ATB')} |")
    print()
    print("BEHIND (median below 1.2.2 by more than larger spread):", file=sys.stderr)
    for x in rows:
        sp = max(x["spread"]["A"], x["spread"]["B"])
        d = 100 * (x["m"]["A"] / x["m"]["B"] - 1)
        flag = "BEHIND" if d < -sp else ("behind<=spread" if d < 0 else "")
        mx = max(abs(st.median(x["rc"]["A"]) - st.median(x["rc"]["B"])), max(abs(a - b) for a, b in zip(x["rc"]["A"], x["rc"]["B"])), max(abs(a - b) for a, b in zip(x["rc"]["T"], x["rc"]["B"])))
        print(x["k"], f"{x['m']['A']/x['m']['B']:.3f}", f"sp={sp:.1f}", flag, f"recalldiff={mx:.4f}", file=sys.stderr)
