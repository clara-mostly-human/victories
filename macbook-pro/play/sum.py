# sum.py OUT: points of A by map, by pairs of games
import sys,collections
d=collections.defaultdict(dict); L=collections.defaultdict(list)
for l in open(sys.argv[1]):
    w=l.split(); d[w[0],int(w[2])//2][int(w[2])%2]=float(w[3]); L[w[0]].append((float(w[8]),float(w[9]),float(w[11]),float(w[12]),float(w[6])))
def say(name,v):
    n=len(v)
    if not n: return
    m=sum(v)/n; s=(sum((x-m)**2 for x in v)/max(n-1,1))**.5
    print(f'{name}: {n} pairs, A scored {100*m:.1f}% +- {196*s/n**.5:.1f}')
al=[]
for m in sorted(L):
    v=[(p[0]+p[1])/2 for (mm,k),p in d.items() if mm==m and len(p)==2]; al+=v; say(m,v); q=L[m]
    print('   lines a move %.0f and %.0f, latest move %.1f and %.1f ms, %.0f ticks'%(sum(x[0] for x in q)/len(q),sum(x[1] for x in q)/len(q),max(x[2] for x in q),max(x[3] for x in q),sum(x[4] for x in q)/len(q)))
say('all',al)
