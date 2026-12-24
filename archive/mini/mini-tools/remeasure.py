import json,collections,sys,time
T_SWAP=1797916779000; T_QUIET=1797917233000  # 05:19:39Z spy-master v8; 05:27:13Z range job stopped
T_END=int(sys.argv[1]) if len(sys.argv)>1 else int(time.time()*1000)
P=lambda a,q:sorted(a)[min(len(a)-1,int(len(a)*q))] if a else None
for bot,ver in (('shock-trooper','v12'),('quarter-master','v10')):
    b={'before (to 05:19:39Z)':collections.defaultdict(list),'v8 + range job (05:19:39-05:27:13Z)':collections.defaultdict(list),'quiet (05:27:13Z on)':collections.defaultdict(list)}
    for l in open(f'/Volumes/Projects/victris/logs/{bot}/{bot}-2026-12-22.jsonl'):
        if f'"version":"{ver}"' not in l or '"t":"tick"' not in l: continue
        d=json.loads(l)
        if d.get('fresh') is None or d['ts']>T_END: continue
        k=list(b)[0 if d['ts']<T_SWAP else 1 if d['ts']<T_QUIET else 2]
        b[k][d.get('why')].append(d['fresh'])
    print(bot,ver)
    for k,v in b.items():
        print('  ',k,{w:(len(f),P(f,.5),P(f,.9)) for w,f in v.items() if w and w.startswith('pv') and len(f)>20})
