import numpy as np
d='/Users/me/Projects/victris/race/wavedump/'
S=np.fromfile(d+'states.bin',np.int32).reshape(-1,368); W=np.fromfile(d+'world_x.bin',np.uint32); n=len(W)
F=S[:,14:48].reshape(n,2,17); x=((W>>8)&1).astype(int); r=np.arange(n)
o=F[r,x]; t=F[r,1-x]
k=lambda f: np.stack([f[:,0],f[:,1],f[:,14],f[:,3]==0,f[:,5]<=0,f[:,6]<=0,f[:,8]<=0,f[:,9]<=0,f[:,10]<=0,f[:,11]<=0,f[:,16]>-2**31],1).astype(np.int64)
pad=S[:,48+4*17*4+0:]  # (unused)
key=np.concatenate([k(o),k(t)],1)
u,c=np.unique(key,axis=0,return_counts=True)
print('different stands without the pads',len(u),'games a stand',n/len(u))
s=np.unique(np.concatenate([np.concatenate([k(o),k(t)],1),np.concatenate([k(t),k(o)],1)]),axis=0); print('lists of turns',len(s))
print('alive both',np.mean((o[:,14]!=0)&(t[:,14]!=0)),'inv',np.mean((o[:,13]!=0)|(t[:,13]!=0)))
rk=S[:,4]; print('by tick (position)',{int(v):(int((rk==v).sum()),len(np.unique(key[rk==v],axis=0))) for v in np.unique(rk)})
