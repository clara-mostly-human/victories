import sys,io,contextlib
with contextlib.redirect_stdout(io.StringIO()): from after import *
# drift: change from tick t+5 to t+20 for any tick in sight, by standing; same for after a cashed setup
st=lambda d:'ahead' if d>10 else 'behind' if d<-10 else 'level'
def ms(q):  # q = [(g,x)]
    n=len(q); m=sum(x for _,x in q)/n; G=collections.defaultdict(float)
    for g,x in q: G[g]+=x-m
    return m,1.96*sum(v*v for v in G.values())**.5/n,n
for who in (0,1):
    D=collections.defaultdict(list)
    for g,ts in by.items():
        s=sb(E[g]); seat=s if who==0 else 1-s
        for t in ts:
            if t%3 or not T[(g,t)]['saw']: continue
            d0=hpdiff(g,t,seat); a=hpdiff(g,t+15,seat)-d0; D[st(d0)].append((g,a)); D['any'].append((g,a))
    print(['SONGBIRD','WE'][who],'change over any 15 ticks begun in sight:',{k:'%.1f ±%.1f (%d)'%ms(v) for k,v in D.items()})
    C=[r for r in R if r[1]==who and r[4]>0]
    def late(q): return [(r[0],r[7][3]-r[7][1]) for r in q]
    def line(n,q):
        if len(q)>=20: print('   %-40s after 5 %5.1f ±%.1f | from 5 to 20: %5.1f ±%.1f  (%d)'%((n,)+ms([(r[0],r[7][1]) for r in q])[:2]+ms(late(q))))
    for k in ('ahead','level','behind'): line('cashed '+k,[r for r in C if st(r[6])==k])
    P=lambda r:'push' in r[5]; Da=lambda r:'dash' in r[5]
    for n,f in (('no push, no dash',lambda r:not P(r) and not Da(r)),('dash, no push',lambda r:Da(r) and not P(r)),('push, no dash',lambda r:P(r) and not Da(r)),('dash and push',lambda r:P(r) and Da(r))):
        line(n,[r for r in C if f(r)])
        for k in ('ahead','level','behind'): line('     '+k,[r for r in C if f(r) and st(r[6])==k])
