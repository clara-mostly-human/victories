"""kept.py FILE...: puts the GAME lines of several runs of examples/kept with the same settings together.
Margins (95%) from game to game."""
import sys,math
sets=None; games={}
for f in sys.argv[1:]:
    for l in open(f):
        if l.startswith('SETS '): 
            s=l.split()[1:]; assert sets in (None,s),f; sets=s
        if l.startswith('GAME '):
            p=l.split(); games[int(p[1])]=(int(p[2]),[[float(v) for v in x.split(',')] for x in p[3:]])
g=list(games.values()); N=sum(n for n,_ in g); c=len(g)
def mean(f):
    v=[(f(r),n) for n,r in g]; m=sum(a for a,_ in v)/N
    return m,1.96*math.sqrt(sum((a-m*n)**2 for a,n in v)*c/max(c-1,1))/N
print(f'{c} games, {N} decisions')
print(f"{'':>20} turn played: loss, against the first      drawn by visits: loss, against the first   deep's own  on it  long")
for k,s in enumerate(sets):
    a,b=mean(lambda r:r[k][0]),mean(lambda r:r[k][0]-r[0][0]); d,e=mean(lambda r:r[k][1]),mean(lambda r:r[k][1]-r[0][1])
    o,q,l=(mean(lambda r:r[k][i])[0] for i in (2,3,4))
    print(f'{s:>20} {a[0]:.5f}  {b[0]:+.5f} +-{b[1]:.5f}          {d[0]:.5f}  {e[0]:+.5f} +-{e[1]:.5f}        {100*o:.1f}%  {100*q:.1f}%  {l:.2f}')
