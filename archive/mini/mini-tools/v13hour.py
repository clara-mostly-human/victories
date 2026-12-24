# v13hour.py: what the other bots' lines are since v13 plays, against each bot's own mean a map today outside all tests; engine bot's own lines beside
import json,statistics as st,random,time,sys
D='/Volumes/Projects/victris/logs/'; V13=None
for l in open(D+'quarter-master/quarter-master-2026-12-23.jsonl'):
    if '"t":"hello"' in l:
        d=json.loads(l)
        if d['version']=='v13': V13=d['ts']/1000; break
if not V13: print('v13 has not played yet'); sys.exit()
A=float(sys.argv[1]) if len(sys.argv)>1 else V13
same={'v21':'v20','v22':'v20','v17':'v16','v18':'v16','v23':'v20'}; R=random.Random(1); tot=[]
def ticks(b):
    mp=None;g=None
    for l in open(D+f'{b}/{b}-2026-12-23.jsonl'):
        if '"t":"hello"' in l: d=json.loads(l); mp=(same.get(d['version'],d['version']),d['map']); g=d['match']
        elif '"t":"tick"' in l:
            d=json.loads(l)
            if d['tick']>=14 and 'pv' in d['why']: yield d['ts']/1000,mp,d.get('fresh') or 0,d['us']/1000,g
for b in('spy-master','shock-trooper','field-marshal','foot-soldier'):
    T=list(ticks(b)); base={}
    for t,m,f,u,g in T:
        if 1798027200<t<1798038300 or 1798039100<t<1798039900: base.setdefault(m,[]).append(f)
    base={m:st.mean(x) for m,x in base.items()}
    def games(a,z):
        G={}
        for t,m,f,u,g in T:
            if m in base and a<=t<=z and not 1798055295<t<1798055420: G.setdefault(g,[]).append(f/base[m])
        return [x for x in G.values() if len(x)>=20]
    new=games(A,1e12); old=games(1798051140,V13)   # since quarter-master v12 was back, 1:39 PM, until v13
    m=lambda G: sum(map(sum,G))/sum(map(len,G)) if G else 0
    if new and old:
        r=sorted(m(R.choices(new,k=len(new)))/m(R.choices(old,k=len(old))) for _ in range(2000))
        print(f'{b:14} {m(new):.2f} of its mean this morning in {len(new)} games; beside v12 since 1:39 PM {m(old):.2f} in {len(old)}; ratio {m(new)/m(old):.2f} ({r[100]:.2f} to {r[1900]:.2f})')
X={}
for t,m,f,u,g in ticks('quarter-master'):
    if t>=V13: X.setdefault(m[1],[]).append((f,u))
for m,x in X.items(): print('v13',m,len(x),'moves, new lines mean',round(st.mean(v[0] for v in x)),'fewest 5%',round(sorted(v[0] for v in x)[len(x)//20]),'slowest ms',round(max(v[1] for v in x)))
print('since',time.strftime('%T',time.gmtime(V13)),'UTC')
