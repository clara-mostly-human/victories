# mvc.py BASE A..: the picks of A less those of BASE, by the state of dash and frost (12 and 24 ticks), up to tick 432
import sys,json,math,collections,importlib.util
sp=importlib.util.spec_from_file_location('mv','/private/tmp/claude-502/s/621602841417/scratchpad/mv.py')
mv=importlib.util.module_from_spec(sp); sp.loader.exec_module(mv)
fr=lambda t:t['them']['attacks'][0]; ofr=lambda t:t['us']['attacks'][0]; od=lambda t:t['us']['dash']; td=lambda t:t['them']['dash']
K={'all':lambda t:1,'both dashes ready':lambda t:od(t)==0 and td(t)==0,'our dash 7+, their frost ready':lambda t:od(t)>6 and fr(t)==0,'our dash 7+, their frost 1-4':lambda t:od(t)>6 and 0<fr(t)<5,'our dash 7+, their frost 5+':lambda t:od(t)>6 and fr(t)>4,'our dash 1-6':lambda t:0<od(t)<7,'their dash 7+, our frost ready':lambda t:td(t)>6 and ofr(t)==0,'their dash 7+, our frost waits':lambda t:td(t)>6 and ofr(t)>0,'their dash 1-6':lambda t:0<td(t)<7}
def picks(name,k):
    out={}
    for i,(t,row) in enumerate(zip(mv.T,mv.V[name])):
        if t['tick']>432 or t['us']['power'] or t['them']['power'] or not row: continue
        val=mv.vals(row); gr=collections.defaultdict(list)
        for w in t['ways']:
            if w['kind']!='way': continue
            x=val[mv.FI[w['attack']]].get(mv.go(w['go']))
            if x is None or w['net'][k] is None: continue
            gr[json.dumps(w['attack'])].append((x,w['net'][k]))
        for a,v in gr.items():
            if len(v)>1: out[(i,a)]=(t['game'],max(v)[1])
    return out
P={(n,k):picks(n,k) for n in mv.names for k in (2,3)}
B=mv.names[0]
for kn,f in K.items():
    print(kn)
    for A in mv.names[1:]:
        s=f'   {A:12s}'
        for k,tk in ((2,12),(3,24)):
            a,b=P[A,k],P[B,k]; g=collections.defaultdict(list)
            for x in a:
                if x in b and f(mv.T[x[0]]): g[a[x][0]].append(a[x][1]-b[x][1])
            n=sum(map(len,g.values()))
            if not n: continue
            m=sum(map(sum,g.values()))/n; e=math.sqrt(sum(sum(x-m for x in v)**2 for v in g.values()))/n
            s+=f'  {tk} ticks {m:+.3f} (+-{e:.3f}), other hp {sum(x!=0 for v in g.values() for x in v)} of {n}'
        print(s)
