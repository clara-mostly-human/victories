# compare.py CPU GPU: worths at each depth, and who finished what
import json, sys
def load(f): return {(j['g'], j['t'], j['x']): {r['d']: r for r in j['rows'] if 'd' in r} for j in map(json.loads, open(f))}
a, b = load(sys.argv[1]), load(sys.argv[2])
for d in range(1, 1 + max(max(r, default=0) for r in b.values())):
    both, off, mine, theirs = 0, [], 0, 0
    for k in a.keys() & b.keys():
        x, y = (q[k].get(d, {}).get('worth') for q in (a, b))
        if x is not None and y is not None:
            both += 1
            if abs(x - y) > 0.0015: off.append((k, x, y))
        else:
            theirs += y is None and x is not None
            mine += x is None and y is not None
    print(f'{d} ticks: {both} finished in both files, {len(off)} differ; only in {sys.argv[1]}: {theirs}, only in {sys.argv[2]}: {mine}', off[:5])
