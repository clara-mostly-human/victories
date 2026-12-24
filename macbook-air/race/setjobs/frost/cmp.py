import json,sys
W='/Users/me/Projects/victris/race/setjobs/'
K={}
for l in open(W+'in/frost-kept.jsonl'):
    if l[0]=='{': v=json.loads(l); K[v['g']]=v
n=d=o=0; far=0; a=b=0
for l in open(sys.argv[1]):
    v=json.loads(l); k=K.get(v['g'])
    if not k: continue
    x={r['d']:r for r in k['rows'] if 'worth' in r}; y={r['d']:r for r in v['rows'] if 'worth' in r}
    for t in x.keys()|y.keys():
        if t in x and t in y:
            n+=1; e=abs(x[t]['worth']-y[t]['worth']); far=max(far,e); d+=e>0.002; o+=x[t].get('ours')!=y[t].get('ours'); a+=x[t].get('secs',0); b+=y[t].get('secs',0)
        else: print(v['g'],t,'only','there' if t in x else 'here')
print(n,'depths compared,',d,'more than 0.002 hp apart, farthest %.4f,'%far,o,'with other odds; secs there %.0f, here %.0f'%(a,b))
