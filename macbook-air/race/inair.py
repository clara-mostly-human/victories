# inair.py DIR: what the positions of a dump (WAVE_TREE) differ by: how many have shots or frost in the air, by ticks to go; and
# how many there are once shots, or everything but where the two stand, is left out
import struct,sys
from collections import Counter,defaultdict
d=sys.argv[1]; w=open(d+'/n.txt').read().split(); n=dict(zip(w[::2],map(int,w[1::2])))
S=open(d+'/states.bin','rb').read(); Z=n['state']; t0=struct.unpack_from('<h',S,0)[0]
B=struct.unpack('<%df'%(len(open(d+'/bounds.bin','rb').read())//4),open(d+'/bounds.bin','rb').read())
R=defaultdict(Counter); D=defaultdict(lambda:[set(),set(),set(),set()])
for i in range(len(S)//Z):
    s=S[i*Z:i*Z+Z]; tick,zone,np,na=struct.unpack_from('<hhBB',s,0); r=n['depth']-(tick-t0)
    if tick==0: continue
    c=R[r]; c['all']+=1; c['shots%d'%np]+=1; c['frost%d'%na]+=1
    f=[s[12+18*k:30+18*k] for k in range(2)]
    # hp end outside power pos state alive step dash cd
    u=[struct.unpack('<hhhhbbbbBBBBBB',x) for x in f]
    pos=(u[0][4:6],u[1][4:6]); cds=tuple(x[8:] for x in u); hp=(u[0][0],u[1][0])
    D[r][0].add((pos,cds,hp,na and s[-40:])); D[r][1].add((pos,cds)); D[r][2].add(pos); D[r][3].add(((pos[0][0]-pos[1][0],pos[0][1]-pos[1][1]),cds))
for r in sorted(R): print(r,dict(R[r]),'without shots',len(D[r][0]),'nor hp',len(D[r][1]),'places only',len(D[r][2]),'apart+timers',len(D[r][3]))
