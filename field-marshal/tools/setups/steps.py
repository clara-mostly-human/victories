# what each real move gave up (4 ticks ahead, exact), by whether the step was taken with the dash still cooling
import sys
from prog import *
import pickle,os
T,H,E=load(); V={}
for p in glob.glob('r4/a--00set*')+glob.glob('res/a--00set5h*'):
    for l in open(p):
        try: v=json.loads(l)
        except: continue
        r=[x for x in v['rows'] if 'values' in x]
        ws=[(x['d'],x['worth']) for x in v['rows'] if 'worth' in x]
        if r and ws: V[K[v['g']]]=(r[-1]['ours'],r[-1]['theirs'],max(ws))
print(len(V),'positions with prices')
IX=[(0,-1),(1,-1),(1,0),(1,1),(0,1),(-1,1),(-1,0),(-1,-1)]
def mir(a,b):
    best=None
    for mx in(0,1):
        for my in(0,1):
            f=lambda p:(20-p[0] if mx else p[0],20-p[1] if my else p[1])
            A,B=f(a),f(b); c=(A[1],A[0],B[1],B[0])
            if best is None or c<best[0]: best=(c,mx,my)
    return best[1:]
def turn(u,m):
    if u==0: return 0
    k=0 if u<9 else 8; d=IX[u-1-k]; d=(-d[0] if m[0] else d[0],-d[1] if m[1] else d[1]); return 1+k+IX.index(d)
def price(g,t,seat):
    """-> (what the real move gave up, worth, list of all moves' prices)"""
    v=T[(g,t)]; a,b=v['f']; ka,kb=key(a,b,N),key(b,a,N); k=min(ka,kb); e=V.get(k)
    if not e: return None
    first=0 if ka<=kb else 1; f=v['f']; m=mir(f[first],f[1-first]); L=e[0] if seat==first else e[1]
    x=L[turn(v['u'][seat][0],m)]
    if x is None or (len(x)==1 and L[0] is None): return None
    if len(x)==1: x=L[0]
    if len(x)==1 or x[0]<3: return None
    return min(x[1],12.),(e[2][1] if seat==first else -e[2][1]),L
if __name__=='__main__':
    n=len(E)
    for who in (0,1):
        A=collections.defaultdict(list); tot=got=0
        for (g,t),v in T.items():
            if not v['saw']: continue
            s=sb(E[g]); seat=s if who==0 else 1-s; f=v['f'][seat]
            if f[3] and f[4]>=0 and f[3]!=0: continue   # stunned or just dashed
            tot+=1; p=price(g,t,seat)
            if p is None: continue
            got+=1; u=v['u'][seat][0]
            can=f[5]==0; dash='dash ready' if f[6]==0 else 'dash cooling'
            what='cannot step' if not can else 'step' if 1<=u<=8 else 'dash' if u else 'stood'
            nxt=T.get((g,t+1)); w1=worth(T,g,t+1,1-seat) if nxt else None
            A[(dash,what)].append((p[0],g,w1 is not None and w1>=11.9,p[1]))
        sc=tot/got/n
        print(['SONGBIRD','WE'][who],'ticks in sight and free to act a game %.1f, priced %.0f%%'%(tot/n,100*got/tot),' given up a game %.1f hp'%(sum(x[0] for q in A.values() for x in q)*sc))
        for k in sorted(A):
            q=A[k]; m=len(q)
            print('   %-13s %-12s %5.1f a game | gave up %.2f a time, %5.1f hp a game | gave up 5 or more: %4.1f%% (%.2f a game) | other has a 12+ setup next tick %4.1f%%'%(k+(m*sc,sum(x[0] for x in q)/m,sum(x[0] for x in q)*sc,100*sum(x[0]>=5 for x in q)/m,sum(x[0]>=5 for x in q)*sc,100*sum(x[2] for x in q)/m)))
