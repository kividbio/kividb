"""Chart for the worker-count section: q/s as % of 1.2.2 for four worker counts.
Usage: python chart_threads.py <results/summary.json> <out.svg>
Bars: 16 workers (earlier session, against that session's 1.2.2), 30 workers (1.3.0 default), 32 workers (--threads 32), all against 1.2.2's default of the same session.
Whiskers: min-max over the passes."""
import json, statistics as st, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
plt.rcParams.update({"svg.fonttype": "none", "font.family": "DejaVu Sans", "font.size": 10, "axes.facecolor": "white",
    "figure.facecolor": "white", "savefig.facecolor": "white", "axes.grid": True, "grid.color": "#e3e3e3",
    "axes.axisbelow": True, "axes.spines.top": False, "axes.spines.right": False})
S = json.load(open(sys.argv[1]))["worker_count_search"]
keys = []
for r in S:
    k = (r["dataset"], r["ef"], r["clients"])
    if k not in keys:
        keys.append(k)
def get(k, pred):
    return next(r for r in S if (r["dataset"], r["ef"], r["clients"]) == k and pred(r))
SER = [("16 workers (earlier session)", "#CC79A7", lambda r: r["workers"] == 16),
       ("1.3.0 default, 30 workers", "#0072B2", lambda r: r.get("config") == "1.3.0 default"),
       ("1.3.0 --threads 32, 32 workers", "#009E73", lambda r: r.get("config") == "1.3.0 --threads 32")]
fig, ax = plt.subplots(figsize=(10, 4.6))
x = range(len(keys))
for i, (name, c, pred) in enumerate(SER):
    ys, lo, hi = [], [], []
    for k in keys:
        r = get(k, pred)
        base = st.mean(r["qps_1.2.2_same_session"]) if r["workers"] == 16 else st.mean(get(k, lambda q: q.get("config") == "1.2.2 default")["qps_by_pass"])
        v = r["qps_by_pass"]
        ys.append(100 * st.mean(v) / base); lo.append(100 * min(v) / base); hi.append(100 * max(v) / base)
    ax.bar([j + (i - 1) * 0.27 for j in x], ys, width=0.26, color=c, label=name,
           yerr=[[max(0, y - l) for y, l in zip(ys, lo)], [max(0, h - y) for y, h in zip(ys, hi)]], capsize=2, error_kw={"lw": 0.8, "ecolor": "#333333"})
    for j, y in zip(x, ys):
        ax.text(j + (i - 1) * 0.27, y + 1.5, f"{y:.0f}", ha="center", fontsize=7)
ax.axhline(100, color="#555555", lw=0.8)
ax.set_xticks(list(x)); ax.set_xticklabels([f"{k[0]}\nef{k[1]} c{k[2]}" for k in keys], fontsize=8)
ax.set_ylabel("q/s, % of 1.2.2 (30 workers)")
ax.set_title("Search q/s as % of 1.2.2 by worker count (whiskers min-max over passes)", fontsize=11, loc="left")
ax.legend(loc="upper left", bbox_to_anchor=(1.01, 1.0), frameon=False)
fig.savefig(sys.argv[2], format="svg", bbox_inches="tight")
