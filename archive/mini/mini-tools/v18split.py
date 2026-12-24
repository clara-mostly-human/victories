# v18's lines a move before and after spy-master v14 came on beside it (07:44Z), by the hello's time
import json,glob,collections,statistics as st,datetime as D
cut=int(D.datetime(2026,12,23,7,44,tzinfo=D.timezone.utc).timestamp()*1000)
T=collections.defaultdict(list);G=collections.defaultdict(set);mp={};ts={}
for f in sorted(glob.glob('/Volumes/Projects/victris/logs/shock-trooper/shock-trooper-202*.jsonl'))[-2:]:
    for l in open(f):
        if '"v18"' not in l: continue
        d=json.loads(l)
        if d['t']=='hello': mp[d['match']]=d['map'][:7]; ts[d['match']]=d['ts']
        if d['t']=='tick' and str(d.get('why','')).startswith('pv') and d['match'] in mp:
            m=d['match']; k=(mp[m],'seen' if d['enemy_seen'] else 'hidden','after' if ts[m]>=cut else 'before'); T[k].append((d.get('fresh') or 0,d.get('reused') or 0)); G[k].add(m)
for k,x in sorted(T.items()): print(k,len(G[k]),'games',len(x),'moves',round(st.mean(a for a,_ in x)/1000),'carried',round(st.mean(b for _,b in x)/1000))
