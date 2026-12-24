# alvs.py CPU.jsonl GPU.jsonl...: every bound the GPU gave against the CPU's worth of the same position (near-alike sets; same names)
import json,sys
W={}
for l in open(sys.argv[1]):
    d=json.loads(l)
    for r in d['rows']:
        if 'worth' in r: W[(d['g'],r['d'])]=r['worth']
for f in sys.argv[2:]:
    n={}
    for l in open(f):
        j=json.loads(l); w=W.get((j['g'],j['d']))
        if w is None: continue
        c=n.setdefault(j['d'],[0,0,0,None]); c[0]+=1; off=max(j['lo']-w,w-j['hi']); c[1]+=j['hi']-j['lo']<=0.05
        if off>0.01*(1+0.8*(j['d']-2))+0.003:
            c[2]+=1
            if c[3] is None or off>c[3][0]: c[3]=(round(off,3),j['g'],j['lo'],j['hi'],w)
    for d in sorted(n): print(f,d,'ticks:',n[d][0],'compared,',n[d][1],'exact,',n[d][2],'wrong',n[d][3] or '')
