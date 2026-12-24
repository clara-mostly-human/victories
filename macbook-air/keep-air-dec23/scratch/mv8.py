# within one turn: steps that end farther off less steps that end nearer, by the table and as played
import sys,json,collections,math
src=open('/private/tmp/claude-502/s/621602841417/scratchpad/mv4.py').read().split("for nme,sel in (")[0]
exec(src)
def st(sel,what,k=2):
    by=collections.defaultdict(lambda:[0,0,0])
    for t,row in zip(T,V):
        if not row or t['us']['power'] or t['them']['power'] or not sel(t) or ('layers' in t['then'] and k>2): continue
        val={(x,y,bool(c)):v for x,y,c,v in row}; a=t['us']['at']; b=t['them']['at']; now=ch(a,b)
        me=t['state']['fighters'][t['seat']]['id']; tk=t['state']['tick']; fr=[x for x in t['state']['areas'] if x['owner']!=me]
        g=collections.defaultdict(lambda:[[],[]])
        for w in t['ways']:
            if w['kind']!='way' or not w['go'].startswith('step') or w['net'][k] is None: continue
            d=D[w['go'].split()[1]]; p=(a[0]+d[0],a[1]+d[1])
            if (*d,False) not in val: continue
            if any(ch(p,x['pos'])<=1 for x in fr): continue
            i=what(a,b,p)
            if i is not None: g[json.dumps(w['attack'])][i].append((val[(*d,False)],w['net'][k]))
        for x,y in g.values():
            if x and y:
                r=by[t['game']]; r[0]+=1
                for i in (0,1): r[1+i]+=sum(z[i] for z in x)/len(x)-sum(z[i] for z in y)/len(y)
    n=sum(r[0] for r in by.values())
    if n<20: return '-'
    m=[sum(r[i] for r in by.values())/n for i in (1,2)]
    e=[math.sqrt(sum((r[i]-m[i-1]*r[0])**2 for r in by.values()))/n for i in (1,2)]
    return f'{n:4d}: table {m[0]:+.2f} really {m[1]:+.2f} (+-{e[1]:.2f})'
far=lambda a,b,p: 0 if ch(p,b)>ch(a,b) else 1 if ch(p,b)<ch(a,b) else None
hid=lambda a,b,p: 0 if not los(p,b) else 1
if __name__=='__main__':
  for nm,what in (('farther less nearer',far),('hidden less seen',hid)):
    print(nm)
    for o,(l,h) in {'ours ready':(0,0),'ours 1-6':(1,6),'ours 7+':(7,99)}.items():
      for q,(l2,h2) in {'theirs ready':(0,0),'theirs gone':(1,99)}.items():
        print(f'  {o}, {q}:',' | '.join(f'{lo}-{hi} '+st(lambda t:l<=t['us']['dash']<=h and l2<=t['them']['dash']<=h2 and lo<=dist(t)<=hi,what) for lo,hi in ((1,2),(3,4),(5,7))))
