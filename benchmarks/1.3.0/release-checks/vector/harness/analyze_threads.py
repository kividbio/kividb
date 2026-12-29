import json,statistics as st,collections
r=json.load(open('summary_thr.json'))
short={'h-and-m-2048-angular-filters':'h-and-m','dbpedia-openai-100K-1536-angular':'dbpedia-100K','glove-25-angular':'glove-25'}
N={'kividb-130':'1.3.0 default','kividb-130t32':'1.3.0 --threads 32','kividb-122':'1.2.2 default'}
D=collections.defaultdict(dict);I=collections.defaultdict(dict)
for x in r:
    ds=short[x['dataset']];e=N[x['engine']];I[(ds,e)][x['pass']]=x['ingest_s']
    for s in x['searches']:D[(ds,s['ef'],s['parallel'],e)][x['pass']]=s
keys=sorted({k[:3] for k in D},key=lambda k:(['h-and-m','dbpedia-100K','glove-25'].index(k[0]),k[2],k[1]))
print("| dataset | ef | clients | 1.3.0 default q/s (t1/t2) | 1.3.0 --threads 32 q/s | 1.2.2 default q/s | 1.3.0 default / 1.2.2 | 1.3.0 --threads 32 / 1.2.2 | recall (1.3.0 default, 1.3.0 t32, 1.2.2) | p99 ms (same order) |")
print("|---|---:|---:|---|---|---|---:|---:|---|---|")
f=lambda v:f"{v:,.0f}"
for k in keys:
    g={e:D[k+(e,)] for e in N.values()}
    q={e:[g[e][p]['median_rps'] for p in('t1','t2')] for e in g}
    m={e:st.mean(q[e]) for e in q}
    rc=[f"{st.mean(g[e][p]['recall'] for p in g[e]):.4f}" for e in N.values()]
    p9=[f"{st.mean(g[e][p]['p99_ms'] for p in g[e]):.2f}" for e in N.values()]
    print(f"| {k[0]} | {k[1]} | {k[2]} | {' / '.join(map(f,q['1.3.0 default']))} | {' / '.join(map(f,q['1.3.0 --threads 32']))} | {' / '.join(map(f,q['1.2.2 default']))} | {m['1.3.0 default']/m['1.2.2 default']:.3f} | {m['1.3.0 --threads 32']/m['1.2.2 default']:.3f} | {' / '.join(rc)} | {' / '.join(p9)} |")
print()
print("| dataset | ingest s 1.3.0 default (t1/t2) | 1.3.0 --threads 32 | 1.2.2 default |")
print("|---|---|---|---|")
for ds in ['h-and-m','dbpedia-100K','glove-25']:
    print(f"| {ds} | "+" | ".join(' / '.join(f"{I[(ds,e)][p]:.1f}" for p in('t1','t2')) for e in N.values())+" |")
