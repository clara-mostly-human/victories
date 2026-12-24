import numpy as np, sys
def rd(t,w,dt):
    b=open(f'/Users/me/Projects/victris/accel/out/take/{t}/b{w:02d}.bin','rb').read()[8:]; s=np.dtype(dt).itemsize; return np.frombuffer(b[:len(b)//s*s],dt)
def mode(v):
    u,c=np.unique(v,return_counts=True); return u[c.argmax()]
for t in sys.argv[1:]:
    d=rd(t,93,'<u8'); d=d[:len(d)//4*4].reshape(-1,4); d=d[d[:,1]!=0]; E=rd(t,94,'<u4').reshape(-1,2)
    dev=[];pairs=[];none=0;rows=[]
    pick=np.random.default_rng(1).permutation(len(d))[:3000]
    for a in d[pick,1].tolist():
        n0,n1=int((a>>32)&255),int((a>>40)&255); q=E[int(a&0xFFFFFFFF)-1:][:n0*n1].reshape(n0,n1,2)
        # (a side's own end, and whether the other has power as it plays that)
        x=q[:,:,0].astype(np.uint64)|((q[:,:,1]>>10)&1).astype(np.uint64)<<32; y=q[:,:,1].astype(np.uint64)|((q[:,:,0]>>10)&1).astype(np.uint64)<<32
        m0=np.array([mode(x[i]) for i in range(n0)]); m1=np.array([mode(y[:,j]) for j in range(n1)])
        z=(x!=m0[:,None])|(y!=m1[None,:]); dev.append(z.sum()); pairs.append(n0*n1); none+=z.sum()==0; rows.append(z.any(1).sum())
    dev=np.array(dev); pairs=np.array(pairs)
    print(t,'pairs a stand',pairs.mean().round(1),'other than usual',dev.mean().round(2),f'{dev.sum()/pairs.sum():.4f}','stands with none',none/len(pairs),'percentiles',np.percentile(dev,[50,75,90,99,100]),'rows with some',np.mean(rows).round(2))
