import sys; sys.argv=['x']; sys.path.insert(0,'/Users/me/Projects/victris/accel/src')
import numpy as np, mixes as M
def dom(C):
    C=C.copy(); rows=np.arange(C.shape[0]); cols=np.arange(C.shape[1])
    while True:
        n0=C.shape
        for z in (0,1):
            D=C if z==0 else -C.T; k=D.shape[0]; keep=np.ones(k,bool)
            for i in range(k):
                ge=(D>=D[i]).all(1); eq=(D==D[i]).all(1); keep[i]=not any((ge[o] and (not eq[o] or o<i)) for o in range(k) if o!=i)
            C=C[keep] if z==0 else C[:,keep]
        if C.shape==n0: return C.shape
def sub(S,ok):   # turns of one side: same body, hits (of bodies there are) inside another's
    out=[]
    for i,(b,h) in enumerate(S):
        h&=ok; bad=False
        for o,(b2,h2) in enumerate(S):
            h2&=ok
            if o!=i and b2==b and h&~h2==0 and (h!=h2 or o<i): bad=True;break
        if not bad: out.append((b,h))
    return out
T=[]
for i in range(M.no):
    C,lo,hi,sh,f,g,S=M.game(i); ok=[sum(1<<b for b in set(t[0] for t in S[z]) if b<32) for z in (0,1)]
    T.append((*C.shape,len(sub(S[0],ok[1])),len(sub(S[1],ok[0])),*dom(C)))
T=np.array(T); print(len(T),'games; turns a side as laid, after subsets, after all'); 
for q in (50,90,100): print(q,np.percentile(T,q,axis=0).round(1).tolist())
print('mean',T.mean(0).round(1).tolist())
