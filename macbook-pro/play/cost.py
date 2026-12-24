import re,sys
def solve(A,b):
    n=len(b); M=[r[:]+[x] for r,x in zip(A,b)]
    for i in range(n):
        p=max(range(i,n),key=lambda r:abs(M[r][i])); M[i],M[p]=M[p],M[i]
        for r in range(n):
            if r!=i:
                f=M[r][i]/M[i][i]; M[r]=[x-f*y for x,y in zip(M[r],M[i])]
    return [M[i][n]/M[i][i] for i in range(n)]
def fit(X,y):
    k=len(X[0]); c=solve([[sum(x[i]*x[j] for x in X) for j in range(k)] for i in range(k)],[sum(x[i]*t for x,t in zip(X,y)) for i in range(k)])
    m=sum(y)/len(y); r=sum((t-sum(a*b for a,b in zip(c,x)))**2 for x,t in zip(X,y)); return c,1-r/sum((t-m)**2 for t in y)
P=[]
for f in sys.argv[1:]:
    for l in open(f):
        m=re.match(r'(\S+) (\S+) STORE (\d+) (\d+) A: (\d+) new on (\d+), .* moved \d+ times in ([\d.]+) ms, (\d+) waves, (\d+) dropped',l)
        if m: P.append((f,int(m[5])/1e3,int(m[9])/1e3,int(m[8]),float(m[7]),int(m[6])/1e6))
for name,S in [('all',P)]+[(f,[p for p in P if p[0]==f]) for f in sys.argv[1:]]:
    c,r=fit([[1,p[2],p[3],p[4],p[5]] for p in S],[p[1] for p in S]); print(name,len(S),'moves: new k = %.0f %+.3f x dropped k %+.2f x waves %+.1f x ms moving %+.0f x M lines before; r2 %.2f'%(*c,r))
