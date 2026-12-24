# veil.py DIR: positions with shots in the air: how many are known by the one without, how many are worked on, and how both end
import struct,sys
from collections import Counter,defaultdict
d=sys.argv[1]; w=open(d+'/n.txt').read().split(); n=dict(zip(w[::2],map(int,w[1::2])))
S=open(d+'/states.bin','rb').read(); Z=n['state']; t0=struct.unpack_from('<h',S,0)[0]; N=n['node']
Q=open(d+'/nodes.bin','rb').read()
rd=lambda f:struct.unpack('<%df'%(len(f)//4),f)
B=rd(open(d+'/bounds.bin','rb').read()); E=rd(open(d+'/ests.bin','rb').read())
C=defaultdict(Counter); D=defaultdict(Counter); ex=[]
G=88+22*32-16+16
for i in range(len(S)//Z):
    tick,zone,np,na=struct.unpack_from('<hhBB',S,i*Z); r=n['depth']-(tick-t0); c=C[r]
    base,veil,op,_=struct.unpack_from('<4I',Q,i*N+N-16); now=struct.unpack_from('<I',Q,i*N+N-24)[0]
    made=struct.unpack_from('<I',Q,i*N+N-36)[0]
    kind='bare' if np==0 else 'nobase' if base==0xffffffff else 'opened' if op else 'veiled'
    c[kind]+=1; c[kind+' worked']+=made!=0
    if kind=='opened':
        lo,hi=B[2*i:2*i+2]; bl,bh=B[2*base:2*base+2]
        k='same' if abs(lo-bl)<.02 and abs(hi-bh)<.02 else 'open' if hi-lo>.05 else 'base open' if bh-bl>.05 else 'differs'
        D[r][k]+=1
        if len(ex)<12: ex.append((r,i,base,(round(lo,2),round(hi,2)),(round(bl,2),round(bh,2)),(round(E[2*i],2),round(E[2*i+1],2)),veil>>3))
for r in sorted(C): print(r,dict(C[r]),dict(D[r]))
for e in ex: print(e)
