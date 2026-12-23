import sys
from mk import *
N=5; P=collections.Counter(); seen=set()
with open('ticks-own.jsonl','w') as o:
    for l in open('own-pos.jsonl'):
        v=json.loads(l)
        if (v['g'],v['t']) in seen: continue
        seen.add((v['g'],v['t'])); o.write(l); a,b=v['f']; P[min(key(a,b,N),key(b,a,N))]+=1
old=set()
for p in ('keys-all.jsonl','keys-more.jsonl'): old|={tuple(json.loads(l)['k']) for l in open(p)}
ks=[k for k in P if k not in old]; random.seed(2); random.shuffle(ks)
with open('keys-own.jsonl','w') as o:
    for i,k in enumerate(ks): o.write(json.dumps({'id':'w%d'%i,'k':k,'f':fighters(k,N)})+'\n')
print(len(seen),'ticks',len({g for g,_ in seen}),'games',len(P),'positions,',len(ks),'new')
