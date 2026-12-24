# score.py FOLDER: the score so far of each way, by map and together: games, points, the pairs (each start twice), hp apart a game
import glob,re,sys
from collections import defaultdict
P=defaultdict(dict);H=defaultdict(dict);T=[]
for f in sorted(glob.glob(sys.argv[1]+'/mend-*-90[0-9][0-9].txt')):
    m,first=re.match(r'mend-(\w+-21)-(\d+)',f.split('/')[-1]).groups(); w='mended'; base=int(first)*1000
    for l in open(f):
        a=l.split()
        if a[:1]==['GAME'] and len(a)>=10: P[w,m][base+int(a[1])]=float(a[2]); H[w,m][base+int(a[1])]=float(a[4])-float(a[5]); T.append((int(a[7]),float(a[9]),float(a[10])))
def tell(n,p,h):
    k=len(p)
    if not k: return
    x=list(p.values()); y=list(h.values()); s=sum(x)/k; pr=defaultdict(list)
    for i,v in p.items(): pr[i[0],i[1]//2].append((v,h[i]))
    q=[(sum(a for a,_ in z)/2,sum(b for _,b in z)/2) for z in pr.values() if len(z)==2]
    e=lambda v:(sum((t-sum(v)/len(v))**2 for t in v)/max(1,len(v)-1)/len(v))**.5 if len(v)>1 else float('nan')
    print(f"{n}: {k} games, {x.count(1.0)} won, {x.count(0.0)} lost, {x.count(.5)} drawn, {100*s:.1f}% +-{100*e(x):.1f}; hp {sum(y)/k:+.1f} +-{e(y):.1f} a game; by whole pairs ({len(q)}) {100*sum(a for a,_ in q)/max(1,len(q)):.1f}%")
if T: print(f"a game {sum(t[0] for t in T)/len(T):.0f} ticks, a move {sum(t[1] for t in T)/len(T):.0f} and {sum(t[2] for t in T)/len(T):.0f} ms")
for w in ('mended',):
    a={};b={}
    for (v,m) in P:
        if v==w:
            tell(f"  {w} {m}",{(m,i):t for i,t in P[v,m].items()},{(m,i):t for i,t in H[v,m].items()})
            a.update({(m,i):t for i,t in P[v,m].items()}); b.update({(m,i):t for i,t in H[v,m].items()})
    tell(w,a,b)
