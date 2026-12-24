# dashes against steps of the same turn: how many hp more they are worth, really and by the table
import sys,importlib.util,json,collections,math
sp=importlib.util.spec_from_file_location('mv','/private/tmp/claude-502/s/621602841417/scratchpad/mv.py')
mv=importlib.util.module_from_spec(sp); sp.loader.exec_module(mv)
e=lambda t:t['tick']<433 and t['us']['dash']==0 and not t['us']['power'] and not t['them']['power']
fr=lambda t:t['them']['attacks'][0]
G=[]
for d,(lo,hi) in (('1-2',(1,2)),('3-4',(3,4)),('5-7',(5,7)),('8+',(8,30))):
    for f,(a,b) in (('ready',(0,0)),('1-4',(1,4)),('5+',(5,20))):
        G.append((f'{d} tiles, their frost {f}',lambda t,lo=lo,hi=hi,a=a,b=b:lo<=mv.dist(t)<=hi and a<=fr(t)<=b))
for n,s in G:
    line=''
    for x in mv.names:
        by=collections.defaultdict(list)
        for t,row in zip(mv.T,mv.V[x]):
            if not e(t) or not s(t) or not row: continue
            val=mv.vals(row); gr=collections.defaultdict(list)
            for w in t['ways']:
                if w['kind']!='way': continue
                g=mv.go(w['go']); v=val[mv.FI[w['attack']]].get(g)
                if v is None or w['net'][2] is None or w['net'][3] is None: continue
                gr[json.dumps(w['attack'])].append((g[2],v,w['net'][2],w['net'][3]))
            for v in gr.values():
                D=[q for q in v if q[0]]; Z=[q for q in v if not q[0]]
                if D and Z:
                    m=lambda k,f:f(q[k] for q in D)-f(q[k] for q in Z)
                    av=lambda k:sum(q[k] for q in D)/len(D)-sum(q[k] for q in Z)/len(Z)
                    by[t['game']].append((av(1),av(2),av(3)))
        a=[q for v in by.values() for q in v]
        if len(a)<20: continue
        M=[sum(q[k] for q in a)/len(a) for k in range(3)]
        E=[math.sqrt(sum(sum(q[k]-q[0]-(M[k]-M[0]) for q in v)**2 for v in by.values()))/len(a) for k in (1,2)]
        if not line: line=f'{n:32s} {len(a):5d} turns; dashes less steps really {M[1]:+.2f} (12 ticks) {M[2]:+.2f} (24)'
        line+=f'; {x} {M[0]:+.2f} (+-{E[0]:.2f}/{E[1]:.2f})'
    print(line)
