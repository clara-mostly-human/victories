# mvw.py A B..: picks of A less those of each B, from tick 380 on, by who is outside of the ring now (or of the next one)
import sys,json,math,collections,importlib.util
sp=importlib.util.spec_from_file_location('mv','/private/tmp/claude-502/s/621602841417/scratchpad/mv.py')
mv=importlib.util.module_from_spec(sp); sp.loader.exec_module(mv)
R=lambda t:10 if t<260 else 9 if t<320 else 7 if t<380 else 5 if t<440 else 3 if t<500 else 1
d=lambda u:max(abs(u['at'][0]-10),abs(u['at'][1]-10))
K={'all 380-433':lambda t:380<=t['tick']<434,'all 380+':lambda t:t['tick']>=380,'we outside now, 380+':lambda t:t['tick']>=380 and d(t['us'])>R(t['tick']),'we outside of the ring 12 ticks on, 380-433':lambda t:380<=t['tick']<434 and d(t['us'])>R(t['tick']+12),'we further out than they, 380+':lambda t:t['tick']>=380 and d(t['us'])>d(t['them'])}
def picks(name,k):
    out={}
    for i,(t,row) in enumerate(zip(mv.T,mv.V[name])):
        if t['tick']<380 or t['us']['power'] or t['them']['power'] or not row: continue
        val=mv.vals(row); gr=collections.defaultdict(list)
        for w in t['ways']:
            if w['kind']!='way': continue
            x=val[mv.FI[w['attack']]].get(mv.go(w['go']))
            if x is None or w['net'][k] is None: continue
            gr[json.dumps(w['attack'])].append((x,w['net'][k]))
        for a,v in gr.items():
            if len(v)>1: out[(i,a)]=(t['game'],max(v)[1])
    return out
P={(n,k):picks(n,k) for n in mv.names for k in (2,3)}; A=mv.names[0]
for kn,f in K.items():
    print(kn)
    for B in mv.names[1:]:
        s=f'   {A} less {B:6s}'
        for k,tk in ((2,12),(3,24)):
            a,b=P[A,k],P[B,k]; g=collections.defaultdict(list)
            for x in a:
                if x in b and f(mv.T[x[0]]): g[a[x][0]].append(a[x][1]-b[x][1])
            n=sum(map(len,g.values()))
            if not n: continue
            m=sum(map(sum,g.values()))/n; e=math.sqrt(sum(sum(x-m for x in v)**2 for v in g.values()))/n
            s+=f'  {tk} ticks {m:+.2f} (+-{e:.2f}), other hp {sum(x!=0 for v in g.values() for x in v)} of {n}'
        print(s)
