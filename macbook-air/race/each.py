# each.py RUN [FROM_S TO_S]: what the trips' time goes by (a run with MILL_EACH=1 MILL_LOG=1)
import sys,re
import numpy as np
N='rounds cells lines played misses ones mixed games | t_rounds parts passes births t_cells t_played t_misses made'.replace('| ','').split()
R=[];now=0
lo,hi=(float(sys.argv[2]),float(sys.argv[3])) if len(sys.argv)>3 else (0,1e9)
for l in open(f'runs/{sys.argv[1]}.err'):
    m=re.match(r'^\s*(\d+) s: gpu',l)
    if m: now=float(m.group(1))
    if l.startswith('EACH') and lo<=now<hi: R.append([float(x) for x in l.split()[1:]])
A=np.array(R); ms=A[:,0]; X=A[:,1:]
print(len(A),'trips, ms: mean',ms.mean().round(2),'median',np.median(ms).round(2),'sum',ms.sum().round(0))
print('per trip:',{n:round(float(v),1) for n,v in zip(N,X.mean(0))})
# non-negative least squares by dropping what comes out below 0
keep=[i for i in range(len(N)) if X[:,i].std()>0]
while True:
    M=np.c_[X[:,keep],np.ones(len(X))]; b,*_=np.linalg.lstsq(M,ms,rcond=None)
    bad=[(b[k],i) for k,i in enumerate(keep) if b[k]<0]
    if not bad: break
    keep.remove(min(bad,key=lambda q:q[0]*X[:,q[1]].mean())[1])
fit=M@b; print('explained',round(1-((ms-fit)**2).sum()/((ms-ms.mean())**2).sum(),3))
for k,i in enumerate(keep): print(f'{N[i]:9s} {b[k]*1000:10.4f} us each, {100*b[k]*X[:,i].mean()/ms.mean():5.1f}% of the time')
print(f'constant  {b[-1]:.3f} ms')
for q in (0.1,0.5,0.9):
    print('ms at',q,np.quantile(ms,q).round(2),end='  ')
print()
