import json
f='/Users/me/.claude/projects/-Users-mike-Projects-victris/531479b0-0ae3-4ee3-af64-668a4d36526c.jsonl'
seen=set()
for l in open(f):
    if 'habit' not in l or ('"timestamp":"2026-12-23T14:1' not in l and '"timestamp":"2026-12-23T14:0' not in l): continue
    d=json.loads(l)
    def strings(x):
        if isinstance(x,str): yield x
        elif isinstance(x,dict):
            for v in x.values(): yield from strings(v)
        elif isinstance(x,list):
            for v in x: yield from strings(v)
    for t in strings(d):
        if ('coordinator-relay' in t or 'relay from' in t or 'project_claude_message' in t) and 'habit' in t:
            k=t[:4000]
            if k in seen: continue
            seen.add(k); print(d['timestamp'], t[:2500]); print('=====')
