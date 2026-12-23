import json,sys
from collections import Counter
rows=[json.loads(l) for l in open(sys.argv[1])]
n=len(rows); by=Counter(r['found'] for r in rows)
print('positions',n,'found by depth',dict(sorted(by.items())))
hit=[r for r in rows if r['found'] and not r.get('stopped')]
ok=[r for r in hit if r['legal'] and abs(r['loss'])<1e-3]
bad=[r for r in hit if not (r['legal'] and abs(r['loss'])<1e-3)]
print('found and checked',len(hit),'answer right',len(ok),'not right',len(bad),'cannot be played',sum(1 for r in bad if not r['legal']))
if bad:
    ls=[r['loss'] for r in bad if r['legal']]
    print('mean hp lost when not right',round(sum(ls)/max(1,len(ls)),2),'worst',max(ls) if ls else None)
for d in sorted(set(r['found'] for r in hit)):
    h=[r for r in hit if r['found']==d]; print(' depth',d,'right',sum(1 for r in h if r['legal'] and abs(r['loss'])<1e-3),'of',len(h))
for r in bad[:12]:
    print(r['g'],r['t'],'dist',r['dist'],'hp',r['hp'],'stored',r['stored'],'solved',r['solved'],'loss',r['loss'],'worth',r['stored_worth'],r['worth'])
