import sys; sys.path.insert(0,'/private/tmp/claude-502/s/621602841417/scratchpad'); sys.argv=['x','6e','8e']
from mv import *
calm=lambda t: not t['state']['areas'] and not t['state']['projectiles']
def st(name,sel,k,what):
    by=collections.defaultdict(lambda:[0,0,0])
    for t,row in zip(T,V[name]):
        if t['us']['power'] or t['them']['power'] or not row or not sel(t): continue
        val={(a,b,bool(c)):x for a,b,c,x in row}
        g=collections.defaultdict(lambda:[[],[]])
        for w in t['ways']:
            if w['kind']!='way' or w['net'][k] is None: continue
            kind=w['go'].split()[0]
            if kind not in what: continue
            x=val.get(go(w['go']))
            if x is not None: g[json.dumps(w['attack'])][kind==what[0]].append((x,w['net'][k]))
        for a,b in g.values():
            if a and b:
                r=by[t['game']]; r[0]+=1
                for i in (0,1): r[1+i]+=sum(x[i] for x in b)/len(b)-sum(x[i] for x in a)/len(a)
    n=sum(r[0] for r in by.values())
    if not n: return
    m=[sum(r[i] for r in by.values())/n for i in (1,2)]
    e=[math.sqrt(sum((r[i]-m[i-1]*r[0])**2 for r in by.values()))/n for i in (1,2)]
    print(f'   {name} {what[0]} less {what[1]}, {(1,6,12,24)[k]:2d} ticks: {n:5d} groups; table {m[0]:+.2f}, really {m[1]:+.2f} (+-{e[1]:.2f})')
for nme,sel in (('our dash ready',lambda t:t['us']['dash']==0),('our dash gone, 1-6',lambda t:0<t['us']['dash']<7),('our dash gone, 7+',lambda t:t['us']['dash']>6)):
  for q,(lo,hi) in {'1-2':(1,2),'3-4':(3,4),'5-6':(5,6),'7+':(7,30)}.items():
    print(nme,q)
    for what in (('stand','step'),('dash','step')):
        for k in (1,2,3): st('8e',lambda t:sel(t) and lo<=dist(t)<=hi,k,what)
