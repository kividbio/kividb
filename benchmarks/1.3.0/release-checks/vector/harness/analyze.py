import json,statistics as st,collections,sys
r=json.load(open('summary_all.json'))
short={'h-and-m-2048-angular-filters':'h-and-m','dbpedia-openai-100K-1536-angular':'dbpedia-100K','glove-25-angular':'glove-25','dbpedia-openai-1M-1536-angular':'dbpedia-1M'}
E={'kividb-130':'1.3.0','kividb-122':'1.2.2','kividb-130t32':'1.3.0 --threads 32'}
D=collections.defaultdict(dict)  # (ds,ef,par,eng)->pass->s
I=collections.defaultdict(dict)
for x in r:
    if x['pass'] not in('p1','p2','p3'):continue
    ds=short[x['dataset']];e=E[x['engine']]
    I[(ds,e)][x['pass']]=x
    for s in x['searches']:
        D[(ds,s['ef'],s['parallel'],e)][x['pass']]=s
out=[]
def f(v,n=0):return f"{v:,.{n}f}"
rows=[];worse=[]
order=['h-and-m','dbpedia-100K','glove-25','dbpedia-1M']
keys=sorted({k[:3] for k in D},key=lambda k:(order.index(k[0]),k[2],k[1]))
print("| dataset | ef | clients | 1.3.0 q/s (p1/p2/p3) | 1.2.2 q/s (p1/p2/p3) | median ratio | recall 1.3.0 / 1.2.2 | p99 ms 1.3.0 / 1.2.2 (median) |")
print("|---|---:|---:|---|---|---:|---|---|")
for k in keys:
    a=D[k+('1.3.0',)];b=D[k+('1.2.2',)]
    pa=[a[p]['median_rps'] for p in('p1','p2','p3')];pb=[b[p]['median_rps'] for p in('p1','p2','p3')]
    ma,mb=st.median(pa),st.median(pb)
    ra=[a[p]['recall'] for p in('p1','p2','p3')];rb=[b[p]['recall'] for p in('p1','p2','p3')]
    la=st.median(a[p]['p99_ms'] for p in a);lb=st.median(b[p]['p99_ms'] for p in b)
    ratio=ma/mb
    print(f"| {k[0]} | {k[1]} | {k[2]} | {' / '.join(f(v) for v in pa)} | {' / '.join(f(v) for v in pb)} | {ratio:.3f} | {'/'.join(f'{v:.4f}' for v in ra)} vs {'/'.join(f'{v:.4f}' for v in rb)} | {la:.2f} / {lb:.2f} |")
print()
print("| dataset | ingest s 1.3.0 (p1/p2/p3) | ingest s 1.2.2 | ratio | RSS B/vec 1.3.0 | RSS B/vec 1.2.2 | peak RSS GiB 1.3.0 / 1.2.2 | after-delete RSS GiB (p3) 1.3.0 / 1.2.2 |")
print("|---|---|---|---:|---:|---:|---|---|")
for ds in order:
    g=lambda e,key:[I[(ds,e)][p][key] for p in('p1','p2','p3')]
    ia,ib=g('1.3.0','ingest_s'),g('1.2.2','ingest_s')
    bpv=lambda e:[I[(ds,e)][p]['post_rss']/I[(ds,e)][p]['post_keys'] for p in('p1','p2','p3')]
    ba,bb=bpv('1.3.0'),bpv('1.2.2')
    pk=lambda e:st.median(g(e,'peak_rss'))/2**30
    ad=lambda e:I[(ds,e)]['p3'].get('after_delete_rss',0)/2**30
    print(f"| {ds} | {' / '.join(f(v,1) for v in ia)} | {' / '.join(f(v,1) for v in ib)} | {st.median(ia)/st.median(ib):.3f} | {' / '.join(f(v) for v in ba)} | {' / '.join(f(v) for v in bb)} | {pk('1.3.0'):.2f} / {pk('1.2.2'):.2f} | {ad('1.3.0'):.2f} / {ad('1.2.2'):.2f} |")
print()
for x in r:
    if x['pass']=='purge':
        ms=x['mem_series']; print(x['engine'],len(ms),'peak',x['peak_rss']/2**30,'cleanup_rel',x['cleanup_rel'],'last',ms[-1])
        # RSS at cleanup+45 and minimum afterwards
        cr=x['cleanup_rel']
        import bisect
        for dt in(5,30,45,60):
            row=[m for m in ms if m[0]>=cr+dt]
            if row:print('  +%d'%dt,row[0][1]/2**30,'used',row[0][2])
        print('  min after',min(m[1] for m in ms if m[0]>cr)/2**30)
