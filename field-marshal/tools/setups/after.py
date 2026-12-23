# what is left 3, 10 and 20 ticks after a setup of 12 hp or more was cashed in, by side, by what was spent, by standing
import sys
from prog import *
import random,pickle
T,H,E=load(); by=collections.defaultdict(list)
for (g,t) in T: by[g].append(t)
WN={1:'shot',2:'push',3:'frost'}
HP={}
def hpdiff(g,t,seat):
    # hp of both before turn t, from the hits (the ticks file only holds ticks within 9 tiles)
    v=T.get((g,t))
    if v: return v['f'][seat][2]-v['f'][1-seat][2]
    e=E[g]
    if t>e['end']: return e['hp'][seat]-e['hp'][1-seat]
    # nearest tick before that is held, then the hits since
    s=t
    while s>0 and (g,s) not in T: s-=1
    v=T.get((g,s)); d=(v['f'][seat][2]-v['f'][1-seat][2]) if v else 0
    for h in H[g]:
        if s<=h['hit']<t: d+=(-1 if h['on']-1==seat else 1)*h['hp']
    return d
R=[]
for g,ts in by.items():
    s=sb(E[g])
    for seat in (0,1):
        free=-1
        for t in sorted(ts):
            if t<free or not T[(g,t)]['saw']: continue
            w=worth(T,g,t,seat)
            if w is None or w<11.9: continue
            free=t+3
            sp=set()
            for i in range(3):
                v=T.get((g,t+i))
                if v:
                    u=v['u'][seat]
                    if u[1]: sp.add(WN[u[1]])
                    if u[0]>=9: sp.add('dash')
            d0=hpdiff(g,t,seat); d=[hpdiff(g,t+k,seat)-d0 for k in (3,5,10,20)]
            net=sum(h['hp']*(1 if h['by']-1==seat else -1) for h in H[g] if h['by'] and t<=h['at']<=t+2)
            f=T[(g,t)]['f']
            R.append((g,0 if seat==s else 1,t,w,net,'+'.join(x for x in ('dash','shot','push','frost') if x in sp) or 'nothing',d0,d,f[1-seat][3]>0,E[g]['end']-t))
pickle.dump(R,open('after.pkl','wb'))
def show(name,q,who):
    if len(q)<25: return
    G=collections.defaultdict(list)
    for r in q: G[r[0]].append(r[7])
    gs=list(G); n=len(q); m=[sum(r[7][k] for r in q)/n for k in range(4)]
    # error by games
    se=[]
    for k in range(4):
        z=[sum(x[k]-m[k] for x in G[a]) for a in gs]; se.append(1.96*(sum(v*v for v in z))**.5/n)
    print('  %-32s %5d  worth %4.1f | after 3: %5.1f  5: %5.1f  10: %5.1f ±%.1f  20: %5.1f ±%.1f'%(name,n,sum(r[3] for r in q)/n,m[0],m[1],m[2],se[2],m[3],se[3]))
for who in (0,1):
    A=[r for r in R if r[1]==who]; print(['SONGBIRD over us','WE over songbird'][who],len(A))
    show('all',A,who); show('cashed (net > 0)',[r for r in A if r[4]>0],who); show('not cashed',[r for r in A if r[4]<=0],who)
    C=[r for r in A if r[4]>0]
    c=collections.Counter(r[5] for r in C)
    for k,_ in c.most_common(9): show('cashed, spent '+k,[r for r in C if r[5]==k],who)
    for k,f in (('ahead (more than 10 hp)',lambda d:d>10),('level',lambda d:-10<=d<=10),('behind',lambda d:d<-10)): show('cashed when '+k,[r for r in C if f(r[6])],who)
# what the same side gets over any 20 ticks in sight
for who in (0,1):
    d=[[],[]]
    for g,ts in by.items():
        s=sb(E[g]); seat=s if who==0 else 1-s
        for t in ts:
            if t%7 or not T[(g,t)]['saw']: continue
            d0=hpdiff(g,t,seat); d[0].append(hpdiff(g,t+10,seat)-d0); d[1].append(hpdiff(g,t+20,seat)-d0)
    print(['songbird','we'][who],'any tick in sight: after 10 %.1f, after 20 %.1f'%(sum(d[0])/len(d[0]),sum(d[1])/len(d[1])),len(d[0]))
