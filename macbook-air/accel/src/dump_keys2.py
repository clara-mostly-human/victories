import numpy as np
d='/Users/me/Projects/victris/race/wavedump/'
S=np.fromfile(d+'states.bin',np.int32).reshape(-1,368); W=np.fromfile(d+'world_x.bin',np.uint32); n=len(W)
F=S[:,14:48].reshape(n,2,17); x=((W>>8)&1).astype(int); r=np.arange(n); o=F[r,x]; t=F[r,1-x]
far=np.maximum(abs(o[:,0]-t[:,0]),abs(o[:,1]-t[:,1]))
u=lambda *a: len(np.unique(np.stack(a,1).astype(np.int64),axis=0))
pw=o[:,16]>-2**31; pt=t[:,16]>-2**31
print('tile pairs',u(o[:,0],o[:,1],t[:,0],t[:,1]),'with power',u(o[:,0],o[:,1],t[:,0],t[:,1],pw,pt),'power on',pw.mean(),pt.mean())
a=o[:,0]*32+o[:,1]; b=t[:,0]*32+t[:,1]; print('unordered',u(np.minimum(a,b),np.maximum(a,b)),'tiles ours',len(np.unique(a)),'theirs',len(np.unique(b)))
fl=lambda f: (f[:,3]==0)*1+(f[:,5]<=0)*2+(f[:,6]<=0)*4+(f[:,8]<=0)*8+(f[:,9]<=0)*16+(f[:,10]<=0)*32+(f[:,11]<=0)*64
print('flags ours',np.bincount(fl(o))[np.bincount(fl(o))>0],np.nonzero(np.bincount(fl(o)))[0]); print('flags theirs',np.bincount(fl(t))[np.bincount(fl(t))>0],np.nonzero(np.bincount(fl(t)))[0])
h=np.bincount(far); print('distance',h, (np.cumsum(h)/n).round(3))
for v in np.unique(S[:,4]):
    m=S[:,4]==v; print(v,'games',m.sum(),'tile pairs',u(o[m,0],o[m,1],t[m,0],t[m,1]),'ours at',len(np.unique(a[m])),'theirs at',len(np.unique(b[m])))
for g in (6,8,9,10,12): 
    m=far<=g; print('within',g,'games',m.sum(),'tile pairs with power',u(o[m,0],o[m,1],t[m,0],t[m,1],pw[m],pt[m]))
print('hp both > 60:',np.mean((o[:,2]>60)&(t[:,2]>60)),'hp',np.percentile(o[:,2],[1,10,50,90]),np.percentile(t[:,2],[1,10,50,90]))
