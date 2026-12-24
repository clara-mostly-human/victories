# python3 -I unsolved.py OUT.jsonl ... : the "game tick player" line of every position that hit the time limit, and to stderr how many at which depth
import json,sys,collections
c=collections.Counter(); n=0
for f in sys.argv[1:]:
    for l in open(f):
        try: r=json.loads(l)
        except ValueError: continue
        n+=1
        s=[q for q in r['rows'] if q.get('stopped')]
        if s: c[s[0].get('d')]+=1; print(r['g'],r['t'],r['x'])
print(n,'positions, stopped at depth',dict(c),file=sys.stderr)
