# does what a move gives up (exact, 4 ticks) show in real hp 3 to 30 ticks later? least squares, errors by games
import sys,io,contextlib
with contextlib.redirect_stdout(io.StringIO()): from steps import *
import numpy as np
by=collections.defaultdict(list)
for g,t in T: by[g].append(t)
HP={}
for g,ts in by.items():
    e=E[g]; end=e['end']; d=[0]*(end+45); cur=0; hs=collections.defaultdict(int)
    for h in H[g]: hs[h['hit']]+=(1 if h['on']==2 else -1)*h['hp']
    for t in range(end+45):
        v=T.get((g,t))
        if v: cur=v['f'][0][2]-v['f'][1][2]
        elif t>end: cur=e['hp'][0]-e['hp'][1]
        d[t]=cur; cur+=hs.get(t,0)
    HP[g]=d
HZ=(3,5,10,20,30)
def fit(R,name):
    if len(R)<100: return
    g=np.array([r[0] for r in R]); X=np.array([[1,r[1],r[2]] for r in R],float); Y=np.array([r[3] for r in R],float)
    A=np.linalg.inv(X.T@X); B=A@(X.T@Y); res=Y-X@B; u,inv=np.unique(g,return_inverse=True); o=[]
    for j in range(len(HZ)):
        S=np.zeros((len(u),3)); np.add.at(S,inv,X*res[:,j:j+1]); V=A@(S.T@S)@A; o.append((B[1,j],1.96*V[1,1]**.5,B[2,j],1.96*V[2,2]**.5))
    print('  %-34s %6d'%(name,len(R)),'| worth:',' '.join('%d:%.2f±%.2f'%(h,a,b) for h,(a,b,_,_) in zip(HZ,o)),'| given up:',' '.join('%d:%.2f±%.2f'%(h,c,d) for h,(_,_,c,d) in zip(HZ,o)))
G={g:i for i,g in enumerate(E)}
for who in (1,0):
    R=collections.defaultdict(list)
    for (g,t),v in T.items():
        if not v['saw']: continue
        s=sb(E[g]); seat=s if who==0 else 1-s
        if v['f'][seat][3]: continue
        p=price(g,t,seat)
        if p is None: continue
        q=1 if seat==0 else -1; y=[q*(HP[g][t+h]-HP[g][t]) for h in HZ]; shot=any(x[0]==1-seat for x in v['air']) or any(x[0]==1-seat for x in v['ice'])
        r=(G[g],p[1],p[0],y); R['all'].append(r); R['air clear' if not shot else 'their shot or frost up'].append(r)
        u=v['u'][seat][0]; R['dash ready' if v['f'][seat][6]==0 else 'dash cooling'].append(r)
        if p[1]>=11.9: R['in a 12+ setup of its own'].append(r)
        if v['f'][seat][6]==0 and v['f'][seat][8]==0: R['dash and push ready'].append(r)
    print(['SONGBIRD','WE'][who],'(real hp gained per hp of exact worth, and per hp given up)')
    for k in R: fit(R[k],k)
