import json,glob,collections
g=collections.defaultdict(list); mp={}
for f in glob.glob('/Users/me/Projects/victris/race/air-bot/logs/foot-soldier/*.jsonl'):
  for l in open(f):
    d=json.loads(l)
    if d.get('t')=='tick': g[(d.get('match'),d.get('why'))].append((d.get('fresh',0),d.get('reused',0),d.get('us',0),d.get('ts',0)))
    elif 'map' in d: mp[d.get('match')]=d['map']
for k,v in g.items():
    n=len(v); us=sorted(x[2] for x in v)
    print(mp.get(k[0]),k,n,'new %d kept %d ms %.1f longest %.1f'%(sum(x[0] for x in v)//n,sum(x[1] for x in v)//n,sum(us)/n/1e3,us[-1]/1e3))
