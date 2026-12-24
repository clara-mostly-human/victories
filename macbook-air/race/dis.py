import json,collections
R='/Users/me/Projects/victris/race/'
base={}
for l in open(R+'seven/seven-air-1229.jsonl'):
    q=json.loads(l)
    for r in q['rows']:
        if 'worth' in r: base[(q['g'],q['t'],r['d'])]=r['worth']
for k in 'su':
    got=[{},{}]; secs=[0,0]; last=[{},{}]
    for i in (1,2):
        for l in open(R+f'runs/dis_{k}{i}.jsonl'):
            q=json.loads(l)
            for r in q['rows']:
                if 'worth' in r: got[i-1][(q['g'],q['t'],r['d'])]=r['worth']; secs[i-1]+=r['secs']; last[i-1][(q['g'],q['t'])]=max(last[i-1].get((q['g'],q['t']),0),r['d'])
    n=collections.defaultdict(collections.Counter)
    for key,lo in got[0].items():
        if key not in got[1]: continue
        hi=got[1][key]; d=key[2]; c=n[d]; c['both']+=1; c['closed']+=abs(hi-lo)<1e-6
        if key in base:
            c['known']+=1; c['closed_known']+=abs(hi-lo)<1e-6; c['bad']+=not(lo-1e-3<=base[key]<=hi+1e-3); c['gap']+=hi-lo; c['lo=v']+=abs(base[key]-lo)<1e-3; c['hi=v']+=abs(base[key]-hi)<1e-3
    print(k,'secs',[round(s,1) for s in secs],'positions',[len(x) for x in last],'to 7',[sum(v>=7 for v in x.values()) for x in last])
    for d in sorted(n): print('  ',d,dict(n[d]))
