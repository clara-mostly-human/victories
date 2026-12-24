import json,collections,sys
R='/Users/me/Projects/victris/race/'
base={}
for l in open(R+'seven/seven-air-1315.jsonl'):
    q=json.loads(l)
    for r in q['rows']:
        if 'worth' in r: base[(q['g'],q['t'],r['d'])]=(r['worth'],r['secs'])
for tag in sys.argv[1:]:
    got=[{},{}]
    for i in (1,2):
        for l in open(R+f'runs/few_{tag}{i}.jsonl'):
            q=json.loads(l)
            for r in q['rows']:
                if 'worth' in r: got[i-1][(q['g'],q['t'],r['d'])]=(r['worth'],r['secs'])
    n=collections.defaultdict(collections.Counter)
    for key,(lo,s1) in got[0].items():
        if key not in got[1]: continue
        hi,s2=got[1][key]; c=n[key[2]]; c['n']+=1; c['closed']+=hi-lo<1e-3; c['gap']+=round(hi-lo,3); c['s']+=round(s1+s2,3)
        if key in base:
            v,s=base[key]; c['known']+=1; c['bad']+=not(lo-2e-3<=v<=hi+2e-3); c['lo=v']+=abs(v-lo)<2e-3; c['hi=v']+=abs(v-hi)<2e-3; c['base_s']+=round(s,3)
    print(tag)
    for d in sorted(n): print('  ',d,{k:(round(v,1) if isinstance(v,float) else v) for k,v in n[d].items()})
