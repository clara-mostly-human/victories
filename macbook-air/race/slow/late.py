import json,sys,glob,time
f=lambda ms: time.strftime('%H:%M:%S',time.localtime(ms/1e3))+'.%03d'%(ms%1000)
ours={}
for l in open('/Users/me/Projects/victris/race/trees-build/logs/foot-soldier/foot-soldier-2026-12-23.jsonl'):
    d=json.loads(l)
    if d.get('t')=='tick': ours[(d['match'],d['tick'])]=d
for p in sys.argv[1:]:
    R=[json.loads(l) for l in open(glob.glob(p+'/*who-played.jsonl')[0])]
    R=[r for r in R if r.get('t')=='turn']; by={}
    for r in R: by[r['by']]=by.get(r['by'],0)+1
    ov=[]
    for r in R:
        o=ours.get((r['match'],r['tick']))
        if o and r['by']=='far': ov.append((r['ms']-o['us']/1e3,r))
    v=sorted(x for x,_ in ov); n=len(v)
    print(p,by,'way there and back, ms: half within %.0f, 90%% %.0f, 99%% %.0f, most %.0f'%(v[n//2],v[n*9//10],v[n*99//100],v[-1]))
    late=[(r['tick'],f(r['ts']),r['by'],round(r['ms']), round(r['ms']-ours[(r['match'],r['tick'])]['us']/1e3) if (r['match'],r['tick']) in ours else None) for r in R if r['by']!='far' or r['ms']-(ours.get((r['match'],r['tick']),{'us':0})['us'])/1e3>90]
    print(late)
