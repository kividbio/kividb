"""Bar charts of the four scenarios (median ops/s of the rounds) from summary.json.

    python chart.py <summary.json> <out-dir>
"""
import json, os, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

summary = json.load(open(sys.argv[1])); out = sys.argv[2]
labels = [("kividb130", "KiviDB 1.3.0, --threads 32", "#0F766E"), ("kividb130d", "KiviDB 1.3.0, default (30 workers)", "#5EBFB5"),
          ("kividb122", "KiviDB 1.2.2, --threads 32", "#B45309"), ("kividb122d", "KiviDB 1.2.2, default (30 workers)", "#E8B077"),
          ("dragonfly", "Dragonfly 2.0.2, 32 threads", "#475569"), ("redis", "Redis 8.10.3, 32 io-threads", "#94A3B8"),
          ("rediscluster", "Redis 8.10.3 Cluster, 32 primaries", "#64748B"), ("valkey", "Valkey 9.1.3, 32 io-threads", "#CBD5E1"),
          ("garnet", "Garnet 2.2.5", "#7C3AED")]
scen = ["GET, pipeline 16", "SET, pipeline 16", "GET, no pipelining", "SET, no pipelining"]
fig, axes = plt.subplots(2, 2, figsize=(13, 8))
for ax, name in zip(axes.flat, scen):
    names, vals, cols = [], [], []
    for key, lab, col in labels:
        d = summary.get(name, {}).get(key)
        if d:
            names.append(lab); vals.append(d["median"] / 1e6); cols.append(col)
    y = range(len(names))
    ax.barh(list(y), vals, color=cols)
    ax.set_yticks(list(y)); ax.set_yticklabels(names, fontsize=8); ax.invert_yaxis()
    for i, v in enumerate(vals):
        ax.text(v, i, f" {v:.2f}M", va="center", fontsize=8)
    ax.set_title(name, fontsize=10); ax.set_xlabel("ops/s, millions (median of 3 rounds)", fontsize=8)
    ax.set_xlim(0, max(vals) * 1.18)
    for s in ("top", "right"):
        ax.spines[s].set_visible(False)
fig.suptitle("Azure D32s_v5 server, D32s_v5 load generator: every engine given all 32 cores (not bare metal)", fontsize=11)
fig.tight_layout(rect=(0, 0, 1, 0.96))
fig.savefig(os.path.join(out, "ops.svg")); fig.savefig(os.path.join(out, "ops.png"), dpi=110)
