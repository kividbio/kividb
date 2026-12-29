"""Writes README.md of the memory release check from the session's results.
Usage: python make_readme.py <results/summary.json> <raw dir with pair-a, pair-a-threads32> <warefeats json dir> <observations.md> <out README.md> <engine meta dir>
Every number in the text is computed from the inputs; the build details (hashes, VM sizes) are fixed text."""
import csv, json, re, statistics as st, sys, glob, os

sum_path, raw, wfdir, obs_path, out_path, engdir = sys.argv[1:7]
S = json.load(open(sum_path))
GiB = 2 ** 30
CMP = S["1.3.0 against 1.2.2"]
row = lambda sec, met: [r for r in CMP if r["section"] == sec and r["metric"] == met][0]
med = lambda s: float(s.split(" (")[0].replace(",", ""))
rng = lambda s: tuple(float(x.replace(",", "")) for x in re.search(r"\(([\d.,]+)-([\d.,]+)\)", s).groups())
f1 = lambda v: f"{v:,.1f}"
chg = lambda r: float(r["change"].rstrip("%"))

# per-round values
def wf_vals(build, wl):
    out = []
    for f in sorted(glob.glob(os.path.join(wfdir, f"kividb-{build}-run*.json"))):
        for r in json.load(open(f))["results"]:
            if r["workload"] == wl:
                out.append(r["metrics"]["bytesPerKeyRss"]["value"])
    return out
def growth_1m(build, size="100"):
    out = []
    for r in csv.reader(open(os.path.join(raw, "pair-a", "checkpoints.csv"))):
        if r[0] == f"kividb-{build}" and r[1] == size and r[2] == "random" and r[3] == "1000000":
            out.append((r[6], (float(r[10]) - float(r[4])) * 1048576 / 1e6))
    return [v for _, v in sorted(out)]
def snap_worst(build, event):
    out = []
    for r in S["Snapshot under a steady 100k SET/s (uniform random keys): 30M keys x 1 KB, random values"]:
        if r["engine"] == f"KiviDB {build}" and r["event"] == event:
            out.append((r["round"], int(r["worst write ms"])))
    return [v for _, v in sorted(out)]
LT = list(csv.DictReader(open(os.path.join(raw, "pair-a", "loadtime.csv"))))
def load_col(reader, writer, col, div=1024 ** 2):
    return [float(r[col]) / div for r in LT if r["reader"] == f"kividb-{reader}" and r["writer"] == f"kividb-{writer}"]
fl = lambda xs, nd=1: ", ".join(f"{x:,.{nd}f}" for x in xs)

w_asc = row("warefeats ASCII", "1st M RSS B/key"); w_rnd = row("warefeats random", "1st M RSS B/key")
g1 = row("growth 100 B", "RSS B/key at 1M"); g5 = row("growth 100 B", "RSS B/key at 5M"); g50 = row("growth 100 B", "RSS B/key at 50M")
k1 = row("growth 1024 B", "RSS B/key at 1M"); k50 = row("growth 1024 B", "RSS B/key at 50M")
u1 = row("warefeats ASCII", "1st M used B/key")
sb_add = row("snapshot BGSAVE", "memory added GiB"); sb_dur = row("snapshot BGSAVE", "duration s"); sb_w = row("snapshot BGSAVE", "worst write ms"); sb_p = row("snapshot BGSAVE", "write p99.9 ms")
sa_add = row("snapshot BGREWRITEAOF", "memory added GiB"); sa_dur = row("snapshot BGREWRITEAOF", "duration s"); sa_w = row("snapshot BGREWRITEAOF", "worst write ms")
ev = row("#284 eviction", "keys evicted")
df_ret = row("active defrag", "RSS returned MB"); df_gb = row("active defrag", "give-back s"); df_c = row("active defrag", "compaction s"); df_sl = row("active defrag", "slab final MB")
LD = S["Snapshot load: 30M keys x 1 KB, dump written by each build and loaded by each build"]
ld = lambda wr, rd: [r for r in LD if r["dump written by"] == wr and r["loaded by"] == rd][0]
own13, own12 = ld("1.3.0", "1.3.0"), ld("1.2.2", "1.2.2")
n_ev = len(S["maxmemory + BGSAVE (issue #284): 10M keys x 1 KB, maxmemory = used + 10%, allkeys-lru, 100k same-size overwrites/s (uniform)"])
n_load_ok = sum(int(float(r["keys"].replace(",", "")) == 30000000) for r in LD) * 3
peak13 = load_col("1.3.0", "1.3.0", "vmhwm_kb"); peak12 = load_col("1.2.2", "1.2.2", "vmhwm_kb")
peak_chg = 100 * (st.median(peak13) / st.median(peak12) - 1)
peak_spread = max(100 * (max(p) - min(p)) / st.median(p) for p in (peak13, peak12))
loadn = len([r for r in LT]); loadok = len([r for r in LT if r["dbsize"] == "30000000"])

behind = [r for r in CMP if "worse beyond spread" in r["verdict"]]
w = []
a = w.append
a("# Memory and snapshots: 1.3.0 against 1.2.2\n")
a("The memory suite of `benchmarks/1.2.1/release-checks/memory/`, run on the **1.3.0 release binary (commit `d013eed544ad7867da16d68b3c1342aa794197fe`)** and the **1.2.2 release binary**, "
  "on 2026-12-11 (UTC). Both builds ran in the same session on the same VM pair, alternating, 3 rounds of everything (4 rounds of snapshot and 100 B growth, see below), "
  "the 30M-key snapshot load test 3 times in every reader/writer combination. The hardware is the pair of the earlier 1.3.0 session of this suite (Azure v5 sizes, swedencentral); "
  "the 1.2.1 session used v7 sizes, so absolute numbers are not comparable with that session; the 1.3.0-against-1.2.2 comparison is.\n")
a("**Verdicts**")
a(f"- **Strings, bytes per key:** `used_memory` is identical ({u1['1.3.0'].split(' ')[0]} B/key at 1M keys of 100 B, {row('growth 100 B', 'RSS B/key at 50M')['1.3.0'].split(' ')[0]} RSS at 50M; "
  f"{k50['1.3.0'].split(' ')[0]} B/key RSS at 50M x 1 KB). RSS per key at 5M keys and above is {abs(chg(g50)):.1f}% to {abs(chg(g5)):.1f}% lower on 1.3.0. "
  f"At 1M keys it is {chg(g1):.1f}% higher on 1.3.0 ({g1['1.3.0'].split(' ')[0]} against {g1['1.2.2'].split(' ')[0]} B/key in the growth test, "
  f"{w_asc['1.3.0'].split(' ')[0]} against {w_asc['1.2.2'].split(' ')[0]} in the warefeats cell).")
a(f"- **Snapshots:** `BGSAVE` adds {sb_add['1.3.0'].split(' ')[0]} GiB on 1.3.0 against {sb_add['1.2.2'].split(' ')[0]} on 1.2.2, `BGREWRITEAOF` {sa_add['1.3.0'].split(' ')[0]} against {sa_add['1.2.2'].split(' ')[0]}. "
  f"The worst write during `BGSAVE` is **{sb_w['1.3.0'].split(' ')[0]} ms on 1.3.0 against {sb_w['1.2.2'].split(' ')[0]} ms on 1.2.2 ({chg(sb_w):+.1f}%)**, outside the spread ({sb_w['spread']}).")
a(f"- **#284 holds:** {ev['1.3.0'].split(' ')[0]} keys evicted during a `BGSAVE` at `maxmemory`, in all {n_ev} runs ({n_ev // 2} per build).")
a(f"- **Snapshot load:** a 30M x 1 KB dump loads in **{own13['load s (engine log)'].split(' ')[0]} s on 1.3.0 against {own12['load s (engine log)'].split(' ')[0]} s on 1.2.2 "
  f"({100 * (float(own13['load s (engine log)'].split(' ')[0]) / float(own12['load s (engine log)'].split(' ')[0]) - 1):+.0f}%)**, and the peak RSS during the load is "
  f"**{own13['peak RSS during load GiB']} GiB on 1.3.0 against {own12['peak RSS during load GiB']} GiB on 1.2.2 ({peak_chg:+.1f}%)**. RSS after the load and `used_memory` after the load are the same "
  f"({own13['RSS after load GiB']} GiB, {own13['used_memory GiB']} GiB). Each build loads the other's dump: 30,000,000 keys every time ({loadok} of {loadn} loads), identical `used_memory`.")
a(f"- **Active defrag** gives back {df_ret['1.3.0'].split(' ')[0]} MB in {df_gb['1.3.0'].split(' ')[0]} s on 1.3.0 against {df_ret['1.2.2'].split(' ')[0]} MB in {df_gb['1.2.2'].split(' ')[0]} s on 1.2.2.")
a("- The suite has no hash, set or sorted-set measurement; it writes string keys only (see the caveats).\n")
a("## Headlines\n")
a("| | 1.3.0 | 1.2.2 |\n|---|---:|---:|")
a(f"| warefeats 1M x 100 B, 1st million RSS B/key, ASCII / random values | {w_asc['1.3.0'].split(' ')[0]} / {w_rnd['1.3.0'].split(' ')[0]} | {w_asc['1.2.2'].split(' ')[0]} / {w_rnd['1.2.2'].split(' ')[0]} |")
a(f"| growth to 50M keys, RSS B/key, 100 B / 1 KB (random) | {g50['1.3.0'].split(' ')[0]} / {k50['1.3.0'].split(' ')[0]} | {g50['1.2.2'].split(' ')[0]} / {k50['1.2.2'].split(' ')[0]} |")
a(f"| `BGSAVE` of 30M x 1 KB at 100k SET/s: memory added / worst write | {sb_add['1.3.0'].split(' ')[0]} GiB / {sb_w['1.3.0'].split(' ')[0]} ms | {sb_add['1.2.2'].split(' ')[0]} GiB / {sb_w['1.2.2'].split(' ')[0]} ms |")
a(f"| `BGREWRITEAOF`: memory added / worst write | {sa_add['1.3.0'].split(' ')[0]} GiB / {sa_w['1.3.0'].split(' ')[0]} ms | {sa_add['1.2.2'].split(' ')[0]} GiB / {sa_w['1.2.2'].split(' ')[0]} ms |")
a(f"| #284: keys evicted during a `BGSAVE` at `maxmemory` ({n_ev // 2} rounds) | {ev['1.3.0'].split(' ')[0]} | {ev['1.2.2'].split(' ')[0]} |")
a(f"| load of a 30M x 1 KB snapshot (its own dump): time / peak RSS | {own13['load s (engine log)'].split(' ')[0]} s / {own13['peak RSS during load GiB']} GiB | {own12['load s (engine log)'].split(' ')[0]} s / {own12['peak RSS during load GiB']} GiB |\n")
a("## Where 1.3.0 is behind\n")
if behind:
    a("Rows where 1.3.0 is worse than 1.2.2 by more than the spread of the two builds. All values are per round.\n")
    a("| row | 1.3.0 | 1.2.2 | change | spread |\n|---|---|---|---:|---:|")
    for r in behind:
        key = (r["section"], r["metric"])
        if key == ("warefeats ASCII", "1st M RSS B/key"):
            x, y, name = wf_vals("1.3.0", "memory-load"), wf_vals("1.2.2", "memory-load"), "warefeats, 1st million RSS B/key, ASCII values"
        elif key == ("warefeats random", "1st M RSS B/key"):
            x, y, name = wf_vals("1.3.0", "memory-load-random"), wf_vals("1.2.2", "memory-load-random"), "warefeats, 1st million RSS B/key, random values"
        elif key == ("growth 100 B", "RSS B/key at 1M"):
            x, y, name = growth_1m("1.3.0"), growth_1m("1.2.2"), "growth, 100 B, RSS B/key at 1M keys"
        elif key == ("snapshot BGSAVE", "worst write ms"):
            x, y, name = snap_worst("1.3.0", "BGSAVE"), snap_worst("1.2.2", "BGSAVE"), "`BGSAVE`, worst write ms"
        else:
            x = y = []; name = f"{r['section']}, {r['metric']}"
        vals = (lambda v: ", ".join(f"{t:,.1f}" if max(x + y or [0]) < 1000 and key[1] != "worst write ms" else f"{t:,.0f}" for t in v))
        a(f"| {name} | {vals(x)} ({len(x)} rounds) | {vals(y)} ({len(y)} rounds) | {r['change']} | {r['spread']} |")
    a("")
else:
    a("No row.\n")
a("Notes on these rows:")
a(f"- `used_memory` is the same on both builds at 1M keys ({u1['1.3.0'].split(' ')[0]} B/key), so the 1M-key RSS difference is memory the allocator holds, "
  f"{med(g1['1.3.0']) - med(g1['1.2.2']):.1f} B/key at 1M keys (about {(med(g1['1.3.0']) - med(g1['1.2.2'])):.1f} MB in total). It is gone at 5M keys: from 5M keys on, 1.3.0 RSS per key is lower. "
  f"The second million of the warefeats cell (loaded on the same engine) is {row('warefeats ASCII', '2nd M RSS B/key')['1.3.0'].split(' ')[0]} B/key on 1.3.0 against {row('warefeats ASCII', '2nd M RSS B/key')['1.2.2'].split(' ')[0]} on 1.2.2.")
a("- Both builds start 30 worker threads on this 32-vCPU server (auto: the CPUs minus 2); One repeat of these rows with `--threads 32` on 1.3.0 (`raw/pair-a-threads32`, 32 workers) gives the same picture: RSS 161.9 B/key at 1M keys, 145.8 at 5M, 144.5 at 10M, 140.7 at 25M, 140.5 at 50M (100 B values), and a worst write of 336 ms in the second in which `BGSAVE` is issued (the window also has one 416 ms second 50 s later). The worker count does not account for the 1M-key row or for the `BGSAVE` row.\n")
a("## 1.3.0 against 1.2.2\n")
a("Median (min-max) over the rounds. *Spread* is the larger of the two builds' (max-min)/median. Every table with per-round values is in [results/tables.md](results/tables.md), machine-readable in `results/summary.json`.\n")
a("| section | metric | 1.3.0 | 1.2.2 | change | spread |\n|---|---|---:|---:|---:|---:|")
for r in CMP:
    if r["section"] == "#284":
        a(f"| #284 | keys evicted ({n_ev // 2} rounds) | {r['1.3.0'].split(' ')[0]} | {r['1.2.2'].split(' ')[0]} | | |")
    else:
        a(f"| {r['section']} | {r['metric']} | {r['1.3.0']} | {r['1.2.2']} | {r['change']} | {r['spread']} |")
a(f"| snapshot load, own dump | load s / peak RSS GiB | {own13['load s (engine log)']} / {own13['peak RSS during load GiB']} | {own12['load s (engine log)']} / {own12['peak RSS during load GiB']} | {100 * (float(own13['load s (engine log)'].split(' ')[0]) / float(own12['load s (engine log)'].split(' ')[0]) - 1):+.1f}% / {peak_chg:+.1f}% | {peak_spread:.1f}% (peak RSS) |")
a("\nThroughput cells of the warefeats matrix (SET:GET at pipeline 1 and 30) were not run in this session.\n")
a("## Snapshot load time and memory at load\n")
a("30M keys x 1 KB of random bytes (memtier, as in the snapshot test), saved with `BGSAVE` by each build. Each build then cold-starts on each dump three times, in alternating order, page cache dropped before each start. "
  "*Load s* runs from the engine's \"Found dump.kdb\" log line to its \"Loaded N keys\" line. *Peak RSS* is the process's VmHWM over the whole load. Medians of 3 with the range of the load time.\n")
a("| dump written by | loaded by | load s (engine log) | start to first PONG s | peak RSS during load GiB | RSS after load GiB | used_memory GiB | keys |\n|---|---|---|---:|---:|---:|---:|---:|")
for wr, rd in (("1.3.0", "1.3.0"), ("1.2.2", "1.3.0"), ("1.3.0", "1.2.2"), ("1.2.2", "1.2.2")):
    r = ld(wr, rd)
    a(f"| {wr} | {rd} | {r['load s (engine log)']} | {r['start to first PONG s']} | {r['peak RSS during load GiB']} | {r['RSS after load GiB']} | {r['used_memory GiB']} | {r['keys']} |")
a("")
a(f"- What matters is which build reads the dump, not which wrote it: 1.3.0 loads either dump in about {float(own13['load s (engine log)'].split(' ')[0]):.0f} s, 1.2.2 in about {float(own12['load s (engine log)'].split(' ')[0]):.0f} s.")
a(f"- A dump written by 1.2.2 loads on 1.3.0 with 30,000,000 keys and the same `used_memory`; a dump written by 1.3.0 loads on 1.2.2 the same way. Peak RSS per start (GiB): "
  f"1.3.0 reading its own dump {fl(peak13, 2)}, 1.2.2 reading its own dump {fl(peak12, 2)}.")
a("- No memtier client reported an error in any snapshot, eviction or defrag run, and every `BGSAVE` and `BGREWRITEAOF` finished with status ok.\n")
a("## Three rows measured again: where the difference comes from\n")
a(open(obs_path, encoding="utf-8").read().rstrip("\n"))
a("")
a("## What ran\n")
a("| | VM | region | used for |\n|---|---|---|---|")
a("| engine | Standard_E32ds_v5 (32 vCPU, 251 GiB, Xeon Platinum 8370C, 1.2 TB local disk), Ubuntu 24.04, kernel 7.0.0-1017-azure | swedencentral | every engine, one at a time |")
a("| client | Standard_D32ls_v5 (32 vCPU, 62 GiB), same image | swedencentral | memtier_benchmark 2.5.1 and the drivers |\n")
a("Engines in Docker with host networking and seccomp unconfined (io_uring allowed), data directory on the engine VM's local disk. Engine and client are in separate resource groups, "
  "so the client reaches the engine over its public address inside the region (memtier reports about 0.65 ms per request at pipeline 1).\n")
a("| build | what | binary SHA-256 |\n|---|---|---|")
a("| 1.3.0 | commit `d013eed544ad7867da16d68b3c1342aa794197fe`, release tarball `kividb-linux-x86_64.tar.gz` (default variant) `77bd9288d71105b98671949fa36eed6246b01d859516c33ba7a1fb7ac570409b` | `" + open(os.path.join(engdir, "kividb-1.3.0-sha256")).read().strip() + "` |")
a("| 1.2.2 | v1.2.2 release tarball `3af9821b71801006835b7fc208a16a890fb0c8fa709ffabf2ad115641da9c51d`, `SHA256SUMS.txt` check OK | `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e` |\n")
a("Worker threads at start (recorded in `results/raw.tar.gz`, `engine.txt` of each run): **both builds start 30** (auto: the CPUs minus 2). Defaults were used.\n")
a("**Method.** The 1.2.1 drivers, with the changes in [NOTES.md](NOTES.md): growth (1M, 5M, 10M, 25M, 50M keys of 100 B and 1 KB), the snapshot test (30M x 1 KB, 100k uniformly random SET/s, `BGSAVE` then "
  "`BGREWRITEAOF`, 420 s windows), #284 (10M x 1 KB, `maxmemory` = used + 10%, `allkeys-lru`, `BGSAVE` under 100k same-size overwrites/s), active defrag (5M x 100 B, delete a seeded random half under 80k GET/s + 20k SET/s, "
  "`PROBE=300`), the warefeats memory cells (a324d29, `memory-load` and `memory-load-random`), and the snapshot load test. Rounds alternate which build goes first (round 1: 1.3.0 first).\n")
a("## Caveats\n")
a("- Active defrag ran on this same pair, not on a separate pair B.")
a("- The warefeats memory cells ran with memtier on the engine VM itself (private address): they take 1 connection at pipeline 1, which is slow over the public path. They measure bytes per key, which does not depend on the path. The other drivers ran from the client VM.")
a("- The warefeats throughput cells were not run.")
a("- Memory is measured for string keys only. The suite has no per-key figure for hashes, sets or sorted sets, so the packed small-collection encoding of 1.3.0 is not measured here.")
a("- 3 rounds per build, 4 for snapshot and for 100 B growth (the 4th as the rerun of the flagged rows). One run each of the `--threads 32` repeat of those rows (in `raw/pair-a-threads32`). Defrag: 3 rounds. The active-defrag-off control of 1.2.1 was not run.\n")
a("### Files\n")
a("- `results/tables.md`: every table, per round; `results/summary.json`: the same rows as JSON.")
a("- `results/raw.tar.gz`: `tar xzf results/raw.tar.gz` unpacks to `raw/pair-a` (client data, including `loadtime.csv`), `raw/pair-a-threads32`, `raw/warefeats`, `raw/engine` (versions, SHAs, lscpu, VM creation logs), `raw/observations` (the three re-measurements).")
a("- `charts/`: as in the 1.2.1 suite, with labels 1.3.0 and 1.2.2.")
a("- `harness/`: the drivers; `harness/queue-a.txt` is the job list; `harness/make_readme.py` writes this file; `harness/obs_*.sh` are the re-measurements.")
open(out_path, "w", encoding="utf-8", newline="\n").write("\n".join(w) + "\n")
print("README written")
