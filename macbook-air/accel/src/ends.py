import numpy as np, sys
def rd(t,w,dt):
    b=open(f'/Users/me/Projects/victris/accel/out/take/{t}/b{w:02d}.bin','rb').read()[8:]; s=np.dtype(dt).itemsize; return np.frombuffer(b[:len(b)//s*s],dt)
for t in sys.argv[1:]:
    d=rd(t,93,'<u8'); d=d[:len(d)//4*4].reshape(-1,4); d=d[d[:,1]!=0]; E=rd(t,94,'<u4').reshape(-1,2)
    e=np.concatenate([E[int(a&0xFFFFFFFF)-1:int(a&0xFFFFFFFF)-1+int((a>>32)&255)*int((a>>40)&255)] for a in d[:3000,1].tolist()]); x=e.ravel()
    dash=(x>>28)&1; dx=((x>>12)&31).astype(int)-16; dy=((x>>17)&31).astype(int)-16; far=np.maximum(abs(dx),abs(dy))
    print(t,len(d),'stands',len(e),'pairs; far of those that can be hit',np.bincount(far[dash==0])[:9]/ (dash==0).sum(),'dashed',dash.mean().round(3),'power',((x>>10)&1).mean(),'packs',(((x>>8)&3)!=0).mean(),'late',((x>>11)&1).mean(),'bad',(x>>31).mean(),'lost',np.bincount(x&255)[:40])
    b=np.array([[(a>>32)&255,(a>>40)&255,(a>>48)] for a in d[:3000,1].tolist()]); print('bodies',b.mean(0))
    # rows of a stand that are the same against everybody (loss of both, power, packs), whatever the tile
    r=[]
    for a in d[:400,1].tolist():
        n0,n1=int((a>>32)&255),int((a>>40)&255); q=E[int(a&0xFFFFFFFF)-1:][:n0*n1].reshape(n0,n1,2); r.append((n0,len(np.unique(q.reshape(n0,-1),axis=0)),len(np.unique((q&~np.uint32(0x3FF000)).reshape(n0,-1),axis=0))))
    print('bodies, different rows, different rows but for the tile',np.array(r).mean(0))
