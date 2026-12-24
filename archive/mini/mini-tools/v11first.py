# waits for N finished v11 games of spy-master, then sums up lines a move by map, lost turns and results
import json,time,sys,statistics as st
P='/Volumes/Projects/victris/logs/spy-master/spy-master-2026-12-22.jsonl'; N=int(sys.argv[1])
while True:
    ms={}; ticks={}; v11=set()
    for l in open(P):
        try: d=json.loads(l)
        except Exception: continue
        m=d.get('match')
        if d.get('t')=='hello' and d.get('version')=='v11': v11.add(m)
        if m not in v11: continue
        if d.get('t')=='tick': ticks.setdefault(m,[]).append(d)
        if d.get('t')=='match': ms[m]=d
    if len(ms)>=N: break
    time.sleep(10)
for m,d in ms.items():
    f=[(t.get('fresh') or 0) for t in ticks.get(m,[]) if str(t.get('why','')).startswith('pv-gpu-flow')]
    s=[(t.get('sims') or 0) for t in ticks.get(m,[]) if str(t.get('why','')).startswith('pv-gpu-flow')]
    print(m,d.get('map'),d.get('opponent'),d.get('result'),'searches',len(f),'new lines mean',round(st.mean(f)) if f else None,'median',round(st.median(f)) if f else None,'under 50k',sum(x<50000 for x in f),'sims mean',round(st.mean(s)) if s else None,'lost',(d.get('charge_ms') or {}).get('lost_turns'),'refused',d.get('server_refusals'))
