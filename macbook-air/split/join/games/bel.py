# bel.py FILE: where the true tile stands among the likely ones, by ticks out of sight
import json,sys,collections
l=[json.loads(x) for f in sys.argv[1:] for x in open(f) if x.endswith('\n')]
pos=lambda st,x:st['fighters'][1-x]['pos']
def row(name,S):
    if not S: return
    n=len(S); r=[]; w3=w10=wall=0; near=0
    for v in S:
        t=pos(v['state'],v['x']); al=sum(p[1] for p in v['places']); hit=[i for i,p in enumerate(v['places']) if pos(p[0],v['x'])==t]
        r.append(hit[0] if hit else 99)
        for k,ks in ((3,'3'),(10,'10')):
            s=sum(p[1] for p in v['places'][:k]); h=sum(v['places'][i][1] for i in hit if i<k)/s
            if k==3: w3+=h
            else: w10+=h
        near+=any(max(abs(pos(p[0],v['x'])[0]-t[0]),abs(pos(p[0],v['x'])[1]-t[1]))<=1 for p in v['places'][:3])
    print(f"{name}: {n}; true tile among the first 3 on {100*sum(a<3 for a in r)/n:.0f}%, first 10 {100*sum(a<10 for a in r)/n:.0f}%, all 24 {100*sum(a<24 for a in r)/n:.0f}%; weight on it with 3 tiles {100*w3/n:.1f}%, with 10 {100*w10/n:.1f}%; one of the 3 next to it or on it {100*near/n:.0f}%")
row('all',l)
for a,b in ((1,2),(3,5),(6,10),(11,20),(21,999)): row(f'out of sight {a} to {b} ticks',[v for v in l if a<=v['since']<=b])
