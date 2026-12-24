# ans.py RUN...: worths against the known answers in ans/
import json,sys
A={}
for m in ('columns','arena','pillars'):
    for l in open(f'ans/{m}.jsonl'):
        i=l.index('"answers":'); h=json.loads(l[:l.index(',"state"')]+'}'); A[(h['game'],h['tick'],h['us'])]=json.loads('{'+l[i:].rstrip())['answers']
for f in sys.argv[1:]:
    n={}; bad=[]; secs={}
    for l in open(f'runs/{f}.jsonl'):
        j=json.loads(l); a=A.get((j['g'],j['t'],j['x']))
        if a is None: print('not among them',j['g'],j['t']); continue
        for r in j['rows']:
            d=r['d']; k=n.setdefault(d,[0,0,0,0]); secs.setdefault(d,[]).append(r.get('secs',0))
            if 'worth' not in r: k[2]+=1; continue
            if str(d) not in a: continue
            k[0]+=1; off=abs(a[str(d)]['worth']-r['worth']); k[3]=max(k[3],off)
            if off>0.0021: k[1]+=1; bad.append((round(off,3),d,j['g'],j['t'],j['x'],a[str(d)]['worth'],r['worth']))
    print(f,{d:f'{v[0]} compared, {v[1]} differ, {v[2]} not done, most {v[3]:.4f}' for d,v in sorted(n.items())})
    for b in sorted(bad,reverse=True)[:10]: print('  ',b)
