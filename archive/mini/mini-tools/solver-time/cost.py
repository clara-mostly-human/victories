import json,statistics as st,glob,bisect
T='/private/tmp/claude-501/s/780094771699/scratchpad/solver-time/'
W={'v12':(1797987851,1797988198),'v13':(1797988198,1797988546)}
rows=[json.loads(l) for f in sorted(glob.glob(T+'logs/duel-a-*.jsonl')) for l in open(f)]
tk=[r for r in rows if r['t']=='tick']; ts=[r['ts'] for r in tk]
for n,(a,b) in W.items():
    f=[r for r in tk if a*1000<=r['ts']<=b*1000]
    print(n,'first 20 ticks, longest ms by game:',{m[:16]:max(r['us'] for r in f if r['match']==m and r['tick']<20)//1000 for m in dict.fromkeys(r['match'] for r in f)},'moves over 480 ms',[(r['tick'],r['us']//1000) for r in f if r['us']>480000])
print()
for b in ('quarter-master','foot-soldier','field-marshal','shock-trooper'):
    mp={};c={}
    for l in open(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-12-23.jsonl'):
        if '"t":"hello"' in l: d=json.loads(l); mp[d['match']]=d['map'][:3]
        elif '"t":"tick"' in l and '"why":"pv' in l:
            d=json.loads(l); t=d['ts']
            for n,(x,y) in list(W.items())+[('before',(1797986400,1797987550))]:
                if x*1000<=t<=y*1000:
                    if n=='before': k='-'
                    else:
                        i=bisect.bisect_left(ts,t-200); k='hidden' if i<len(tk) and not tk[i]['enemy_seen'] else 'seen'
                    c.setdefault((n,k),[]).append((d['fresh'] or 0,d['us']))
    print(b,{f'{n} {k}':(len(v),round(st.mean(x[0] for x in v)/1000),'max ms',max(x[1] for x in v)//1000) for (n,k),v in sorted(c.items())})
