# where the hp of the hits came from: worth (3 ticks) for the hitter at the tick the weapon was used
import sys
from mk import *
import math
D=int(sys.argv[1]) if len(sys.argv)>1 else 3; P=sys.argv[2] if len(sys.argv)>2 else 'q3/all.jsonl'
T,H,E=load(); N=5
K={}
for l in open('keys-all.jsonl'):
    v=json.loads(l); K[v['id']]=tuple(v['k'])
W={}
for l in open(P):
    try: v=json.loads(l)
    except: continue
    r=[x['worth'] for x in v['rows'] if x.get('d')==D and 'worth' in x]
    if r: W[K[v['g']]]=r[0]
def worth(g,t,seat):
    v=T.get((g,t))
    if not v: return None
    a,b=v['f']; ka,kb=key(a,b,N),key(b,a,N)
    k=min(ka,kb); w=W.get(k)
    if w is None: return None
    # the short position was written with the fighter of the smaller key first, and its worth is for that one
    first=0 if ka<=kb else 1
    return w if seat==first else -w
if __name__=='__main__':
    print(len(W),'solved')
    edges=[-99,-3,-.01,.01,3,5,9,12,15,20,99]
    for who in (0,1):
        c=collections.Counter(); tot=0; none=0
        for g in H:
            b=sb(E[g])
            for h in H[g]:
                if not h['by'] or (h['by']-1==b)!=(who==0): continue
                w=worth(g,h['at'],h['by']-1); tot+=h['hp']
                if w is None: none+=h['hp']; continue
                i=max(i for i in range(len(edges)-1) if w>=edges[i]-1e-9); c[i]+=h['hp']
        print(['songbird on us','we on songbird'][who],'hp',tot,'not solved',round(none/tot,3))
        for i in range(len(edges)-1): print('   worth %6.2f to %6.2f: %5.1f%% of hp'%(edges[i],edges[i+1],100*c[i]/max(1,tot-none)))
    # how often each side is in such a position at all
    for who in (0,1):
        c=collections.Counter(); n=0
        for (g,t) in T:
            w=worth(g,t,sb(E[g]) if who==0 else 1-sb(E[g]))
            if w is None: continue
            n+=1
            for th in (3,5,9,12): c[th]+=w>=th
        print(['songbird','we'][who],'ticks',n,{k:round(v/n,3) for k,v in c.items()})
