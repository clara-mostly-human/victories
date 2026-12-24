# lines a move and late moves of each bot between two moments: slowcost.py START END [START END ...]
import json,sys,glob,statistics as st
W=[(int(a)*1000,int(b)*1000) for a,b in zip(sys.argv[1::2],sys.argv[2::2])]
for b in ('spy-master','shock-trooper','quarter-master','foot-soldier','field-marshal'):
    out=[{} for _ in W]; lost=[0 for _ in W]; mp={}
    for f in sorted(glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-*.jsonl'))[-2:]:
        for l in open(f,errors='ignore'):
            if '"t":"hello"' in l: d=json.loads(l); mp[d['match']]=d['map'][:3]
            elif '"t":"tick"' in l and '"why":"pv' in l or '"t":"match"' in l:
                d=json.loads(l)
                for i,(x,y) in enumerate(W):
                    if x<=d['ts']<=y:
                        if d['t']=='match': lost[i]+=d['charge_ms']['lost_turns']
                        else: out[i].setdefault(mp.get(d['match'],'?'),[]).append((d['fresh'] or 0,d['us']/1000))
    for i,o in enumerate(out):
        al=[x for v in o.values() for x in v]
        if al: print(b,i,'moves',len(al),'lines',{m:(len(v),round(st.mean(x[0] for x in v)/1000)) for m,v in sorted(o.items())},'over 500 ms',sum(x[1]>500 for x in al),'max',round(max(x[1] for x in al)),'lost',lost[i])
