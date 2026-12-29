"""README media for KiviDB 1.3.0: light and dark PNG charts, and an MP4 + animated WebP.

  python -I render_media.py <out dir> [--no-video]

Every number is copied from benchmarks/1.3.0/REPORT.md (or docs/PERFORMANCE.md where
noted); the comment above each scene names the table it comes from.
"""
import os
import sys

import imageio_ffmpeg
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import matplotlib.ticker  # noqa: E402
import numpy as np  # noqa: E402
from PIL import Image  # noqa: E402

OUT = sys.argv[1]
VIDEO = "--no-video" not in sys.argv
os.makedirs(OUT, exist_ok=True)

THEME = {
    "light": dict(bg="#fcfcfb", ink="#0b0b0b", ink2="#52514e", muted="#898781", grid="#e1e0d9",
                  axis="#c3c2b7", accent="#2a78d6", other="#b9b7b0"),
    "dark": dict(bg="#1a1a19", ink="#f0efec", ink2="#c3c2b7", muted="#898781", grid="#2c2c2a",
                 axis="#383835", accent="#3987e5", other="#5d5c58"),
}
plt.rcParams.update({"font.family": "DejaVu Sans", "font.size": 13})

K, K122 = "KiviDB 1.3.0", "KiviDB 1.2.2"
G, D, R, V = "Garnet 2.2.5", "Dragonfly 2.0.2", "Redis 8.10.3", "Valkey 9.1.3"


def rows(names, values, labels=None):
    labels = labels or [None] * len(names)
    return list(zip(names, values, labels))


# ── data ──────────────────────────────────────────────────────────────────────
# REPORT.md section 1, "Bare-metal headline throughput against Dragonfly, Redis and Garnet".
METAL = [K, G, D, R]
METAL_NOTE = ("Two AWS c7gn.metal, the server on 32 cores; memtier_benchmark, 10M keys of 100 bytes. KiviDB: median of 12 rounds, "
              "December 2026;\nGarnet, Dragonfly and Redis: the November 2026 session on the same setup")
# REPORT.md section 2, "100 B values, pipeline 16".
TYPES = [K, D, V, R]
TYPES_NOTE = "Azure D32ps_v5 server (32 vCPU arm64), two D16ps_v5 load generators; 100-byte values; median of 9 runs"
# REPORT.md section 5: the search table and the ingest table (1.3.0 and 1.2.2 with default workers).
VEC_NOTE = "redis/vector-db-benchmark, HNSW; Azure D32ps_v5 server (32 vCPU arm64), D16ps_v5 client"
PAIR = [K, K122]

SCENES = [
    dict(name="throughput-pipelined", title="Throughput on bare metal, pipeline 16 (million ops/s)",
         panels=[("GET", rows(METAL, [21.51, 20.51, 9.01, 2.39])), ("SET", rows(METAL, [18.69, 20.05, 8.28, 1.97]))],
         fmt="{:.2f}M", note=METAL_NOTE),
    dict(name="latency-p99-pipelined", title="p99 latency on bare metal, pipeline 16 (ms, lower is better)",
         panels=[("GET", rows(METAL, [0.36, 0.91, 0.90, 2.25])), ("SET", rows(METAL, [0.45, 1.02, 1.10, 2.69]))],
         fmt="{:.2f} ms", note=METAL_NOTE),
    dict(name="throughput-unpipelined", title="Throughput on bare metal, no pipelining (million ops/s)",
         panels=[("GET", rows(METAL, [3.23, 2.78, 3.16, 1.27])), ("SET", rows(METAL, [3.37, 2.89, 3.20, 1.24]))],
         fmt="{:.2f}M", note=METAL_NOTE),
    dict(name="data-types", title="Hashes, sorted sets and counters, pipeline 16 (million ops/s)",
         panels=[("HSET", rows(TYPES, [6.63, 4.26, 0.829, 0.876])), ("ZADD", rows(TYPES, [4.09, 3.08, 0.207, 0.185])),
                 ("INCR", rows(TYPES, [8.42, 5.14, 1.62, 1.70]))],
         fmt="{:.2f}M", note=TYPES_NOTE),
    # REPORT.md section 2, "Memory after loading 100k keys of 10 members", the 2 KB columns.
    dict(name="collection-memory", title="Memory of 100,000 collections of ten 2 KB members (MiB, lower is better)",
         panels=[("Hashes", rows(TYPES, [2080, 2593, 2492, 2514])), ("Sorted sets", rows(TYPES, [2105, 2615, 2539, 2555])),
                 ("Lists", rows(TYPES, [1984, 2531, 2325, 2335]))],
         fmt="{:,.0f}", note="RSS over the empty server after the load; the values themselves are 1,953 MiB. Same Azure machines as the data-type run"),
    # docs/PERFORMANCE.md, "Memory of small sorted sets", sets of 100 members, whole scores.
    dict(name="small-sorted-sets", title="Sorted sets of 100 members: bytes a member (lower is better)",
         panels=[("", rows([K, "Redis 8.10.2", K122], [19.3, 21.0, 116.4]))],
         fmt="{:.1f} B", note="used_memory a member, 1M members of 14 bytes with whole-number scores, Azure D4s_v5"),
    dict(name="vector-ingest", title="Vector ingest and index build (seconds, lower is better)",
         own_scale=True,
         panels=[("h-and-m, 2048-d", rows(PAIR, [11.0, 15.4])), ("dbpedia, 100K", rows(PAIR, [8.9, 12.2])),
                 ("glove-25, 1.18M", rows(PAIR, [22.9, 32.4])), ("dbpedia, 1M", rows(PAIR, [163.7, 232.2]))],
         fmt="{:.1f} s", note=VEC_NOTE + "; upload plus index wait, median of 3 loads"),
    # REPORT.md section 5, ingest table, "RSS 45 s after delete", dbpedia-1M.
    dict(name="vector-memory-returned", title="Memory held 45 s after deleting 1M vectors (GiB, lower is better)",
         panels=[("", rows(PAIR, [0.18, 10.61]))],
         fmt="{:.2f} GiB", note="dbpedia-1M; RSS peaks at 12.2 GiB (1.3.0) and 12.3 GiB (1.2.2) before the delete"),
    # REPORT.md section 7, "Recorded gains on the release binaries".
    dict(name="migration-write-hold", title="Slot migration: longest hold of client writes (ms, lower is better)",
         own_scale=True,
         panels=[("1 GB of hashes", rows(PAIR, [4, 68], ["4 ms", "67-69 ms"])),
                 ("1 GB of sorted sets", rows(PAIR, [4, 55], ["4 ms", "53-57 ms"])),
                 ("524,288 strings", rows(PAIR, [107, 593], ["105-109 ms", "586-600 ms"]))],
         fmt="{:.0f} ms", note="Two nodes on an Azure D8s_v5, about 1 GB in one slot, 3 runs per data type"),
]
# REPORT.md section 5, glove-25, 100 clients, ef 64/128/256/512: (recall, q/s).
QPS = dict(title="Vector search: queries per second against recall, 1.18M vectors",
           note="glove-25-angular, HNSW M=16, ef 64-512, 100 clients; Azure D32ps_v5 server, D16ps_v5 client",
           series=[(K, "accent", [(0.9478, 53638), (0.9647, 50698), (0.9908, 38332), (0.9983, 26372)]),
                   (K122, "other", [(0.9478, 37684), (0.9647, 33825), (0.9908, 23117), (0.9983, 14820)])])


def ease(t):
    t = min(max(t, 0.0), 1.0)
    return 1 - (1 - t) ** 3


# ── drawing ───────────────────────────────────────────────────────────────────
def style(ax, th):
    ax.set_facecolor(th["bg"])
    for s in ("top", "right"):
        ax.spines[s].set_visible(False)
    for s in ("left", "bottom"):
        ax.spines[s].set_color(th["axis"])
    ax.tick_params(colors=th["ink2"], length=0)
    ax.grid(axis="x", color=th["grid"], linewidth=1)
    ax.set_axisbelow(True)


def draw_bars(fig, scene, th, t=1.0, video=False):
    panels = scene["panels"]
    n = len(panels)
    own = scene.get("own_scale", False)
    vmax_all = max(v for _, rs in panels for _, v, _ in rs) * 1.3
    axes = fig.subplots(1, n, sharey=True) if n > 1 else [fig.add_subplot(1, 1, 1)]
    for ax, (ptitle, rs) in zip(np.atleast_1d(axes), panels):
        style(ax, th)
        vmax = max(v for _, v, _ in rs) * 1.62 if own else vmax_all
        names = [r[0] for r in rs]
        y = np.arange(len(rs))[::-1]
        vals = [r[1] * ease(t) for r in rs]
        colors = [th["accent"] if nm == K else th["other"] for nm in names]
        ax.barh(y, vals, height=0.68 if len(rs) > 2 else 0.5, color=colors, edgecolor=th["bg"], linewidth=2)
        ax.set_yticks(y)
        ax.set_yticklabels(names, color=th["ink"])
        ax.set_xlim(0, vmax)
        if len(rs) < 3:
            ax.set_ylim(-0.75, len(rs) - 0.25)
        ax.xaxis.set_major_locator(matplotlib.ticker.MaxNLocator(nbins=4 if n > 2 else 6))
        ax.xaxis.set_major_formatter(matplotlib.ticker.FuncFormatter(lambda v, _: f"{v:,g}"))
        if ptitle:
            ax.set_title(ptitle, color=th["ink"], fontsize=15, pad=8)
        if t > 0.85:
            for yi, (nm, v, lab) in zip(y, rs):
                ax.text(v + vmax * 0.015, yi, lab or scene["fmt"].format(v), va="center", ha="left", color=th["ink"],
                        fontsize=12 if n < 4 else 11, fontweight="bold" if nm == K else "normal")
    fig.suptitle(scene["title"], color=th["ink"], fontsize=19 if video else 18, fontweight="bold", y=0.965)
    fig.text(0.5, 0.022, scene["note"], ha="center", color=th["muted"], fontsize=10.5, linespacing=1.5)
    fig.subplots_adjust(left=0.15, right=0.97, top=(0.84 if fig.get_figheight() > 5 else 0.79) if n > 1 else 0.88, bottom=0.14, wspace=0.1)


def draw_qps(fig, th, t=1.0, video=False):
    ax = fig.add_subplot(1, 1, 1)
    style(ax, th)
    ax.grid(axis="y", color=th["grid"], linewidth=1)
    frac = ease(t)
    for name, key, pts in QPS["series"]:
        xs = [p[0] for p in pts]
        ys = [p[1] / 1000 for p in pts]
        k = max(1, int(np.ceil(frac * len(xs))))
        ax.plot(xs[:k], ys[:k], color=th[key], linewidth=2.5, marker="o", markersize=8,
                markeredgecolor=th["bg"], markeredgewidth=2)
        if t > 0.85:
            ax.text(xs[0] - 0.0012, ys[0], name, ha="right", va="center", color=th["ink"], fontsize=12,
                    fontweight="bold" if name == K else "normal")
            if name == K:
                for x, yv in zip(xs, ys):
                    ax.text(x, yv + 1.8, f"{yv * 1000:,.0f}", ha="center", va="bottom", color=th["ink"], fontsize=11)
    ax.set_xlim(0.932, 1.002)
    ax.set_ylim(0, 62)
    ax.set_xlabel("recall@10 (higher is better)", color=th["ink2"])
    ax.set_ylabel("thousand queries per second", color=th["ink2"])
    fig.suptitle(QPS["title"], color=th["ink"], fontsize=19 if video else 18, fontweight="bold", y=0.965)
    fig.text(0.5, 0.025, QPS["note"], ha="center", color=th["muted"], fontsize=10.5)
    fig.subplots_adjust(left=0.08, right=0.97, top=0.88, bottom=0.14)


def card(fig, th, lines):
    fig.patch.set_facecolor(th["bg"])
    big, small = lines[0], lines[1:]
    fig.text(0.5, 0.58, big, ha="center", va="center", color=th["ink"], fontsize=34, fontweight="bold")
    for i, s in enumerate(small):
        fig.text(0.5, 0.44 - i * 0.075, s, ha="center", va="center", color=th["ink2"], fontsize=17)


def new_fig(th, w, h, dpi):
    fig = plt.figure(figsize=(w / dpi, h / dpi), dpi=dpi)
    fig.patch.set_facecolor(th["bg"])
    return fig


# ── PNGs ──────────────────────────────────────────────────────────────────────
for mode, th in THEME.items():
    for sc in SCENES:
        rows_n = max(len(rs) for _, rs in sc["panels"])
        fig = new_fig(th, 1310, 640 if rows_n > 2 else 480, 100)
        draw_bars(fig, sc, th)
        fig.savefig(os.path.join(OUT, f"{sc['name']}-{mode}.png"), facecolor=th["bg"])
        plt.close(fig)
    fig = new_fig(th, 1310, 800, 100)
    draw_qps(fig, th)
    fig.savefig(os.path.join(OUT, f"vector-qps-recall-{mode}.png"), facecolor=th["bg"])
    plt.close(fig)
print("PNGs written")

# ── video ─────────────────────────────────────────────────────────────────────
if VIDEO:
    th, W, H, DPI, FPS = THEME["dark"], 1280, 720, 100, 24
    GROW, HOLD = 0.9, 2.8
    plan = [("card", ["KiviDB 1.3.0", "against Garnet, Dragonfly, Redis and Valkey, and against 1.2.2",
                      "AWS bare metal and Azure VMs, December 2026"], 2.6)]
    plan += [("bars", sc, GROW + HOLD) for sc in SCENES[:6]]
    plan += [("qps", None, GROW + HOLD)]
    plan += [("bars", sc, GROW + HOLD) for sc in SCENES[6:]]
    plan += [("card", ["Every number, every engine", "benchmarks/1.3.0/REPORT.md",
                       "github.com/kividbio/kividb"], 2.6)]

    mp4 = os.path.join(OUT, "kividb-1.3.0-benchmarks.mp4")
    writer = imageio_ffmpeg.write_frames(mp4, (W, H), fps=FPS, codec="libx264", quality=None,
                                         pix_fmt_out="yuv420p", ffmpeg_log_level="error",
                                         output_params=["-crf", "26", "-preset", "slow", "-threads", "2",
                                                        "-movflags", "+faststart"])
    writer.send(None)
    webp_frames = []
    frame_no = 0
    for kind, arg, dur in plan:
        for i in range(int(dur * FPS)):
            t = (i / FPS) / GROW
            fig = new_fig(th, W, H, DPI)
            if kind == "card":
                card(fig, th, arg)
            elif kind == "bars":
                draw_bars(fig, arg, th, t, video=True)
            else:
                draw_qps(fig, th, t, video=True)
            fig.canvas.draw()
            rgb = np.asarray(fig.canvas.buffer_rgba())[:, :, :3].copy()
            plt.close(fig)
            writer.send(rgb)
            if frame_no % 2 == 0:  # the WebP at 12 fps, 960x540
                webp_frames.append(Image.fromarray(rgb).resize((960, 540), Image.LANCZOS))
            frame_no += 1
    writer.close()
    webp = os.path.join(OUT, "kividb-1.3.0-benchmarks.webp")
    webp_frames[0].save(webp, save_all=True, append_images=webp_frames[1:], duration=int(1000 / 12),
                        loop=0, quality=70, method=4)
    print(f"video: {frame_no} frames, {frame_no / FPS:.1f} s; mp4 {os.path.getsize(mp4):,} B, webp {os.path.getsize(webp):,} B")
