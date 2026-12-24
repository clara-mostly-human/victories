import json,sys,collections
cut=float(sys.argv[1])  # ms
b={'before':collections.defaultdict(list),'after':collections.defaultdict(list)}
for l in open('/Volumes/Projects/victris/logs/shock-trooper/shock-trooper-2026-12-22.jsonl'):
    if '"version":"v12"' not in l or '"t":"tick"' not in l: continue
    d=json.loads(l)
    if d.get('fresh') is None: continue
    b['before' if d['ts']<cut else 'after'][d.get('why')].append(d['fresh'])
P=lambda a,q:sorted(a)[int(len(a)*q)] if a else None
for k,v in b.items():
    print(k,{w:(len(f),P(f,.5),P(f,.9)) for w,f in v.items() if w and w.startswith('pv')})
