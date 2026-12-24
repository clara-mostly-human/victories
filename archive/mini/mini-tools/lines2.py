# lines and time per move of every bot since a moment (UTC, like 2026-12-23T14:00), per map: lines2.py FROM [TO]
import json,glob,sys,datetime
ms=lambda x:datetime.datetime.fromisoformat(x+'+00:00').timestamp()*1000
fr=ms(sys.argv[1]); to=ms(sys.argv[2]) if len(sys.argv)>2 else 9e15
V='/Volumes/Projects/victris/logs/'
for b in('spy-master','shock-trooper','foot-soldier','field-marshal','quarter-master'):
    G={}; cur=None; m=None; ver=None
    for f in sorted(glob.glob(V+f'{b}/{b}-202*.jsonl'))[-1:]:
        for l in open(f):
            if '"t":"hello"' in l: d=json.loads(l); ver=d['version']; mp=d['map']; cur=[]
            elif '"t":"tick"' in l and cur is not None:
                d=json.loads(l)
                if d['tick']>=14: last=d['ts']; cur.append((d.get('fresh') or 0,d['us'],d['why'],d.get('reused') or 0,d.get('enemy_seen')))
            elif '"t":"match"' in l and cur:
                d=json.loads(l); at=last
                G.setdefault((ver,mp),[]).append((at,cur,d)); cur=None
    for k in sorted(G):
        x=[g for g in G[k] if fr<=g[0]<to]
        if not x: continue
        T=[t for g in x for t in g[1] if 'pv' in t[2]]; A=[t for g in x for t in g[1]]
        if not T: print(b,k,'games',len(x),'no searched moves',{t[2] for t in A}); continue
        F=sorted(t[0] for t in T); U=sorted(t[1] for t in A)
        print(f"{b:15}{k[0]:4} {k[1]:11} games {len(x):2} moves {len(T):5} new lines mean {sum(F)/len(F)/1000:6.0f}k median {F[len(F)//2]/1000:6.0f}k p5 {F[len(F)//20]/1000:6.0f}k | ms median {U[len(U)//2]/1000:.0f} p99 {U[int(len(U)*.99)]/1000:.0f} max {U[-1]/1000:.0f} over 700ms {sum(u>700000 for u in U)}")
