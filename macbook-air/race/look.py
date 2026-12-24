import json,sys,collections
L=[json.loads(l) for l in open(sys.argv[1])]; print(len(L),list(L[0].keys())); print(json.dumps(L[0])[:1500])
print(collections.Counter((j['us'],j['state']['tick']) for j in L).most_common(5)); print('names',len({j['game'] for j in L}))
c=collections.Counter(); hp=collections.Counter()
for j in L:
    s=j['state']; c[(len(s['projectiles']),len(s['areas']))]+=1; hp[tuple(f['hp'] for f in s['fighters'])]+=1
print(c,hp.most_common(5)); print(collections.Counter(tuple(sorted((k,v) for k,v in s['fighters'][0]['cooldowns'].items())) for s in (j['state'] for j in L)).most_common(3))
print(collections.Counter(j['state']['fighters'][1]['state'] for j in L), collections.Counter(j['state']['pickups'][0]['available'] for j in L if j['state']['pickups']))
print({k:v for k,v in L[0].items() if k!='state'})
