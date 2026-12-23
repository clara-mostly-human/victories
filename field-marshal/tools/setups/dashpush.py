import sys,io,contextlib,pickle
with contextlib.redirect_stdout(io.StringIO()): from missed import *
def hpd(g,t,seat):
    v=T.get((g,t))
    if v: return v['f'][seat][2]-v['f'][1-seat][2]
    e=E[g]
    if t>e['end']: return e['hp'][seat]-e['hp'][1-seat]
    s=t
    while s>0 and (g,s) not in T: s-=1
    v=T.get((g,s)); d=(v['f'][seat][2]-v['f'][1-seat][2]) if v else 0
    for h in H[g]:
        if s<=h['hit']<t: d+=(-1 if h['on']-1==seat else 1)*h['hp']
    return d
def ms(q):
    n=len(q); m=sum(x for _,x in q)/n; G=collections.defaultdict(float)
    for g,x in q: G[g]+=x-m
    return m,1.96*sum(v*v for v in G.values())**.5/n
for who in (1,0):
    R=collections.defaultdict(list)
    for g,ts in by.items():
        s=sb(E[g]); seat=s if who==0 else 1-s; free=-1
        for t in sorted(ts):
            if t<free or not T[(g,t)]['saw']: continue
            w=worth(T,g,t,seat)
            if w is None or w<11.9: continue
            free=t+3; v=T[(g,t)]; f=v['f']; m=pt.find(B,key(f[seat],f[1-seat],N),3)
            if not m: continue
            k=best(m); d=did(v['u'][seat]); R[(k,d==k)].append((g,w,[hpd(g,t+j,seat)-hpd(g,t,seat) for j in (3,5,10,20,30)]))
    print(['SONGBIRD','WE'][who])
    for k in ('dash push','step push','step shot','shot','nothing','step','dash shot'):
        for y in (True,False):
            q=R[(k,y)]
            if len(q)>=20: print('  %-10s %-10s %4d worth %4.1f | '%(k,'played' if y else 'not played',len(q),sum(x[1] for x in q)/len(q)),'  '.join('%d: %5.1f ±%.1f'%((j,)+ms([(x[0],x[2][i]) for x in q])) for i,j in enumerate((3,5,10,20,30))))
