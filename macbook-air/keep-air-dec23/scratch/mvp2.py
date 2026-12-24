# mvp.py A B..: the picks of A less those of each B, turn by turn, by the ring (24 and 12 ticks)
import sys,json,math,collections
sys.path.insert(0,'/private/tmp/claude-502/s/621602841417/scratchpad')
import importlib.util
sp=importlib.util.spec_from_file_location('mv','/private/tmp/claude-502/s/621602841417/scratchpad/mv.py')
mv=importlib.util.module_from_spec(sp); sp.loader.exec_module(mv)
def picks(name,k,lo,hi):
    out={}
    for i,(t,row) in enumerate(zip(mv.T,mv.V[name])):
        if not lo<=t['tick']<=hi or t['us']['power'] or t['them']['power'] or not row: continue
        val=mv.vals(row); gr=collections.defaultdict(list)
        for w in t['ways']:
            if w['kind']!='way': continue
            x=val[mv.FI[w['attack']]].get(mv.go(w['go']))
            if x is None or w['net'][k] is None: continue
            gr[json.dumps(w['attack'])].append((x,w['net'][k]))
        for a,v in gr.items():
            if len(v)>1: out[(i,a)]=(t['game'],max(v)[1])
    return out
A=mv.names[0]
for lo,hi in ((410,424),(425,432),(433,440),(441,450),(451,470),(471,485),(486,500),(501,600)):
    for B in mv.names[1:]:
        s=f'{lo}-{hi} {A} less {B}:'
        for k,tk in ((2,12),(3,24)):
            a,b=picks(A,k,lo,hi),picks(B,k,lo,hi); g=collections.defaultdict(list)
            for x in a:
                if x in b: g[a[x][0]].append(a[x][1]-b[x][1])
            n=sum(map(len,g.values())); m=sum(map(sum,g.values()))/n
            e=math.sqrt(sum(sum(x-m for x in v)**2 for v in g.values()))/n
            s+=f'  {tk} ticks {m:+.2f} (+-{e:.2f}), other pick {sum(x!=0 for v in g.values() for x in v)} of {n}'
        print(s)
