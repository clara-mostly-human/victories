# live.py [count]: new lines a searched move of each live bot in each kind of window, against the same bot's, version's and map's mean today outside all tests
import json,statistics as st,sys,random
W=[]; cur=None
for l in open('parts.log'):
    t,*r=l.split(); t=int(t)
    if r[0]=='end' and cur: W.append((cur[0],t,cur[1])); cur=None
    elif r[0]!='end': cur=(t,' '.join(r))
if not W: print(0); sys.exit()
t0=min(w[0] for w in W); out={}
for b in('spy-master','shock-trooper','quarter-master','field-marshal','foot-soldier'):
    T=[]; mp=None; g=0
    for l in open(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-12-23.jsonl'):
        if '"t":"hello"' in l: d=json.loads(l); mp=({'v21':'v20','v22':'v20','v17':'v16'}.get(d['version'],d['version']),d['map']); g+=1
        elif '"t":"tick"' in l:
            d=json.loads(l)
            if d['tick']>=14 and 'pv' in d['why']: T.append((d['ts']/1000,mp,d.get('fresh') or 0,d['us']/1000,g))
    base={}
    for t,m,f,u,_ in T:
        if 1798027200<t<1798038300 or 1798039100<t<1798039900: base.setdefault(m,[]).append(f)  # 12:00-15:05Z, 15:18-15:32Z
    base={m:st.mean(x) for m,x in base.items()}
    for k in sorted({w[2] for w in W}):
        x=[(f/base[m],u,gm) for t,m,f,u,gm in T if m in base for a,z,q in W if q==k and a<=t<=z]
        out[b,k]=x
if len(sys.argv)>1:
    print(min(len(out[b,k]) for b in('spy-master','shock-trooper') for k in('spare 1','spare 2') if (b,k) in out)//2 if all((b,k) in out for b in('spy-master','shock-trooper') for k in('spare 1','spare 2')) else 0); sys.exit()
for b in('spy-master','shock-trooper','quarter-master','field-marshal','foot-soldier'):
    print(f'{b:15}',' | '.join(f"{k}: {st.mean(v[0] for v in x):.2f} ({len(x)} moves, {len({v[2] for v in x})} games, slowest {max(v[1] for v in x):.0f} ms)" for (c,k),x in out.items() if c==b and len(x)>5))
D={}
for l in open('cores.log'):
    t,k,p,u,f=l.split(); D.setdefault((k,p),[]).append((float(t),float(u),float(f)))
for q in sorted({w[2] for w in W}):
    R={}
    for a,z,k in W:
        if k!=q: continue
        for (n,p),v in D.items():
            x=[y for y in v if a<=y[0]<=z]
            if len(x)>9: s=x[-1][0]-x[0][0]; R.setdefault(n,[]).append(((x[-1][1]-x[0][1])/s,(x[-1][2]-x[0][2])/s))
    print(q,'| cores (of them fast):',', '.join(f"{n} {st.mean(a for a,_ in r):.2f} ({st.mean(b for _,b in r):.2f})" for n,r in sorted(R.items())))
