import numpy as np,sys
from scipy.optimize import linprog
R='/Users/me/Projects/victris/accel/out/raw/'
def value(C):
    m,n=C.shape; r=linprog(np.r_[np.zeros(m),-1],A_ub=np.c_[-C.T,np.ones(n)],b_ub=np.zeros(n),A_eq=[np.r_[np.ones(m),0]],b_eq=[1],bounds=[(0,None)]*m+[(None,None)]); return -r.fun,r.x[:-1],-r.ineqlin.marginals
w=np.fromfile('/Users/me/Projects/victris/race/wavedump2/worth.bin',np.float32); v=np.fromfile(R+'worth.raw',np.float32).reshape(-1,2)
if __name__=='__main__':
  for s in map(int,sys.argv[1:]):
    L=open(R+f'brute_{s}.txt').read().split('\n'); n0,n1,h0,h1=map(int,L[0].split()); t0=np.array(L[1].split(),int); t1=np.array(L[2].split(),int)
    G=np.fromfile(R+f'brute_{s}.i16',np.int16).reshape(n1,n0).T.astype(float)+h0-h1
    U,ix=np.unique(G,axis=1,return_index=True); X,ir=np.unique(U,axis=0,return_index=True)
    val,p,q=value(X); print(s,'turns',G.shape,'different',X.shape,'worth by all aims',val,'cpu',w[s],'gpu')
    f=lambda c:(c&15,c>>4&15,'%d/%d'%((c>>8)&7,(c>>11)&7),((c>>14)&255)-64,((c>>22)&255)-64)
    print(' ours',[(f(int(t0[ir[i]])),round(float(p[i]),4)) for i in np.nonzero(p>1e-6)[0]]); print(' theirs',[(f(int(t1[ix[j]])),round(float(q[j]),4)) for j in np.nonzero(q>1e-6)[0]])
