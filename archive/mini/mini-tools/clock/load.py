# load.py: every tick of today's and yesterday's clean games of the five bots: tick, the server's charge (from budget_ms_left), our own time (frame in to answer out) -> ticks.json
import gzip,json,glob,os
R='/Volumes/Projects/victris/data/fights/'; G=[]
for day in('2026-12-22','2026-12-23'):
    for f in sorted(glob.glob(R+day+'/*.jsonl.gz')):
        try: L=gzip.open(f,'rt').read().split('\n')
        except Exception: continue
        mp=None; T=[]; b0=None; t0=None; at=None; ans={}; opp=None; label=None; bot=None; end=None
        for l in L:
            if not l: continue
            h=l[:90]
            if '"header"' in l[-80:] or '"t":"header"' in l or '"t": "header"' in l: d=json.loads(l); bot=d['bot']; label=d['label']; start=d['started_ms']; continue
            if '"hello"' in h: d=json.loads(l); mp=d['msg']['map_name'] if 'map_name' in d['msg'] else None; opp=d['msg']['opponent']['name']
            elif '"observation"' in h:
                d=json.loads(l); m=d['msg']; b=m['self'].get('budget_ms_left')
                if b0 is not None and b is not None: T.append((t0,b0-b,ans.get(t0,(None,))[0]))
                b0=b; t0=m['tick']; at=d['ts']; ans.setdefault(t0,(None,))
            elif '"t":"out"' in h.replace(' ','') and t0 is not None:
                d=json.loads(l)
                if ans.get(t0,(None,))[0] is None: ans[t0]=(d['ts']-at,)
            elif '"footer"' in l: end=json.loads(l)
        if bot and mp and len(T)>20 and start>=1797959580000: G.append(dict(bot=bot,label=label,map=mp,opp=opp,start=start,T=T,left=b0,lost=(end or {}).get('lost_turns')))
json.dump(G,open('/private/tmp/claude-501/s/780094771699/scratchpad/clock/ticks.json','w')); print(len(G))
