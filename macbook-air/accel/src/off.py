import numpy as np
D='/Users/me/Projects/victris/race/wavedump2/'; R='/Users/me/Projects/victris/accel/out/raw/'
w=np.fromfile(D+'worth.bin',np.float32); v=np.fromfile(R+'worth.raw',np.float32).reshape(-1,2)[:len(w)]; S=np.fromfile(D+'states.bin',np.int32).reshape(-1,368); W=np.fromfile(D+'world_x.bin',np.uint32)
d=np.where(w<v[:,0],w-v[:,0],np.where(w>v[:,1],w-v[:,1],0)); b=np.nonzero(abs(d)>2e-5)[0]
print(len(b),'off; above',(d[b]>0).sum(),'below',(d[b]<0).sum(),'sizes',np.percentile(abs(d[b]),[0,25,50,75,100]).round(5))
x=((W>>8)&1).astype(int); r=np.arange(len(w)); F=S[:,14:48].reshape(-1,2,17); o=F[r,x]; t=F[r,1-x]
print('seat',np.bincount(x[b],minlength=2),np.bincount(x)); far=np.maximum(abs(o[:,0]-t[:,0]),abs(o[:,1]-t[:,1])); print('distance off',np.bincount(far[b],minlength=16),'all',np.bincount(far,minlength=16))
print('exact in ours',(v[b,0]==v[b,1]).sum(),'whole in theirs',(w[b]==np.round(w[b])).sum()); print('power',(o[b,16]>-2**31).sum(),(t[b,16]>-2**31).sum(),'of all',(o[:,16]>-2**31).sum(),(t[:,16]>-2**31).sum(), 'mixed in all',(w!=np.round(w)).sum())
for i in b[:12]: print(i,'cpu',w[i],'gpu',v[i],'far',far[i],'us',o[i][[0,1,2,3,5,6,8,9,10,11,16]],'them',t[i][[0,1,2,3,5,6,8,9,10,11,16]],'shots',S[i,5],'areas',S[i,6],'zone',S[i,8],'pads',S[i,-8:])
