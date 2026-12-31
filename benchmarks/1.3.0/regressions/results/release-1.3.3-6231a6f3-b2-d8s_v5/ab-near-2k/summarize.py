import glob,re,collections,statistics as st
d=collections.defaultdict(lambda:collections.defaultdict(list))
for f in glob.glob("ab/*/log"):
    v=f.replace("\\","/").split("/")[1].split("-")[0]
    m={k:float(x) for k,x in re.findall(r"\] (\S+) = ([-0-9.]+)",open(f).read())}
    for k in m:
        if k.startswith("rss_b"): d[k][v].append(m[k]-int(k[6:]))
        elif k.startswith("worst"): d[k][v].append(m[k])
    if m: d["sum_rss"][v].append(sum(x-int(k[6:]) for k,x in m.items() if k.startswith("rss_b")))
    if m:
        d["over3"][v].append(m["worst_overhead_pct"]>3)
for k,x in sorted(d.items()):
    print(k,{v:(len(a),round(st.mean(a),2),round(st.median(a),2),round(min(a),2),round(max(a),2),"sd",round(st.pstdev(a),2)) for v,a in sorted(x.items())})
