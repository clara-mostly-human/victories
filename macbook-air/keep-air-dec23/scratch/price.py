import sys,csv
# what a spent dash costs in the games, the rest alike: least squares within a distance
rows=[]
for l in open(sys.argv[1]):
    v=l.split(','); 
    if int(v[1])<60 or v[14]!='0': continue
    if float(v[12])<50 or float(v[13])<50: continue
    d=int(v[3])
    if d>7: continue
    rows.append((int(v[0]),int(v[2]),d,int(v[4]),int(v[5]),[int(x) for x in v[6:12]],float(v[12]),float(v[13]),float(v[15])-float(v[17]),float(v[16])-float(v[18])))
def solve(X,Y,n):
    A=[[0.0]*(n+2) for _ in range(n)]
    for x,y in zip(X,Y):
        nz=[(i,a) for i,a in enumerate(x) if a]
        for i,a in nz:
            r=A[i]
            for j,b in nz: r[j]+=a*b
            r[n]+=a*y[0]; r[n+1]+=a*y[1]
    for i in range(n): A[i][i]+=1e-6
    for i in range(n):
        p=A[i][i]
        A[i]=[a/p for a in A[i]]
        for k in range(n):
            if k!=i and A[k][i]:
                f=A[k][i]; A[k]=[a-f*b for a,b in zip(A[k],A[i])]
    return [(r[n],r[n+1]) for r in A]
for lo,hi in ((1,2),(3,4),(5,7)):
    for who in (0,1):
        R=[r for r in rows if lo<=r[2]<=hi and r[1]==who]
        # (us: dash 0 is the base) step now, dash classes 1..4, their step, their dash classes, ready x6, distance, hp
        def f(r):
            a=[0]*4
            if r[3]//2: a[r[3]//2-1]=1
            b=[0]*4
            if r[4]//2: b[r[4]//2-1]=1
            return a+b+[r[3]%2,r[4]%2]+r[5]+[r[2]-lo,r[6]/100-1,r[7]/100-1,1]
        X=[f(r) for r in R]; Y=[(r[8],r[9]) for r in R]
        s=solve(X,Y,len(X[0]))
        base=[(sum(y[k] for x,y in zip(X,Y) if not any(x[:4]))/max(1,sum(1 for x in X if not any(x[:4])))) for k in (0,1)]
        raw=[[sum(y[k] for x,y in zip(X,Y) if x[c])/max(1,sum(1 for x in X if x[c])) for k in (0,1)] for c in range(4)]
        print(f"{lo} to {hi} apart, {'we' if who==0 else 'songbird'}: {len(R)} ticks; dash ready: takes {base[0]:.2f}, the other {base[1]:.2f}")
        for c,name in enumerate(('back in 1 to 3','in 4 to 6','in 7 to 9','just used')):
            n=sum(1 for x in X if x[c])
            print(f"    {name:<15} {n:6d}: takes more than with it ready, plainly {raw[c][0]-base[0]:+.2f}, all else alike {s[c][0]:+.2f}; the other {raw[c][1]-base[1]:+.2f}, alike {s[c][1]:+.2f}")
