import json,statistics as st,collections
T='/private/tmp/claude-501/s/780094771699/scratchpad/pillars-time/'
tm={}
for l in open(T+'times.log'):
    p=l.split(); tm.setdefault((p[2],p[4]),{})[p[1]]=int(p[0])
import glob
rows=[]
for f in sorted(glob.glob(T+'logs/duel-a-*.jsonl')): rows+= [json.loads(l) for l in open(f)]
for (n,s),w in tm.items():
    a,b=w['start']*1000,w.get('end',9e12)*1000
    R=[r for r in rows if a<=r.get('ts',0)<=b]; G={}
    m=None; mp={}
    for r in R:
        if r['t']=='hello': mp[r['match']]=r['map']
    for r in R:
        if r['t']=='tick' and str(r.get('why','')).startswith('pv'): G.setdefault((mp[r['match']],'seen' if r['enemy_seen'] else 'hidden'),[]).append(r)
    print('==',n,s)
    for k,v in sorted(G.items()):
        so=[r['solver'] for r in v if 'solver' in r]
        print(k,'moves',len(v),'lines',round(st.mean([r['fresh'] or 0 for r in v])), 'solver on',len(so),'ticks0',sum(1 for x in so if not x.get('ticks')),'by ticks',dict(sorted(collections.Counter(x.get('ticks') for x in so).items(),key=str)),'changed',sum(1 for x in so if x.get('changed')))
    for r in R:
        if r['t']=='match': print(r['map'],r['result'],'ticks',r['final_tick'],'think',{k:v//1000 for k,v in r['think_us'].items()},'lost',r['charge_ms'],'fresh',round(r['fresh_avg']))
    tk=[r for r in R if r['t']=='tick']
    if tk: print([k for k in tk[5].keys()])
mem=[(l.split()[0],l.split()[1],float(l.split()[3])*(1024 if l.split()[4]=='GB' else 1)) for l in open(T+'mem.log') if len(l.split())==5]
for p in dict.fromkeys(m[1] for m in mem): v=[m[2] for m in mem if m[1]==p]; print('pid',p,'mem max',max(v),'last',v[-1])
