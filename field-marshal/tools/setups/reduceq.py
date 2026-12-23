#!/usr/bin/env python3
# setups out of winning positions: relax what does not matter for as long as the gain holds.
# IN: one placement a line {"pl":[y,x,y,x],"L":[[weight, me, them, worth], ..]}; OUT: one setup a line.
# me = [0, blocked, step, dash, gun, push, frost, power]: the most ticks we may still wait (power: the least we need);
# (blocked: ticks in which it can do nothing, stunned or just dashed); them the same: the least they must still wait (power: the most they may have). 8 = more than the ticks solved.
import json,subprocess,os,sys
N,IN,OUT,HR,SOLVER,TMP=int(sys.argv[1]),*sys.argv[2:7]
TH=float(sys.argv[7]) if len(sys.argv)>7 else 5.0
THREADS=sys.argv[8] if len(sys.argv)>8 else '1'
SLACK=float(sys.argv[9]) if len(sys.argv)>9 else 1.5; ANY=8; EPS=0.01
os.makedirs(TMP,exist_ok=True)
stat={'solves':0,'known':0,'rounds':0}
def solve(fs):
    stat['solves']+=len(fs); stat['rounds']+=1; p=f'{TMP}/r{os.getpid()}'
    keys='\n'.join(json.dumps({'id':str(i),'f':f}) for i,f in enumerate(fs))+'\n'
    open(p+'.sit','w').write(subprocess.run([HR,'--clean','--map',os.environ.get('MAP','columns-21')],input=keys,capture_output=True,text=True,check=True).stdout)
    if os.path.exists(p+'.out'): os.remove(p+'.out')
    subprocess.run([SOLVER,'--situations',p+'.sit','--max',str(N),'--bound','1','--no-shots','1','--out',p+'.out','--threads',THREADS,'--budget','60','--pairs','0','--one-bits','18','--near-bits','18','--entries','600000'],capture_output=True)
    r=[None]*len(fs)
    for l in open(p+'.out'):
        v=json.loads(l); x=[x for x in v['rows'] if 'worth' in x and x['d']==N]
        if x: r[int(v['g'])]=(x[0]['worth'],x[0]['ours'],x[0]['theirs'])
    return r
def short(x,y,q):
    return [x,y,100,2 if q[1] else 0,q[1]-1 if q[1] else 0]+list(q[2:])
def no_harder(a,b):
    """is a = (me, them) at least as good for us as b?"""
    (me,th),(m2,t2)=a,b
    return me[1]<=m2[1] and th[1]>=t2[1] and all(me[i]<=m2[i] and th[i]>=t2[i] for i in range(2,7)) and me[7]>=m2[7] and th[7]<=t2[7]
def place(v):
    """asks positions of one placement (yields (me, them)), and returns its setups"""
    L=[x+[None] for x in v['L']]; pl=v['pl']; known=[((x[1],x[2]),x[3]) for x in L]; out=[]; cache={}
    L=[x for x in L if x[3]>=TH-1e-6]
    def ask(me,th,lim):
        q=(tuple(me),tuple(th))
        if q in cache: return cache[q] is not None and cache[q][0]>=lim-EPS
        for p,w in known:
            if w>=lim-EPS and no_harder(q,p): stat['known']+=1; return True
            if w<lim-EPS and no_harder(p,q): stat['known']+=1; return False
        r=yield (me,th); cache[q]=r
        if r: known.append((q,r[0]))
        return r is not None and r[0]>=lim-EPS
    def eased(me,th,j,v):
        me,th=list(me),list(th)
        if j[0]=='m': me[j[1]]=v
        else:
            th[j[1]]=v
        return me,th
    full=lambda j:(0 if j[1]==7 else ANY) if j[0]=='m' else (60 if j[1]==7 else 0)
    while True:
        un=[x for x in L if x[4] is None]
        if not un or len(out)>=60: break
        x=max(un,key=lambda x:x[0]); me,th,w=list(x[1]),list(x[2]),x[3]; lim=max(TH,w-SLACK); need=[]
        def group(js):
            nonlocal me,th
            js=[j for j in js if (me if j[0]=='m' else th)[j[1]]!=full(j)]
            if not js: return
            m,t=me,th
            for j in js: m,t=eased(m,t,j,full(j))
            if (yield from ask(m,t,lim)): me,th=m,t; return
            if len(js)==1: need.append(js[0]); return
            h=len(js)//2
            yield from group(js[:h]); yield from group(js[h:])
        for js in ([('t',6),('m',6),('t',5),('m',3),('m',5)],[('t',7)],[('t',4)],[('t',3)],[('m',7)],[('t',2)],[('m',2)],[('m',4)],[('t',1)]):
            yield from group(js)
        for j in need:
            if j[1]==7: continue
            c=(me if j[0]=='m' else th)[j[1]]
            for v2 in (range(N-1,c,-1) if j[0]=='m' else range(1,min(c,N))):
                m,t=eased(me,th,j,v2)
                if (yield from ask(m,t,lim)): me,th=m,t; break
        q=(tuple(me),tuple(th))
        if q not in cache or cache[q] is None:
            r=yield (me,th); cache[q]=r
        r=cache[q]
        if r is None: x[4]=-1; continue
        out.append({'pl':pl,'me':me,'th':th,'w':r[0],'from':w,'ours':r[1],'theirs':r[2]}); k=len(out)-1
        for z in L:
            if z[4] is None and no_harder((z[1],z[2]),(me,th)): z[4]=k
        if x[4] is None: x[4]=-1
    return out
P=[json.loads(l)['pl'] for l in open(IN)]; gens=[place(json.loads(l)) for l in open(IN)]; res=[]; ans=[None]*len(gens); live=list(range(len(gens))); first=True
while live:
    nxt=[]
    for i in live:
        try: q=next(gens[i]) if first else gens[i].send(ans[i])
        except StopIteration as e: res+=e.value; continue
        nxt.append((i,q))
    first=False; live=[i for i,_ in nxt]
    if not live: break
    fs=[[short(P[i][1],P[i][0],q[0]),short(P[i][3],P[i][2],q[1])] for i,q in nxt]
    for (i,_),r in zip(nxt,solve(fs)): ans[i]=r
with open(OUT+'.part','w') as o:
    for b in res: o.write(json.dumps(b)+'\n')
    o.write(json.dumps({'stat':stat,'placements':len(gens)})+'\n')
os.replace(OUT+'.part',OUT)
