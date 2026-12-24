# fit of us a wave = always + a*new + b*left out + c*(stopped+met), each position (and tree) with its own level
import sys,collections
R=[l.split() for l in open(sys.argv[1]) if l.startswith('RUN ')]
R=[(r[1],int(r[2]),int(r[3]),float(r[4]),[float(x) for x in r[6:]],int(r[5])) for r in R]
def solve(A,b):
    n=len(b); M=[r[:]+[x] for r,x in zip(A,b)]
    for i in range(n):
        p=max(range(i,n),key=lambda r:abs(M[r][i])); M[i],M[p]=M[p],M[i]
        for r in range(n):
            if r!=i:
                f=M[r][i]/M[i][i]; M[r]=[x-f*y for x,y in zip(M[r],M[i])]
    return [M[i][n]/M[i][i] for i in range(n)]
def fit(S,cols):
    G=collections.defaultdict(list)
    for r in S: G[r[0]].append((cols(r[4]),r[3]))
    X,Y=[],[]
    for g in G.values():
        k=len(g[0][0]); mx=[sum(x[0][i] for x in g)/len(g) for i in range(k)]; my=sum(x[1] for x in g)/len(g)
        X+=[[v-m for v,m in zip(x[0],mx)] for x in g]; Y+=[x[1]-my for x in g]
    k=len(X[0]); c=solve([[sum(x[i]*x[j] for x in X)+(1e-3 if i==j else 0) for j in range(k)] for i in range(k)],[sum(x[i]*y for x,y in zip(X,Y)) for i in range(k)])
    e=sum((y-sum(a*b for a,b in zip(c,x)))**2 for x,y in zip(X,Y)); return c,1-e/sum(y*y for y in Y)
def show(name,S):
    c,r=fit(S,lambda v:[v[1],v[2],v[3]+v[4]]); base=sum(x[3]-sum(a*b for a,b in zip(c,[x[4][1],x[4][2],x[4][3]+x[4][4]])) for x in S)/len(S)
    print('%-28s %4d runs: always %4.0f us, a line with a result %.4f, one over the limit %.4f (%.0f%%), one stopped or met %.4f (%.0f%%); r2 %.3f'%(name,len(S),base,c[0],c[1],100*c[1]/c[0],c[2],100*c[2]/c[0],r))
show('all',R)
for k,n in ((0,'8192 left out'),):
    show('without no-limit ways',[r for r in R if r[1] not in (2,6)])
show('8192 ways only',[r for r in R if r[1] in (0,1,2,3,4)])
h=sorted({r[0] for r in R},key=int); show('positions, first half',[r for r in R if r[0] in h[:len(h)//2]]); show('positions, second half',[r for r in R if r[0] in h[len(h)//2:]])
for n in sorted({r[5] for r in R}): show('trees of %d'%n,[r for r in R if r[5]==n])
