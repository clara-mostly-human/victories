# live lines a move by map and sight, a version each
import json,sys,statistics as st,collections
for a in sys.argv[1:]:
    b,v=a.split(':'); G=collections.defaultdict(list); mp={}
    for l in open(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-12-23.jsonl'):
        if f'"{v}"' not in l: continue
        d=json.loads(l)
        if d['t']=='hello': mp[d['match']]=d['map']
        if d['t']=='tick' and str(d.get('why','')).startswith('pv') and d.get('match') in mp: G[mp[d['match']],'seen' if d['enemy_seen'] else 'hidden'].append((d['fresh'] or 0,d['us']))
    for k,x in sorted(G.items()): print(b,v,k,len(x),round(st.mean(y[0] for y in x)/1000),'thousand, longest',max(y[1] for y in x)//1000,'ms')
