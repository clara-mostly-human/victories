# strips.py DIR: how the played strips of a dump are spread: by depth strips, those played again, cells each, no-shot and shot turns
import struct,sys
from collections import Counter,defaultdict
d=sys.argv[1]; n={}; w=open(d+'/n.txt').read().split()
for a,b in zip(w[::2],w[1::2]): n[a]=int(b)
N=n['node']; nodes=open(d+'/nodes.bin','rb').read(); st=open(d+'/strips.bin','rb').read(); S=len(st)//16
states=open(d+'/states.bin','rb').read(); Z=n['state']
tick0=struct.unpack_from('<h',states,0)[0]
def few(i): return struct.unpack_from('<HH',nodes,i*N+8+8*32+8+4,)   # nt[2] after list[2]
dep=lambda i:n['depth']-(struct.unpack_from('<h',states,i*Z)[0]-tick0)
turns=struct.unpack('<%dI'%n['turns'],open(d+'/turns.bin','rb').read())
R=defaultdict(Counter); seen=Counter(); per=defaultdict(Counter)
ats=[struct.unpack_from('<4I',st,i*16) for i in range(S)]
for i,(node,turn,at,_) in enumerate(ats):
    r=dep(node); z=turn>>31; t=turn&0x7fffffff
    l=struct.unpack_from('<2I',nodes,node*N+8+8*32)[z]
    f=struct.unpack_from('<4H',nodes,node*N+8+8*32+8)
    k=turns[l+t]>>5&7
    c=R[r]; c['strips']+=1; c['kind%d'%k]+=1; c['few']+=f[2+1-z]
    seen[(node,turn)]+=1
    if seen[(node,turn)]>1: c['again']+=1
    per[r][node]+=1
for r in sorted(R): 
    v=sorted(per[r].values()); print(r,'nodes with strips',len(v),'middle',v[len(v)//2],'most',v[-3:],dict(R[r]))
