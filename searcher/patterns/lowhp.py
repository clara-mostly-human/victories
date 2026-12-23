# lowhp.py NAME..: from the first tick that both have at most LIM hp (and the last tick before): what the ladder's odds say of our winning there, and how often we did
import json,sys,glob,os,collections,numpy as np,lightgbm as lgb
m=lgb.Booster(model_file='key/pat/win4.txt')
def odds(u,v,t): p=m.predict(np.array([[u,v,t],[v,u,t]],dtype='f4')); return (p[0]+1-p[1])/2
A=collections.defaultdict(list)
for n in sys.argv[1:]:
    R=collections.defaultdict(dict)
    f=f'end/{n}/hits.out'
    for l in open(f):
        if l[0]!='{': continue
        j=json.loads(l)
        if 'k' in j: R[j['g']][j['tick']]=j
    for p in sorted(glob.glob(f'end/{n}/rep/*')):
        g=os.path.basename(p)[:-6]; r=R.get(g)
        if not r: continue
        L=open(p).read().strip().split('\n'); h=json.loads(L[0]); a=[b['name'] for b in h['bots']].index('A'); w=json.loads(L[-1]).get('winner'); y=1 if w==a+1 else 0 if w in(1,2) else .5
        ts=sorted(r)
        if n in('g','z0'): ts=[t for t in ts if t>=400]
        done=set()
        for t in ts:
            u,v=r[t]['side'][a]['hp'],r[t]['side'][1-a]['hp']
            for lim in (999,100,80,60,48,36,24,12):
                if max(u,v)<=lim and lim not in done: done.add(lim); A[n,lim].append((odds(u,v,t),y,u-v))
for n in sys.argv[1:]:
    print(n,' | '.join('both <=%d: %d games, odds %.0f%%, won %.0f%%'%(lim,len(x),100*np.mean([q[0] for q in x]),100*np.mean([q[1] for q in x])) for lim in (999,100,80,60,48,36,24,12) for x in [A[n,lim]] if x))
for lim in (999,100,80,60,48,36,24,12):
    x=np.array(sum((A[n,lim] for n in sys.argv[1:]),[])); 
    if len(x): print('all, both <= %d: %d games, the ladder gives us %.0f%%, we won %.0f%% (+-%.0f), lead %+.1f'%(lim,len(x),100*x[:,0].mean(),100*x[:,1].mean(),196*x[:,1].std()/len(x)**.5,x[:,2].mean()))
