import json,sys
W='/Users/me/Projects/victris/race/setjobs/'
A={}; cur=None
for f in ('m1max-1303','m1max-1339'):
    for l in open(W+'kit/%s.jsonl'%f):
        if l[0]=='#': cur=l[2:].strip(); A[cur]=[]
        elif cur and l.strip(): A[cur].append(json.loads(l))
d=sys.argv[1]; n=same=q=dw=do=0; far=0
import os
for name in A:
    p=f'{d}/{name}.jsonl'
    if not os.path.exists(p): continue
    for a,b in zip(A[name],map(json.loads,open(p))):
        assert a['pl']==b['pl']; n+=1; same+=a==b
        x={json.dumps(o[:2]):o for o in a['ok']}; y={json.dumps(o[:2]):o for o in b['ok']}
        if x.keys()!=y.keys(): q+=1; print(name,a['pl'],'different needs',len(x),len(y),a['asked'],b['asked'])
        for k in x.keys()&y.keys():
            e=abs(x[k][2]-y[k][2]); far=max(far,e); dw+=e>0.002; do+=x[k][3]!=y[k][3]
print(n,'placements,',same,'the same to the letter,',q,'with other needs,',dw,'worths more than 0.002 hp apart, farthest %.4f,'%far,do,'with other odds of our moves')
