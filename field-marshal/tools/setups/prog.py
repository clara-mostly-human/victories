# setups reached and taken by program: args none
import sys
from mk import *
import glob
N=5; K={}; W={}
for p in ('keys-all.jsonl','keys-more.jsonl'):
    for l in open(p):
        v=json.loads(l); K[v['id']]=tuple(v['k'])
def rd(p):
    for l in open(p):
        try: v=json.loads(l)
        except: continue
        r=[x['worth'] for x in v['rows'] if x.get('d')==3 and 'worth' in x]
        if r: W[K[v['g']]]=r[0]
rd('q3/all.jsonl')
for p in glob.glob('res/a--00setg3*'): rd(p)
def worth(T,g,t,seat):
    v=T.get((g,t)); a,b=v['f']; ka,kb=key(a,b,N),key(b,a,N); w=W.get(min(ka,kb))
    if w is None: return None
    return w if seat==(0 if ka<=kb else 1) else -w
def runs(T,H,E,g,seat,ts,least=5):
    hs=[h for h in H[g] if h['by']]; free=-1; out=[]
    for t in ts:
        if t<free: continue
        w=worth(T,g,t,seat)
        if w is None or w<least: continue
        free=t+3
        late=sum(h['hp']*(1 if h['by']-1==seat else -1) for h in hs if t<=h['at']<=t+2)
        out.append((w,late,T[(g,t)]['saw'],t))
    return out
if __name__=='__main__':
    S=json.load(open('groups.json')); T1,H1,E1=load(); T2,H2,E2=load('ticks-more.jsonl')
    J=collections.defaultdict(list)
    for (g,e) in E1.items():
        s=sb(e); v='other'
        J['our older programs v songbird'].append((T1,H1,E1,g,1-s)); J['songbird v us'].append((T1,H1,E1,g,s))
    for k,L in S.items():
        name=k.split('/')[0]
        for g in L:
            if g not in E2: continue
            me=E2[g]['bots'].index(name); J[k].append((T2,H2,E2,g,me)); 
            if name!='songbirdx_com': J['opponents of '+k].append((T2,H2,E2,g,1-me))
        if 'v16' in k or 'v30' in k: J['both blind-trained'] += J[k]; J['opponents of both blind-trained']+=J['opponents of '+k]
    by={}
    for (T,name) in ((T1,1),(T2,2)):
        d=collections.defaultdict(list)
        for (g,t) in T: d[g].append(t)
        by[id(T)]={g:sorted(x) for g,x in d.items()}
    print('%-36s games  in sight: setups a game, worth, taken, share | of 12+: setups, worth, taken, share, nothing'%'')
    for k,L in J.items():
        n=len(L); 
        if not n: continue
        R=[r for (T,H,E,g,s) in L for r in runs(T,H,E,g,s,by[id(T)].get(g,[])) if r[2]]
        B=[r for r in R if r[0]>=11.9]
        import math
        f=lambda q:(len(q)/n,sum(r[0] for r in q)/n,sum(r[1] for r in q)/n,100*sum(r[1] for r in q)/max(1e-9,sum(r[0] for r in q)))
        # error of the share by games
        print('%-36s %4d   %5.1f %6.1f %6.1f %4.0f%% | %5.1f %6.1f %6.1f %4.0f%% %4.0f%%'%((k,n)+f(R)+f(B)+(100*sum(r[1]<=0 for r in B)/max(1,len(B)),)))
    import random
    random.seed(1)
    print('share taken with error (95%, by games), all in sight and 12+')
    for k in ('our older programs v songbird','songbird v us','both blind-trained','foot-soldier/v29','field-marshal/v10','songbirdx_com/others'):
        q=[]
        for (T,H,E,g,s) in J[k]:
            r=[x for x in runs(T,H,E,g,s,by[id(T)].get(g,[])) if x[2]]; b=[x for x in r if x[0]>=11.9]
            q.append((sum(x[0] for x in r),sum(x[1] for x in r),sum(x[0] for x in b),sum(x[1] for x in b)))
        def sh(z,i): return 100*sum(x[i+1] for x in z)/max(1e-9,sum(x[i] for x in z))
        for i in (0,2):
            bs=sorted(sh([random.choice(q) for _ in q],i) for _ in range(500)); print('  %-32s %4.0f%% (%.0f to %.0f)'%(k,sh(q,i),bs[12],bs[487]),end='')
        print()
