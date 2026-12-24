# spy-master v14 beside shock-trooper v18: lines a move by map and by sight, and what the solver did, per game
import json,glob,collections,statistics as st
V='/Volumes/Projects/victris/logs/'
for b,v in (('spy-master','v14'),('shock-trooper','v18')):
    mp={};T=collections.defaultdict(list);S=collections.defaultdict(list)
    for f in sorted(glob.glob(V+f'{b}/{b}-202*.jsonl'))[-2:]:
        for l in open(f):
            if f'"{v}"' not in l: continue
            d=json.loads(l)
            if d['t']=='hello': mp[d['match']]=d['map']
            if d['t']=='tick' and str(d.get('why','')).startswith('pv') and d['match'] in mp:
                T[mp[d['match']],'seen' if d['enemy_seen'] else 'hidden'].append((d.get('fresh') or 0,d.get('reused') or 0,d['us']/1000))
                if 'solver' in d: S[d['match']].append((d['tick'],d['solver'],d['us']/1000))
    print(b,v,{f'{m[:7]} {s}':(len(x),round(st.mean(q[0] for q in x)/1000),'carried',round(st.mean(q[1] for q in x)/1000),'over 470:',sum(q[2]>470 for q in x)) for (m,s),x in sorted(T.items())})
    for m,x in S.items(): print('  ',m,mp[m],'hidden turns solved on',len(x),'changed',[(t,s.get('worth')) for t,s,_ in x if s.get('changed')])
