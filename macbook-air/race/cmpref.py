import json,sys
ref={}
for l in open(sys.argv[1]):
    p=l.split()
    if len(p)>=6: ref[(p[0],int(p[1]),int(p[2]))]=[float(x) for x in p[3:6]]
for f in sys.argv[2:]:
    got={}
    for l in open(f):
        o=json.loads(l)
        w={r['d']:r['worth'] for r in o['rows'] if r.get('d')}
        got[(o['g'],o['t'],o['x'])]=[w.get(1),w.get(2),w.get(3)]
    common=[k for k in ref if k in got]
    bad=[(k,ref[k],got[k]) for k in common if any(g is None or abs(g-r)>0.002 for g,r in zip(got[k],ref[k]))]
    print(f"{f}: ref {len(ref)}, in both {len(common)}, missing {len(ref)-len(common)}, differ {len(bad)}")
    for b in bad[:5]: print('  ',b)
