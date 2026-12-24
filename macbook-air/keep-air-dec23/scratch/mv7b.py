# by distance after the step (within one turn, same attack): what the table says and what was played, against 7 tiles and more
import sys,json,collections,math
src=open('/private/tmp/claude-502/s/621602841417/scratchpad/mv4.py').read().split("for nme,sel in (")[0]
exec(src)
def solve(rows,n):
    A=[[0.0]*(n+2) for _ in range(n)]
    for g,x,ys in rows:
        for i in range(n):
            if x[i]:
                for j in range(n): A[i][j]+=x[i]*x[j]
                for z in (0,1): A[i][n+z]+=x[i]*ys[z]
    for i in range(n): A[i][i]+=1e-6
    for i in range(n):
        p=A[i][i]; A[i]=[a/p for a in A[i]]
        for q in range(n):
            if q!=i: z=A[q][i]; A[q]=[a-z*b for a,b in zip(A[q],A[i])]
    return [[A[i][n+z] for i in range(n)] for z in (0,1)]
def go(sel,k):
    rows=[]; cnt=[0]*8
    for t,row in zip(T,V):
        if not row or t['us']['power'] or t['them']['power'] or not sel(t) or ('layers' in t['then'] and k>2): continue
        four=[{(x,y,bool(c)):v for x,y,c,v in q} for q in (row if isinstance(row[0],list) and (not row[0] or isinstance(row[0][0],list)) else [row]*4)]
        if not four[0]: continue
        a=t['us']['at']; b=t['them']['at']; me=t['state']['fighters'][t['seat']]['id']; tk=t['state']['tick']
        e=[x for x in t['state']['areas'] if x['owner']!=me and x['explodes_tick']-tk<=2]
        g=collections.defaultdict(list)
        for w in t['ways']:
            if w['kind']!='way' or w['go'].startswith('dash') or w['net'][k] is None: continue
            d=(0,0) if w['go']=='stand' else D[w['go'].split()[1]]
            val=four[{None:0,'ranged':1,'repulsor':2,'frostburst':3}[w['attack']]]
            if (*d,False) not in val: continue
            p=(a[0]+d[0],a[1]+d[1]); dd=ch(p,b)
            f=[float(dd==i) for i in range(1,7)]+[float(w['go']=='stand'),float(any(ch(p,x['pos'])<=1 for x in e)),float(los(p,b))]
            g[json.dumps(w['attack'])].append((f,(val[(*d,False)],w['net'][k])))
            cnt[min(dd,7)]+=1
        for v in g.values():
            if len(v)<2: continue
            mx=[sum(f[i] for f,_ in v)/len(v) for i in range(9)]; my=[sum(y[z] for _,y in v)/len(v) for z in (0,1)]
            for f,y in v: rows.append((t['game'],[a-b for a,b in zip(f,mx)],[a-b for a,b in zip(y,my)]))
    r=solve(rows,9)
    # by games drawn again
    import random; random.seed(1); by=collections.defaultdict(list)
    for x in rows: by[x[0]].append(x)
    ks=list(by); bs=[]
    for _ in range(12): bs.append(solve([x for q in random.choices(ks,k=len(ks)) for x in by[q]],9)[1])
    sd=[math.sqrt(sum((b[i]-r[1][i])**2 for b in bs)/12) for i in range(9)]
    for i,nm in enumerate(['1 tile','2','3','4','5','6','standing','their frost bursts there','sees them']): print(f'   {nm:26s} table {r[0][i]:+6.2f}   really {r[1][i]:+6.2f} (+-{sd[i]:.2f})  {cnt[i+1] if i<6 else ""}')
for nme,sel in (('our dash ready',lambda t:t['us']['dash']==0),('ours gone, 1-6',lambda t:0<t['us']['dash']<7),('ours gone, 7+',lambda t:t['us']['dash']>6)):
    print(nme,'12 ticks'); go(sel,2)
