# what the live bots lose in each kind of window: new lines a searched move against the same bot's and map's mean outside all windows
import json,statistics as st
S='/private/tmp/claude-501/s/780094771699/scratchpad/engine/'; W=[]; cur=None
for l in open(S+'parts.log'):
    t,*r=l.split(); t=int(t)
    if r[0]=='bots': cur=(t,' '.join(r[1:]))
    elif r[0]=='end' and cur: W.append((cur[0]+(14 if cur[1]!='0 0' else 0),t,cur[1])); cur=None
W=[w for w in W if w[0]>1798041600]; t0,t1=min(w[0] for w in W),max(w[1] for w in W)
print('windows',len(W),'from',t0,'to',t1)
for b in('spy-master','shock-trooper','quarter-master','field-marshal','foot-soldier'):
    T=[]; mp=None
    for l in open(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-12-23.jsonl'):
        if '"t":"hello"' in l: mp=json.loads(l)['map']
        elif '"t":"tick"' in l:
            d=json.loads(l)
            if d['tick']>=14 and 'pv' in d['why'] and d['ts']/1000>t0-7200: T.append((d['ts']/1000,mp,d.get('fresh') or 0,d['us']/1000))
    base={}
    for t,m,f,u in T:
        if t<t0-60: base.setdefault(m,[]).append(f)
    base={m:st.mean(x) for m,x in base.items()}
    out=[]
    for k in sorted({w[2] for w in W}):
        x=[(f/base[m],u) for t,m,f,u in T if m in base for a,z,q in W if q==k and a<=t<=z]
        if len(x)>5: out.append(f"{k}: {st.mean(v[0] for v in x):.2f} ({len(x)}, slowest {max(v[1] for v in x):.0f} ms)")
    print(f'{b:15}',' | '.join(out))
D={}
for l in open(S+'cores.log'):
    t,k,p,u,f=l.split(); D.setdefault((k,p),[]).append((float(t),float(u),float(f)))
for q in sorted({w[2] for w in W}):
    R={}
    for a,z,k in W:
        if k!=q: continue
        for (n,p),v in D.items():
            x=[y for y in v if a<=y[0]<=z]
            if len(x)>3: s=x[-1][0]-x[0][0]; R.setdefault(n,[]).append(((x[-1][1]-x[0][1])/s,(x[-1][2]-x[0][2])/s))
    print(q,'| cores used (of them fast):',', '.join(f"{n} {st.mean(a for a,_ in r):.2f} ({st.mean(b for _,b in r):.2f})" for n,r in sorted(R.items())))
