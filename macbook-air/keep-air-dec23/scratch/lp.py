# lp.py FILE: the last table's games, solved here: our rows against all of theirs, and theirs against all of ours
import re,sys
t=open(sys.argv[1],errors='replace').read().split('table\n')[-1].split('\n')
R={0:[],1:[]}; N={0:[],1:[]}
for l in t:
    m=re.match(r'side (\d) (\S+) mix (\S+) fresh (\d):(.*)',l)
    if not m:
        if l.startswith('made'): print(l); continue
        break
    z=int(m[1]); row={}
    for a,b in re.findall(r' (\S+?)=(\S+)',m[5]):
        if b=='?':
            row[a]=None; continue
        v=[float(x) for x in b.split('[')[-1].strip(']').split(',')]
        row[a]=v if len(v)==4 else [v[0]]*4
    for a in row:
        if row[a] is None: row[a]=row[re.match(r'\d+',a)[0]+'g']
    R[z].append(row); N[z].append(m[2])
def solve(rows,cols,val):
    A=[[val(r.get(c)) for c in cols] for r in rows]; lo=min(map(min,A)); m=len(A); k=len(cols)
    T=[[A[i][j]-lo+1 for j in range(k)]+[1.0 if i==l else 0.0 for l in range(m)]+[1.0] for i in range(m)]
    z=[-1.0]*k+[0.0]*m+[0.0]; B=[k+i for i in range(m)]
    for step in range(5000):
        q=min(range(k+m),key=lambda j:z[j])
        if step>2000: q=next((j for j in range(k+m) if z[j]<-1e-9),q)
        if z[q]>-1e-9: break
        p=min((T[i][-1]/T[i][q],B[i],i) for i in range(m) if T[i][q]>1e-9)[2]
        f=T[p][q]; T[p]=[v/f for v in T[p]]
        for i in range(m):
            if i!=p and T[i][q]!=0:
                g=T[i][q]; T[i]=[u-g*w for u,w in zip(T[i],T[p])]
        g=z[q]; z=[u-g*w for u,w in zip(z,T[p])]; B[p]=q
    V=1/z[-1]; y=[0.0]*(k+m)
    for i in range(m): y[B[i]]=T[i][-1]*V
    return V+lo-1,[z[k+i]*V for i in range(m)],y[:k]
for H in (1,0):
  print('hopeful' if H else 'as far as known')
  for z,s in ((0,1),(1,-1)):
      cols=sorted({c for r in R[z] for c in r}); 
      r=solve(R[z],cols,lambda v:s*v[1+(H if z==0 else 1-H)] if v else 99)
      if r is None: print('no scipy'); break
      v,x,y=r
      print('side',z,'holds',round(s*v,4),'mix',[(N[z][i],round(p,3)) for i,p in enumerate(x) if p>1e-6]); print('   held by',[(cols[i],round(p,3),cols[i] in N[1-z]) for i,p in enumerate(y) if p>1e-6])
# pairs that the two sides' strips say otherwise of: in theirs worth more than ours can hope for
def get(z,a,b):
    for n,r in zip(N[z],R[z]):
        if n==(a if z==0 else b): return r.get(b if z==0 else a)
for a in N[0]:
    for b in N[1]:
        x,y=get(0,a,b),get(1,a,b)
        if x and y and y[1]>x[2]+0.02: print('ours',a,'theirs',b,'our strip',x,'theirs',y)
