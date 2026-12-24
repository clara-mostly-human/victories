import sys,json,collections,math
S='/private/tmp/claude-502/s/621602841417/scratchpad/mt/'
T=[json.loads(l) for l in open(S+'turns.jsonl')]
W=json.load(open('/Users/me/Projects/victris/movement/field-marshal/crates/engine/data/columns-21.json'))['tiles']
D={'N':(0,-1),'S':(0,1),'E':(1,0),'W':(-1,0),'NE':(1,-1),'NW':(-1,-1),'SE':(1,1),'SW':(-1,1)}
op=lambda p:0<=p[0]<21 and 0<=p[1]<21 and W[p[1]][p[0]]=='.'
ch=lambda a,b:max(abs(a[0]-b[0]),abs(a[1]-b[1]))
def los(a,b):
    n=max(1,4*ch(a,b))
    for i in range(1,n):
        x=a[0]+(b[0]-a[0])*i/n; y=a[1]+(b[1]-a[1])*i/n
        if not op((int(math.floor(x+.5)),int(math.floor(y+.5)))): return 0
    return 1
dist=lambda t:ch(t["us"]["at"],t["them"]["at"])
name=sys.argv[1]; V=[json.loads(l) for l in open(S+name+'.txt')]
half=sys.argv[2] if len(sys.argv)>2 else None
def feats(t,g,row):
    d=(0,0) if g=='stand' else D[g.split()[1]]
    a=t['us']['at']; b=t['them']['at']; p=(a[0]+d[0],a[1]+d[1]); st=t['state']
    val={(x,y,bool(c)):v for x,y,c,v in row}
    if (*d,False) not in val: return None
    f={}
    f['table']=val[(*d,False)]
    f['stand']=float(g=='stand')
    f['diag']=float(d[0]!=0 and d[1]!=0)
    m=t['us']; them=t['them']; tk=st['tick']
    e=[x for x in st['areas'] if x['owner']!=st['fighters'][t['seat']]['id']]; o=[x for x in st['areas'] if x['owner']==st['fighters'][t['seat']]['id']]
    f['in their frost, bursts in 1-2']=float(any(ch(p,x['pos'])<=1 and x['explodes_tick']-tk<=2 for x in e))
    f['in their frost, 3 or more']=float(any(ch(p,x['pos'])<=1 and x['explodes_tick']-tk>2 for x in e))
    f['next to their frost']=float(any(ch(p,x['pos'])==2 for x in e))
    dd=ch(p,b)
    for k in (1,2,3,4,5,6): f[f'distance {k}']=float(dd==k)
    f['sees them']=float(los(p,b))
    f['open ways']=sum(op((p[0]+x,p[1]+y)) for x,y in D.values())
    s=(p[0]-b[0],p[1]-b[1]); sg=lambda x:(x>0)-(x<0)
    q=(sg(s[0]),sg(s[1])); wall=any(not op((p[0]+q[0]*k,p[1]+q[1]*k)) for k in (1,2,3))
    f['wall behind us, near, their push ready']=float(dd<=2 and wall and them['attacks'][2] <=2) if len(them['attacks'])>2 else 0
    u=(-q[0],-q[1]); wt=any(not op((b[0]+u[0]*k,b[1]+u[1]*k)) for k in (1,2,3))
    f['wall behind them, near, our push ready']=float(dd<=2 and wt and m['attacks'][2]<=2)
    f['in a straight line']=float(s[0]==0 or s[1]==0 or abs(s[0])==abs(s[1]))
    hp=[x for x in st['pickups'] if x['kind']=='health' and x['available']]
    f['nearer to health x missing/32']=-min([ch(p,x['pos']) for x in hp],default=0)*min(1,(130-m['hp'])/32)
    pw=[x for x in st['pickups'] if x['kind']=='power' and (x['available'] or x['respawn_tick']-tk<=12)]
    f['nearer to a power-up']=-float(min([ch(p,x['pos']) for x in pw],default=0))
    c=(10,10); f['nearer to the middle']=-float(ch(p,c))
    return f
def go(sel,k):
    rows=[]
    for t,row in zip(T,V):
        if half and t['half']!=half or not row or t['us']['power'] or t['them']['power'] or not sel(t): continue
        if 'layers' in t['then'] and k>2: continue
        g=collections.defaultdict(list)
        for w in t['ways']:
            if w['kind']!='way' or w['go'].startswith('dash') or w['net'][k] is None: continue
            f=feats(t,w['go'],row)
            if f: g[json.dumps(w['attack'])].append((f,w['net'][k]))
        for v in g.values():
            if len(v)<2: continue
            ns=list(v[0][0]); mx={n:sum(f[n] for f,_ in v)/len(v) for n in ns}; my=sum(y for _,y in v)/len(v)
            for f,y in v: rows.append((t['game'],[f[n]-mx[n] for n in ns],y-my))
    n=len(ns); A=[[0.0]*(2*n+1) for _ in range(n)]
    for _,x,y in rows:
        for i in range(n):
            if x[i]:
                r=A[i]; xi=x[i]
                for j in range(n): r[j]+=xi*x[j]
                r[2*n]+=xi*y
    for i in range(n): A[i][i]+=1e-3; A[i][n+i]=1.0
    for i in range(n):
        p=A[i][i]; A[i]=[a/p for a in A[i]]
        for q in range(n):
            if q!=i and A[q][i]: z=A[q][i]; A[q]=[a-z*b for a,b in zip(A[q],A[i])]
    b=[A[i][2*n] for i in range(n)]
    sc=collections.defaultdict(lambda:[0.0]*n); sse=0; sst=0
    for g,x,y in rows:
        e=y-sum(p*q for p,q in zip(b,x)); sse+=e*e; sst+=y*y; s=sc[g]
        for i in range(n): s[i]+=e*x[i]
    out=[]
    for i in range(n):
        v=sum(sum(A[i][n+j]*s[j] for j in range(n))**2 for s in sc.values()); out.append((ns[i],b[i],math.sqrt(v)))
    print(f'{len(rows)} moves; explains {1-sse/sst:.3f} of the variance')
    for a,x,e in out: print(f'   {a:42s} {x:+6.2f} (+-{e:.2f}){"  *" if abs(x)>2.5*e else ""}')
for nme,sel in (('our dash ready',lambda t:t['us']['dash']==0),('our dash gone',lambda t:t['us']['dash']>0)):
    for k in (2,3): print(nme,(12,24)[k-2],'ticks'); go(sel,k)
