# cmp2.py A.jsonl B.jsonl: worths and mixes of two runs, depth by depth
import sys,json,collections
def load(p): return {(j['g'],j['t'],j['x']):{r['d']:r for r in j['rows'] if 'd' in r} for j in map(json.loads,open(p))}
a,b=load(sys.argv[1]),load(sys.argv[2]); T=collections.defaultdict(collections.Counter)
norm=lambda m: sorted((json.dumps(t[0],sort_keys=True),round(t[1],4)) for t in m)
for k in a.keys()&b.keys():
    for d in a[k].keys()|b[k].keys():
        p,q=a[k].get(d),b[k].get(d)
        if not p or not q or p.get('worth') is None or q.get('worth') is None: T[d]['only one has it']+=1; continue
        T[d]['worths']+=1; T[d]['differ']+=abs(p['worth']-q['worth'])>0.002
        T[d]['other mix']+=norm(p['ours'])!=norm(q['ours']) or norm(p['theirs'])!=norm(q['theirs'])
print(len(a),len(b),'positions'); [print(d,dict(T[d])) for d in sorted(T)]
