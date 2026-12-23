import sys
from steps import *
n=len(E)
def ms(d,n=n):
    m=sum(d.values())/n; v=[d.get(g,0)-m for g in E]; return m,1.96*sum(x*x for x in v)**.5/n
for who in (0,1):
    A=collections.defaultdict(lambda:collections.defaultdict(float)); C=collections.Counter(); alt=collections.Counter(); hp=[0,0,0]
    seen=collections.Counter(); pr=collections.Counter()
    for (g,t),v in T.items():
        if not v['saw']: continue
        s=sb(E[g]); seat=s if who==0 else 1-s; f=v['f'][seat]
        if f[3]: continue
        shot=any(p[0]==1-seat for p in v['air']) or any(p[0]==1-seat for p in v['ice'])
        u=v['u'][seat][0]; k=('air clear' if not shot else 'their shot or frost up','dash cooling' if f[6] else 'dash ready','cannot step' if f[5] else 'step' if 1<=u<=8 else 'dash' if u else 'stood')
        seen[k]+=1; p=price(g,t,seat)
        if p is None: continue
        pr[k]+=1; A[k][g]+=p[0]; C[k]+=p[0]>=5
        if k==('air clear','dash cooling','step') and p[0]>=5:
            L=p[2]; st=L[0]; so=[x[1] for x in L[1:9] if x and len(x)>1]
            a=[ 'stand' if st and len(st)>1 and st[1]<1 else None,'other step' if any(x<1 for x in so) else None]
            alt['both' if all(a) else a[0] or a[1] or 'neither']+=1
            w=sum(h['hp'] for h in H[g] if h['by']-1==1-seat and t<=h['at']<=t+3); hp[0]+=w; hp[1]+=1; hp[2]+=sum(h['hp'] for h in H[g] if h['by']-1==seat and t<=h['at']<=t+3)
    print(['SONGBIRD','WE'][who])
    tot=collections.defaultdict(float)
    for k in sorted(seen):
        sc=seen[k]/max(1,pr[k]); d={g:x*sc for g,x in A[k].items()}; 
        for g,x in d.items(): tot[(k[0],g)]+=x
        m,e=ms(d); print('   %-24s %-13s %-12s %5.1f a game (priced %2.0f%%) gave up %5.1f ±%.1f hp a game; 5+ %.2f times'%(k+(seen[k]/n,100/sc,m,e,C[k]*sc/n)))
    for a in ('air clear','their shot or frost up'): print('  total',a,'%.1f ±%.1f'%ms({g:x for (b,g),x in tot.items() if b==a}))
    print('   steps with dash cooling that cost 5+, better move there:',dict(alt),'; hp taken in the 4 ticks after %.1f, given %.1f'%(hp[0]/max(1,hp[1]),hp[2]/max(1,hp[1])))
