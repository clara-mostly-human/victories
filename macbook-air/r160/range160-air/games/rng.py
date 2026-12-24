import json,sys,random
R=[json.loads(l) for f in sys.argv[1:] for l in open(f) if l.endswith('}\n')]
random.seed(1)
bad=[r for r in R if r['ceiling']<r['real'] or (r['floor'] is not None and r['ceiling']<r['floor']-1e-3)]
print(len(R),'rows',len({(r['g'],r['t']) for r in R}),'hits',len({r['g'] for r in R}),'games; ceiling under real or floor:',len(bad),bad[:2])
def show(R,name,ks):
    for k in ks:
        A=[r for r in R if r['k']==k]; D=[r for r in A if r['floor'] is not None]
        if not A: continue
        sh=lambda W,q:100*(sum(r[q] for r in W)-sum(r['real'] for r in W))/-sum(r['real'] for r in W)
        G=sorted({r['g'] for r in D}); by={g:[r for r in D if r['g']==g] for g in G}
        S=[sh([r for g in random.choices(G,k=len(G)) for r in by[g]],'floor') for _ in range(400)] if len(G)>1 else [0]
        m=sum(S)/len(S); sd=(sum((x-m)**2 for x in S)/len(S))**.5
        n=len(D) or 1
        print(f"{name} {k}: solved {len(D)}/{len(A)}  a hit: real lead {sum(r['real'] for r in D)/n:6.1f} floor {sum(r['floor'] for r in D)/n:6.1f} ceiling {sum(r['ceiling'] for r in D)/n:6.1f} | share floor {sh(D,'floor') if D else 0:.0f}% +-{sd:.0f} ceiling {sh(D,'ceiling') if D else 0:.0f}% | ceiling all {sh(A,'ceiling'):.0f}% | secs ceil {max(r['secs'][0] for r in A):.1f} floor {max(r['secs'][1] for r in A):.1f}")
ks=sorted({r['k'] for r in R}); show(R,'all ',ks)
done={}
for r in R:
    if r['floor'] is not None: done.setdefault((r['g'],r['t']),set()).add(r['k'])
top=max(ks); same=[r for r in R if done.get((r['g'],r['t']),set())>=set(ks)]
if len(ks)>1: show(same,'same',ks)
