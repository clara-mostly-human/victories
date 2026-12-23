# distinct clean positions of a map's games within 7 tiles, those a hit came from first -> keys-MAP.jsonl
import sys; M=sys.argv[1]
from mk import *
T,H,E=load(f'ticks-{M}.jsonl'); N=5; S=json.load(open(f'groups-{M}.json')); mine=set(S['songbird v us'])
P={}
hit={(g,h['at']) for g in H for h in H[g] if h['by']}
for (g,t),v in T.items():
    a,b=v['f']
    if max(abs(a[0]-b[0]),abs(a[1]-b[1]))>7: continue
    k=min(key(a,b,N),key(b,a,N)); p=(0 if g in mine else 1,0 if (g,t) in hit else 1); P[k]=min(P.get(k,(9,9)),p)
ks=sorted(P); random.seed(2); random.shuffle(ks); ks.sort(key=lambda k:P[k])
with open(f'keys-{M}.jsonl','w') as o:
    for i,k in enumerate(ks): o.write(json.dumps({'id':'%s%d'%(M[0],i),'k':k,'f':fighters(k,N)})+'\n')
print(M,len(T),'ticks,',len(ks),'positions,',sum(P[k]==(0,0) for k in ks),'with a hit,',sum(P[k][0]==0 for k in ks),'v songbird')
