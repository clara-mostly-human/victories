# the solved positions by placement, the winner's seat first, for reduceq.py. args: D solved.jsonl TH out
import sys
from a3 import *; import patterns as pt
TH=float(sys.argv[3]); M=D
cnt=collections.Counter(); hit=collections.Counter()
for (g,t),v in T.items():
    a,b=v['f']; cnt[key(a,b,N)]+=1; cnt[key(b,a,N)]+=1
for g in H:
    for h in H[g]:
        v=T.get((g,h['at']))
        if h['by'] and v: hit[key(v['f'][h['by']-1],v['f'][h['on']-1],N)]+=h['hp']
PL=collections.defaultdict(dict)
for k,w in W.items():
    f=fighters(k,N); k2=key(f[1],f[0],N)
    for kk,ww in ((k,w),(k2,-w)):
        # (waits come back from `fighters` as they were for the solver: same place in `cnt` once clipped)
        pl,me,th=pt.split(kk,M); q=(tuple(me),tuple(th)); x=PL[pl].get(q)
        c=1000*hit[kk]+cnt[kk]*max(ww,0)
        if x: x[0]+=c
        else: PL[pl][q]=[c,me,th,round(ww,3)]
n=0
with open(sys.argv[4],'w') as o:
    for pl,L in sorted(PL.items()):
        L=list(L.values()); win=sum(x[3]>=TH for x in L)
        if win: n+=win; o.write(json.dumps({'pl':pl,'L':L,'win':win})+'\n')
print(n,'winning,',len(PL),'placements')
