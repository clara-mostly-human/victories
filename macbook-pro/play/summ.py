import re,sys,collections,statistics as st
d=collections.defaultdict(list)
for l in open('mended.txt'):
    m=re.match(r'(\S+) (\S+) GAME (\d+) (\S+) (-?\d+) ticks (\d+) lines (\d+) (\d+)',l)
    if m: d[m[1],m[2]].append((int(m[3]),float(m[4]),int(m[5]),int(m[7]),int(m[8])))
for k,g in sorted(d.items()):
    print(*k,'won %g of %d, hp %+d (%s), lines %.2f v %.2f M'%(sum(x[1] for x in g),len(g),sum(x[2] for x in g),' '.join('%d%s:%+d'%(x[0]//2,'ab'[x[0]%2],x[2]) for x in g),st.mean(x[3] for x in g)/1e6,st.mean(x[4] for x in g)/1e6))
for w in sorted({k[0] for k in d}):
    g=[x for k,v in d.items() if k[0]==w for x in v]; h=[x[2] for x in g]
    print(w,'in all: won %g of %d, hp %+.1f a game +- %.1f'%(sum(x[1] for x in g),len(g),st.mean(h),st.stdev(h)/len(h)**.5 if len(h)>1 else 99))
