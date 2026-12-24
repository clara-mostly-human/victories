# why.py TABLE...: what the search's own move gives up exactly on hidden turns, no limit of time, by how long the opponent has been out of sight;
# over the likely tiles (first 3, first 10) and at the true one, and what refusing from a limit on would change
import json,sys,math
R=[json.loads(l) for f in sys.argv[1:] for l in open(f) if l.endswith('\n')]
def exp(r,i,n,d): 
    w=r['weights'][:n]; s=sum(w); return sum(a*c[i][d-3] for a,c in zip(w,r['costs']))/s
def ms(l):
    if not l: return '-'
    m=sum(l)/len(l); return f'{m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}'
G=[('1-3',1,3),('4-10',4,10),('11-20',11,20),('21+',21,999),('all',1,999)]
for name,a,b in G:
    q=[r for r in R if a<=r['since']<=b]
    if not q: continue
    n=len(q); own=[max(exp(r,0,3,4),exp(r,0,3,5)) for r in q]; t=[r['true'][0][2] for r in q]
    print(f"since {name:5}: {n:4} turns, own move gives up over 3 tiles 0.5+ hp on {sum(o>=.5 for o in own)} ({100*sum(o>=.5 for o in own)/n:.1f}%), 1.5+ on {sum(o>=1.5 for o in own)} ({100*sum(o>=1.5 for o in own)/n:.1f}%); at the true tile over 5 ticks {sum(t)/n:.2f} hp a turn, 3+ on {sum(x>=3 for x in t)}; true tile in first 3: {100*sum(r['among'] is not None and r['among']<3 for r in q)/n:.0f}%")
for tiles in (3,10):
    for lim in (0.5,1,1.5,3):
        g=[];
        for r in R:
            if len(r['turns'])<2 or len(r['costs'][0])<len(r['turns']): continue
            c=[exp(r,i,tiles,5) for i in range(len(r['turns']))]; best=min(c)
            now=max((i for i in range(len(c)) if c[i]<best+lim-1e-6),key=lambda i:r['turns'][i][1])
            if now: g.append((r['true'][0][2]-r['true'][now][2],r['since']))
        l=[x[0] for x in g]
        print(f"tiles {tiles:2} from {lim} hp, 5 ticks, no limit of time: changes {len(g)} of {len(R)} ({100*len(g)/len(R):.1f}%), saves at the true tile {ms(l)} each, sum {sum(l):+.0f} hp; after more than 10 ticks out of sight: {sum(x[1]>10 for x in g)}")
