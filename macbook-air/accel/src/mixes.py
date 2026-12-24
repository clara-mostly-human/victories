# what the games that need a mix look like (out/raw of wave2)
import numpy as np,struct,sys
R='/Users/me/Projects/victris/accel/out/raw/'
W=np.fromfile(R+'wave.raw',np.uint32); no=min(W[6],10**6)
O=np.fromfile(R+'open.raw',np.uint8)[:156*no].reshape(-1,156); T=np.memmap(R+'turns.raw',np.uint16,'r').reshape(-1,4); E=np.memmap(R+'stand_ends.raw',np.uint32,'r').reshape(-1,2); P=np.memmap(R+'plain.raw',np.uint32,'r'); K=np.fromfile(R+'known.raw',np.uint8).reshape(-1,16)
NEAR=4
def left(g,e,o,z):
    h=np.full(e.shape,g['hp'][z],int); lost=(e&255).astype(int); packs=((e>>8)&3).astype(int); most,pack=g['most'],g['pack']
    h=np.where(packs>0,np.minimum(most,h+packs*pack),h); late=(e>>11)&1; bef=((e>>22)&63).astype(int)
    h2=np.where(h>bef,np.minimum(most,h-bef+pack),0); h=np.where(late==1,h2,h); lost=np.where(late==1,lost-bef,lost); h=h-lost
    x=((e>>12)&31).astype(int)-16; y=((e>>17)&31).astype(int)-16; dash=(e>>28)&1
    at=(np.clip(y,-4,4)+4)*9+np.clip(x,-4,4)+4
    for d,p,side,on in g['over']:
        if side!=z: continue
        hit=np.array([on[a>>5]>>(a&31)&1 for a in at.ravel()]).reshape(at.shape)
        h=h-np.where((dash==0)&(hit==1),np.where((o>>10)&1==1,p,d),0)
    fx,fy=g['from'][2*z],g['from'][2*z+1]; out=np.maximum(abs(fx+x),abs(fy+y))>g['radius']
    return h-np.where(out,g['zone'][z],0)
def game(i):
    b=O[i].tobytes(); gm,lo,hi,sh,ends,t0,t1,n0,n1,nb1,nover,over0,nb0,win,rad=struct.unpack_from('<IiiiIIIHHBBBBhh',b,0)
    q=struct.unpack_from('<BBBBHHbbbbBBBBI',b,40); g=dict(hp=q[0:2],hurt=q[2:4],zone=q[4:6],radius=rad,pack=q[10],most=q[11],can=q[12:14],win=win); g['from']=q[6:10]; pl=q[14]
    g['over']=[]
    for j in range(nover): v=struct.unpack_from('<BBHIII',b,60+16*j); g['over'].append((v[0],v[1],v[2],v[3:6]))
    e=np.array(E[ends:ends+nb0*nb1]).reshape(nb0,nb1,2); L=[np.array(T[t0:t0+n0]),np.array(T[t1:t1+n1])]
    ok=[]
    for z in range(2):
        m=~0
        for bit,c in ((0,1),(1,2),(2,8)):
            if not g['can'][z]&c: m&=~(int(P[pl+6+6*z+2*bit])|int(P[pl+7+6*z+2*bit])<<32)
        ok.append(m)
    S=[]
    for z in range(2): S.append([(int(t[0]),(int(t[2])|int(t[3])<<16) if t[1]<32768 else 0) for t in L[z] if ok[z]>>int(t[0])&1 and (t[1]>=32768 or g['can'][z]&4)])
    h0=left(g,e[:,:,0],e[:,:,1],0); h1=left(g,e[:,:,1],e[:,:,0],1)
    a=np.array([s[0] for s in S[0]]); b=np.array([s[0] for s in S[1]]); M=np.array([s[1] for s in S[0]],dtype=np.int64); N=np.array([s[1] for s in S[1]],dtype=np.int64)
    A=np.maximum(h0[np.ix_(a,b)],0); B=np.maximum(h1[np.ix_(a,b)],0)
    pw0=(e[:,:,0][np.ix_(a,b)]>>10)&1; pw1=(e[:,:,1][np.ix_(a,b)]>>10)&1
    hit0=np.where(a[:,None]<32,(N[None,:]>>np.minimum(a,31)[:,None])&1,0); hit1=np.where(b[None,:]<32,(M[:,None]>>np.minimum(b,31)[None,:])&1,0)
    A=A-hit0*np.where(pw1==1,g['hurt'][1],g['hurt'][0]); B=B-hit1*np.where(pw0==1,g['hurt'][1],g['hurt'][0])
    w=lambda h: np.where(h>0,h,-win)
    k=K[gm]; f=struct.unpack_from('<ff',k.tobytes(),8)
    return w(A)-w(B),lo,hi,sh,f,g,S
def dominate(C):
    r=np.arange(C.shape[0]); c=np.arange(C.shape[1]); rounds=0
    while True:
        was=C.shape; rounds+=1
        keep=[]                 # rows: drop one that another is at least as good as everywhere
        for i in range(C.shape[0]):
            d=np.all(C>=C[i],1); same=np.all(C==C[i],1); keep.append(not np.any(d&~same) and not np.any(same[:i]))
        C=C[keep]; r=r[keep]; keep=[]
        for j in range(C.shape[1]):
            d=np.all(C<=C[:,j:j+1],0); same=np.all(C==C[:,j:j+1],0); keep.append(not np.any(d&~same) and not np.any(same[:j]))
        C=C[:,keep]; c=c[keep]
        if C.shape==was: return C,rounds,r,c
if __name__=='__main__':
    rng=np.random.default_rng(1); n=600; st=[]; bad=0
    for i in rng.choice(no,n,replace=False):
        C,lo,hi,sh,f,g,S=game(i)
        if C.min(1).max()+0>hi or C.max(0).min()<lo: bad+=1
        sad=C.min(1).max()==C.max(0).min()
        D,rd,_,_=dominate(C); D1=C[[not np.any(np.all(C>=C[k],1)&~np.all(C==C[k],1)) and not np.any(np.all(C==C[k],1)[:k]) for k in range(len(C))]]
        st.append((C.shape[0],C.shape[1],D.shape[0],D.shape[1],rd,sad,hi-lo,C.max(0).min()-C.min(1).max(),len(np.unique(C)),len(np.unique(D))))
    s=np.array(st,float); print('games',no,'bounds wrong',bad)
    for k,nm in enumerate(['turns ours','theirs','left ours','left theirs','rounds','saddle point after all','hi-lo of the first step','true gap of sure','different numbers','after']): print(f'{nm:26s} mean {s[:,k].mean():7.2f}  50% {np.percentile(s[:,k],50):6.1f}  90% {np.percentile(s[:,k],90):6.1f}  max {s[:,k].max():6.1f}')
    print('left sizes',np.unique(np.maximum(s[:,2],s[:,3]).astype(int),return_counts=True))
