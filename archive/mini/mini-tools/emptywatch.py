# Follows spy-master's log; exits (waking Claude) when 5 search moves in a row bring under 5,000 new lines
# while the wire was not slow (wire_ms under 400), i.e. not the network's doing.
import json,time,os,sys
import glob
def newest(): return sorted(glob.glob('/Volumes/Projects/victris/logs/spy-master/spy-master-202?-??-??.jsonl'))[-1]
P=newest()
f=open(P); f.seek(0,2); run=[]
while True:
    l=f.readline()
    if not l:
        time.sleep(1)
        if newest()!=P: P=newest(); f=open(P)
        continue
    if '"t":"tick"' not in l: continue
    try: d=json.loads(l)
    except Exception: continue
    if d.get('why') not in ('pv-gpu-flow','pv-gpu-flow-guess'): continue
    if (d.get('fresh') or 0)<5000 and (d.get('wire_ms') or 0)<400:
        run.append((d['match'],d['tick'],d.get('fresh'),d.get('sims'),d.get('us'),d.get('wire_ms')))
        if len(run)>=5:
            print(time.strftime('%H:%M:%S',time.gmtime()),'EMPTY SEARCH RUN',run); sys.exit(0)
    else: run=[]
