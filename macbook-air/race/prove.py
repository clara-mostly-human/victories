# prove.py: the bounds in runs/prove.jsonl against what the CPU found (runs/proved.jsonl)
import json
W={}
for l in open('runs/proved.jsonl'):
    d=json.loads(l)
    for r in (r for r in d['rows'] if 'worth' in r): W[(d['g'],r['d'])]=(r['worth'],r['worth'])
n=bad=no=0; worst=[]
for l in open('runs/prove.jsonl'):
    j=json.loads(l); w=W.get((j['game'],j['r'])); n+=1
    if w is None: no+=1; continue
    off=max(j['lo']-w[1],w[0]-j['hi'])
    if off>0.003:
        bad+=1; worst.append((off,j['r'],j['game'],'floor' if j['lo']>w[1] else 'ceiling',j['lo'],j['hi'],w,'shots',[(p['owner'],p['pos']) for p in j['state']['projectiles']],'frost',[(a['owner'],a['pos'],a['explodes_tick']) for a in j['state']['areas']],'tick',j['state']['tick'],j.get('about','')))
worst.sort(key=lambda w:-w[0]); print(n,'positions,',no,'without an answer,',bad,'wrong')
for w in worst[:12]: print(*w)
