# dom.py TAKE: how many turns of the lists of stands are left when a shot that hits no more than another of the same move is dropped
import numpy as np, sys
def rd(t,w,dt):
    b=open(f'/Users/me/Projects/victris/accel/out/take/{t}/b{w:02d}.bin','rb').read()[8:]; s=np.dtype(dt).itemsize; return np.frombuffer(b[:len(b)//s*s],dt)
for t in sys.argv[1:]:
    d=rd(t,93,'<u8'); d=d[:len(d)//4*4].reshape(-1,4); d=d[d[:,1]!=0]
    T=rd(t,9,np.dtype([('b','<u2'),('s','<i2'),('m','<u4')]))
    seen={}; tot=new=0; big=[0,0]; ex=None
    for w,a,b,c in d.tolist():
        for at,n in (((b>>24)&0xFFFFFF,(a>>48)),((c>>24)&0xFFFFFF,(b>>48))):
            if (at,n) in seen or n==0: continue
            q=T[at:at+n]; by={}
            for x in q: by.setdefault(int(x['b']),[]).append(0 if x['s']<0 else int(x['m']))
            keep=0
            for ms in by.values():
                u=set(ms); keep+=sum(1 for m in u if not any(m!=o and m&o==m for o in u))
            seen[(at,n)]=keep; tot+=n; new+=keep
            if n>16: big[0]+=n; big[1]+=keep
            if n>=30 and ex is None: ex=by
    print(t,len(seen),'lists',tot,'turns, left',new,'; lists over 16:',big, '; e.g.',{k:[bin(m)[2:] for m in v] for k,v in (list(ex.items())[:8] if ex else [])})
