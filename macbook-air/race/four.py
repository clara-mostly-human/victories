import json,sys
def rd(f): return {(j['g'],j['t'],j['x']):j for j in map(json.loads,open(f))}
a=rd(sys.argv[1]); b=rd(sys.argv[2])
for k in sorted(set(a)|set(b)):
    f=lambda j: '  '.join(f"{r['d']}: {r.get('worth')} {r['secs']:.2f}s" for r in j['rows'] if 'd' in r and r['d']>2) if j else 'none'
    print(k[0][:8],k[1],k[2],'| A',f(a.get(k)),'| B',f(b.get(k)))
