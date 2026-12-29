import csv, os, statistics as st, sys, json
res2 = sys.argv[1]      # unpacked client results (s2)
all2 = sys.argv[2]      # s2 all.csv
all1 = sys.argv[3]      # s1 all.csv
out = sys.argv[4]
def load(p):
    return list(csv.DictReader(open(p)))
def get(rows, eng, pipe, wl):
    d = {}
    for r in rows:
        e, n = r["label"].rsplit("-r", 1)
        if e == eng and r["pipeline"] == pipe and r["workload"] == wl:
            d[int(n)] = float(r["ops_per_sec"])
    return d
r2 = load(all2); r1 = load(all1)
L = []
M = lambda v: f"{v/1e6:.2f}M"
summ = {}
for name, pipe, wl in [("GET p16", "16", "0:1"), ("SET p16", "16", "1:0"), ("GET p1", "1", "0:1"), ("SET p1", "1", "1:0")]:
    a = get(r2, "kividb130", pipe, wl); b = get(r2, "kividb122", pipe, wl)
    a1 = get(r1, "kividb130", pipe, wl); b1 = get(r1, "kividb122", pipe, wl)
    L.append(f"### {name}, session 2 (order: odd rounds 1.2.2 first, even rounds 1.3.0 first)\n")
    L.append("| round | first | 1.2.2 | 1.3.0 | 1.3.0 vs 1.2.2 |"); L.append("|---|---|---:|---:|---:|")
    ahead = 0
    for k in sorted(a):
        L.append(f"| {k} | {'1.2.2' if k % 2 else '1.3.0'} | {M(b[k])} | {M(a[k])} | {100*(a[k]/b[k]-1):+.1f}% |")
        ahead += a[k] > b[k]
    ma, mb = st.median(a.values()), st.median(b.values())
    L.append(f"\nmedian 1.2.2 {M(mb)} (min-max {M(min(b.values()))}-{M(max(b.values()))}, spread {100*(max(b.values())-min(b.values()))/mb:.1f}%); 1.3.0 {M(ma)} ({M(min(a.values()))}-{M(max(a.values()))}, spread {100*(max(a.values())-min(a.values()))/ma:.1f}%); 1.3.0 vs 1.2.2 {100*(ma/mb-1):+.1f}%; 1.3.0 ahead in {ahead} of {len(a)} rounds")
    pa = list(a.values()) + list(a1.values()); pb = list(b.values()) + list(b1.values())
    L.append(f"pooled 12 rounds: 1.2.2 median {M(st.median(pb))} ({M(min(pb))}-{M(max(pb))}); 1.3.0 median {M(st.median(pa))} ({M(min(pa))}-{M(max(pa))}); 1.3.0 vs 1.2.2 {100*(st.median(pa)/st.median(pb)-1):+.1f}%\n")
    summ[name] = {"s2_130": a, "s2_122": b, "s2_median_130": ma, "s2_median_122": mb, "ahead_rounds": ahead,
                  "pooled_130_median": st.median(pa), "pooled_122_median": st.median(pb), "pooled_130": pa, "pooled_122": pb}
# cross-check: server commands delta in the GET p16 window
L.append("### GET p16 cross-check: server total_commands_processed rate against memtier ops/s\n")
L.append("| round | build | memtier ops/s | server cmds/s (window) | ratio |"); L.append("|---|---|---:|---:|---:|")
X = []
for lab in sorted(os.listdir(res2)):
    d = os.path.join(res2, lab)
    if not os.path.isdir(d): continue
    cm = os.path.join(res2, lab + ".cmds")
    g = os.path.join(d, "d100_p16_r0-1.txt"); s = os.path.join(d, "d100_p16_r1-0.txt")
    if not (os.path.exists(cm) and os.path.exists(g)): continue
    t0 = os.path.getmtime(s) + 3; t1 = os.path.getmtime(g) - 1
    pts = []
    for ln in open(cm):
        p = ln.split()
        if len(p) == 2 and ":" in p[1]:
            try: pts.append((float(p[0]), int(p[1].split(":")[1])))
            except ValueError: pass
    inw = [q for q in pts if t0 <= q[0] <= t1]
    if len(inw) < 5: continue
    rate = (inw[-1][1] - inw[0][1]) / (inw[-1][0] - inw[0][0])
    e, n = lab.rsplit("-r", 1)
    mt = (a if e == "kividb130" else b)[int(n)] if False else get(r2, e, "16", "0:1")[int(n)]
    X.append((int(n), e, mt, rate))
for n, e, mt, rate in sorted(X):
    L.append(f"| {n} | {'1.3.0' if e=='kividb130' else '1.2.2'} | {M(mt)} | {M(rate)} | {rate/mt:.3f} |")
open(os.path.join(out, "tables.md"), "w").write("\n".join(L) + "\n")
summ["cross_check"] = [{"round": n, "build": e, "memtier": mt, "server_rate": r} for n, e, mt, r in sorted(X)]
json.dump(summ, open(os.path.join(out, "summary.json"), "w"), indent=1)
print("\n".join(L))
