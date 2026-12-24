import gzip,json,glob,os,datetime,collections
os.chdir('/Volumes/Projects/victris')
# what the ladder charged for a turn minus the time between observation and answer in the gateway's own recording
rows=[]; T=[]
for f in glob.glob('data/fights/2026-12-23/*.jsonl.gz'):
    if os.path.getmtime(f)<1798067409-3*3600: continue
    n=os.path.basename(f)[:-9]; m,b=n.split('-',1)
    try: L=[json.loads(l) for l in gzip.open(f,'rt')]
    except Exception: continue
    if not L: continue
    cur=None; ans=None; turns=0; bad=[]
    for d in L:
        if d['t']=='in' and (d.get('msg') or {}).get('type')=='observation':
            o=d['msg']; bud=o['self'].get('budget_ms_left')
            if cur and ans and bud is not None and cur[2] is not None:
                turns+=1; extra=cur[2]-bud-(ans-cur[1])
                if extra>200: bad.append((cur[0],round(extra),ans))
            cur=(o['tick'],d['ts'],bud); ans=None
        elif d['t']=='out' and cur and ans is None: ans=d['ts']
    rows.append((L[0].get('started_ms',0),b,m,turns,bad))
rows.sort(); by=collections.defaultdict(lambda:[0,0,0])
for s,b,m,t,bad in rows:
    k=by[(datetime.datetime.fromtimestamp(s/1000).strftime('%H'),b)]; k[0]+=1; k[1]+=t; k[2]+=len(bad)
    if m=='g6379464_d473c3c6': print(m,t,bad); T=bad
for k in sorted(by): print(k,'games %d turns %d slow %d'%tuple(by[k]))
print('others slow within 1 s of its slow turns:')
for s,b,m,t,bad in rows:
    if m!='g6379464_d473c3c6':
        for x in bad:
            if any(abs(x[2]-y[2])<1000 for y in T): print(b,m,x)
