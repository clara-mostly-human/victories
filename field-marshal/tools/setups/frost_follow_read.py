# where the hp of a straight frost goes, turn by turn: exact worth before a turn less (hp it brought + exact worth after it). positive = the thrower's side gave it away (net of the other's mistakes)
import json,glob,collections
M={m['g']:m for m in json.load(open('fr/ice.meta'))}; V={}
for p in glob.glob('fr/ice?.out')+glob.glob('fr/ice6[ab].out')+glob.glob('res/a--00setfr5c-*'):
    for l in open(p):
        v=json.loads(l); d=M[v['g']]['d'] if v['g'] in M else None; r=[x['worth'] for x in v['rows'] if x.get('d')==d and x.get('worth') is not None]
        if r: V[v['g']]=r[0]
T={}; Q={g.split('.')[0] for g in M}
for l in open('ticks.jsonl'):
    v=json.loads(l)
    if 'f' in v and v['g'] in Q: T[v['g'],v['t']]=[f[2] for f in v['f']]
D=collections.defaultdict(lambda: collections.defaultdict(list)); 
for g,m in M.items():
    if m['i']: continue
    q,t,s=g.split('.')[:3]; t=int(t); s=int(s); who=m['who']
    val=[V.get(f'{q}.{t}.{s}.{i}') for i in range(6)]; hp=[T.get((q,t+i)) for i in range(9)]
    if None in hp: continue
    gain=[(hp[i+1][s]-hp[i][s])-(hp[i+1][1-s]-hp[i][1-s]) for i in range(8)]
    D[who]['real after 7'].append(sum(gain[:7]))
    for i in range(6):
        if val[i] is not None: D[who][f'{i} worth'].append(val[i])
        if i<5 and val[i] is not None and val[i+1] is not None: D[who][f'{i} lost'].append(val[i]-gain[i]-val[i+1])
    if val[1] is not None: D[who]['all after the throw'].append(val[1]+gain[0]-sum(gain[:7]))
for who,d in D.items(): print(who,'| '.join(f"{k} {sum(x)/len(x):+.1f} ({len(x)})" for k,x in sorted(d.items())))
