# last_same.py TAKE: how many of a round's last ticks are the same game: same stand, same tiles under fire that somebody ends on, hp that matters
import numpy as np, sys
def rd(t,w,dt):
    b=np.memmap(f'/Users/me/Projects/victris/accel/out/take/{t}/b{w:02d}.bin','u1','r'); return np.frombuffer(b[8:8+(len(b)-8)//np.dtype(dt).itemsize*np.dtype(dt).itemsize],dt)
F=np.dtype([('p','<i4',2),('hp','<i4'),('st','<i4'),('se','<i4'),('cm','<i4'),('cd','<i4'),('cs','<i4'),('ca','<i4',4),('out','<i4'),('inv','<i4'),('alive','<i4'),('dd','<i4'),('pow','<i4')])
P=np.dtype([('id','<u4'),('owner','<i4'),('attack','<i4'),('r','<i4',13)]); A=np.dtype([('id','<u4'),('owner','<i4'),('attack','<i4'),('px','<i4'),('py','<i4'),('ox','<i4'),('oy','<i4'),('la','<i4'),('ex','<i4'),('rad','<i4'),('dmg','<i4'),('slow','<i4')])
S=np.dtype([('seed','<i8'),('rng','<u8'),('tick','<i4'),('np','<i4'),('na','<i4'),('nid','<u4'),('zr','<i4'),('rs','<i4'),('rw','<i4'),('rr','<i4'),('rf','<i4'),('p0','<i4'),('f',F,2),('p',P,16),('a',A,4),('pa','<i4',8),('pr','<i4',8)])
W=np.dtype([('n','i1'),('kept','i1'),('owner','i1'),('m','i1'),('d','<i2'),('pad','<i2'),('on','i1',(14,)),('then','i1',(14,))])
M=np.dtype([('k','<u8',2),('o','<u8',2),('side','<u8',2),('cell','<u4'),('here','<i4'),('rep','<u4'),('what','<u2'),('val','<i2')])
assert F.itemsize==68 and P.itemsize==64 and S.itemsize==56+136+64*16+48*4+64 and W.itemsize==36 and M.itemsize==64
if __name__=='__main__':
    t=sys.argv[1]; n=int(rd(t,26,'<u4')[0]); cap=int(rd(t,26,'<u4')[21]) if 0 else n
    s=rd(t,4,S); w=rd(t,6,W); m=rd(t,27,M); n=min(n,len(s),len(m),len(w)//16); s=s[:n]; w=w[:n*16].reshape(n,16); m=m[:n]
    print(t,n,'misses; ticks',np.unique(s['tick'])[:5],'shots in the air',np.bincount(np.clip(s['np'],0,16))[:12],'areas',np.bincount(s['na'])[:4])
    hp=s['f']['hp']; print('hp',np.percentile(hp,[0,10,50,90,100]))
    print('different sides',len(np.unique(m['side'][:,0])),'pairs of k',len(np.unique(m['k'],axis=0)), 'side1', np.unique(m['side'][:,1])[:5])
    r=2
    # tiles under fire within r of each fighter: one integer a side (2 bits a tile: how many shots)
    fire=np.zeros((n,2),object)
    keys=[]
    for i in range(n):
        c=[{},{}]
        for j in range(min(max(int(s['np'][i]),0),16)):
            q=w[i,j]
            if q['n']<=0: continue
            z=1-int(q['owner'])   # the one it can hit
            fx,fy=s['f'][i]['p'][z]; seen=set()
            for k in range(min(int(q['n']),7)):
                x,y=int(q['on'][2*k])-fx,int(q['on'][2*k+1])-fy
                if (x,y) in seen: continue
                seen.add((x,y))
                if max(abs(x),abs(y))<=r: c[z][(int(x),int(y))]=c[z].get((int(x),int(y)),0)+int(q['d'])
        keys.append((tuple(sorted(c[0].items())),tuple(sorted(c[1].items()))))
    zr=s['zr']; base=[(int(m['side'][i,0]),tuple((s['f'][i]['pow']>s['tick'][i]).tolist()),tuple(s['pa'][i].tolist()),int(zr[i]),tuple(s['f'][i]['p'].ravel().tolist())) for i in range(n)]
    full=[(b,k,tuple(hp[i].tolist()),tuple(s['f'][i]['out'].tolist())) for i,(b,k) in enumerate(zip(base,keys))]
    for L in (40,60,80):
        cl=[(b,k,tuple(min(int(h),L) for h in hp[i])) for i,(b,k) in enumerate(zip(base,keys))]
        print('hp over',L,'all the same: different games',len(set(cl)),'of',len(set(full)),'; with nothing over them',sum(1 for k in keys if k==((),())))
    print('stands',len(set(base)))
