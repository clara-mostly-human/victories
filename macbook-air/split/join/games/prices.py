# python3 -I prices.py FILE...: the price a hp on top of the search's own mean, and what each rule of choice would have been worth
import json,sys,math,random
P=[]
for f in sys.argv[1:]:
    for l in open(f):
        if l[0]=='{': P.append(json.loads(l))
G=sorted({p['game'] for p in P}); W=[p for p in P if p['turns'] and p['turns'][0].get('worth') is not None]
D=[p for p in P if p['turns'] and p['turns'][0]['cost']]
print(len(P),'positions of',len(G),'games;',len(W),'where the solver tells the turns apart')
def dep(t,k): return t['cost'][min(k,len(t['cost'])-1)] if len(t['cost']) else None
def boot(f):  # interval over whole games
    r=random.Random(1); by={g:[p for p in W if p['game']==g] for g in G}; v=[]
    for _ in range(400):
        s=[p for g in r.choices(G,k=len(G)) for p in by[g]]
        try: v.append(f(s))
        except ZeroDivisionError: pass
    v.sort(); return v[int(.025*len(v))],v[int(.975*len(v))]
def slope(S,k,lo=0.0,cap=16):  # worth - mean against cost, inside each position, turns with a share of at least lo
    a=b=0.0
    for p in S:
        T=[t for t in p['turns'] if t['share']>=lo and len(t['cost'])>k]
        if len(T)<2: continue
        x=[min(t['cost'][k],cap) for t in T]; y=[t['worth']-t['mean'] for t in T]; mx=sum(x)/len(x); my=sum(y)/len(y)
        a+=sum((u-mx)*(v-my) for u,v in zip(x,y)); b+=sum((u-mx)**2 for u in x)
    return -a/b
def raw(S,k,cap=16):  # worth itself against cost
    a=b=0.0
    for p in S:
        T=[t for t in p['turns'] if len(t['cost'])>k]
        if len(T)<2: continue
        x=[min(t['cost'][k],cap) for t in T]; y=[t['worth'] for t in T]; mx=sum(x)/len(x); my=sum(y)/len(y)
        a+=sum((u-mx)*(v-my) for u,v in zip(x,y)); b+=sum((u-mx)**2 for u in x)
    return -a/b
for k in range(3):
    try:
        f=lambda S:slope(S,k); g=lambda S:raw(S,k); print(f"over {k+3} ticks: a hp takes {raw(W,k):.4f} [{'%.4f, %.4f'%boot(g)}] off a turn's worth; {slope(W,k):.4f} [{'%.4f, %.4f'%boot(f)}] of it the search has not seen")
    except ZeroDivisionError: pass
def gain(rule):
    x={g:[0.0,0,0] for g in G}
    for p in D:
        x[p['game']][1]+=1
        if p not in W: continue
        T=p['turns']; a=T[0]; b=rule(T)
        if b is not a: x[p['game']][0]+=b['worth']-a['worth']; x[p['game']][2]+=1
    n=sum(v[1] for v in x.values()); m=sum(v[0] for v in x.values())/n; r=random.Random(2); L=list(x.values()); q=[]
    for _ in range(400):
        s=r.choices(L,k=len(L)); d=sum(v[1] for v in s); q.append(sum(v[0] for v in s)/max(1,d))
    q.sort(); return m,q[10],q[389],sum(v[2] for v in x.values()),n
top=lambda T:max(T,key=lambda t:t['share'])
print('what a turn is worth more by rule (95% over games), turns changed:')
for m in (2,4,8,16):
    print(f'  refused from {m} hp, deepest: %+.5f [%+.5f, %+.5f] %d of %d'%gain(lambda T:top([t for t in T if t['cost'][-1]<m] or T)))
for m in (2,4,8,16):
    print(f'  refused from {m} hp, only from 4 ticks on: %+.5f [%+.5f, %+.5f] %d of %d'%gain(lambda T:top([t for t in T if len(t['cost'])<2 or t['cost'][-1]<m] or T)))
for lo in (0.02,0.1,0.25):
  for c in (0,0.002,0.004,0.008,0.012,0.02):
    print(f'  best mean less {c} a hp, of turns with {lo} of the most lines: %+.5f [%+.5f, %+.5f] %d of %d'%gain(lambda T:max((t for t in T if t['share']>=lo*T[0]['share']),key=lambda t:(t['mean']-c*t['cost'][-1],t['share']))))
