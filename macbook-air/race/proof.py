# proof.py DIR: how much of a solved game its proof stands on: from the first position, the mixes in use against all turns of the other side
import struct,sys,array
from collections import Counter,defaultdict
d=sys.argv[1]; w=open(d+'/n.txt').read().split(); n=dict(zip(w[::2],map(int,w[1::2])))
Q=memoryview(open(d+'/nodes.bin','rb').read()); S=open(d+'/states.bin','rb').read(); Z=n['state']; N=n['node']
def arr(f,t):
    a=array.array(t); a.frombytes(open(d+'/'+f,'rb').read()); return a
C=arr('cells.bin','I'); T=arr('strips.bin','I'); B=arr('bounds.bin','f')
G=memoryview(open(d+'/cells.bin','rb').read()).cast('h')
t0=struct.unpack_from('<h',S,0)[0]; num=n['nodes']
dep=lambda i:n['depth']-(struct.unpack_from('<h',S,i*Z)[0]-t0)
u=lambda i,o:struct.unpack_from('<I',Q,i*N+o)[0]
made=Counter(); tot=Counter(); allc=Counter()
for i in range(num):
    r=dep(i); tot[r]+=1
    if u(i,772):
        made[r]+=1
        nn=struct.unpack_from('<2H',Q,i*N+280); few=struct.unpack_from('<2H',Q,i*N+276); xd=struct.unpack_from('<2H',Q,i*N+296)
        allc[r]+=nn[0]*few[1]+nn[1]*few[0]
seen=set(); st=[(0,0),(0,1)]; need=defaultdict(set); cells=Counter(); rows=Counter(); last=set(); why=Counter()
while st:
    k=st.pop()
    if k in seen: continue
    seen.add(k); i,z=k; r=dep(i); need[r].add(k)
    base=u(i,792)
    if u(i,772)==0 or (base!=0xffffffff and u(i,800)==0):
        if base!=0xffffffff and u(i,800)==0: st.append((base,z)); why[r,'base']+=1
        else: why[r,'kin or none']+=1
        continue
    why[r,'worked']+=1
    nn=struct.unpack_from('<2H',Q,i*N+280)[z]; few=struct.unpack_from('<2H',Q,i*N+276)[1-z]; xd=struct.unpack_from('<2H',Q,i*N+296)[1-z]
    mix=struct.unpack_from('<%df'%nn,Q,i*N+452+128*z)
    for j in range(nn):
        if mix[j]<=0.0005: continue
        s=u(i,8+128*z+4*j)
        if s==0xffffffff: continue
        at=T[4*s+2]; rows[r]+=1
        for c in range(at,at+few+xd):
            ch=C[4*c]
            if ch==0xfffffffc: continue
            cells[r]+=1
            if ch>=0xfffffffd or ch==0xffffffff: continue
            if ch>=num: last.add((ch,z))
            else: st.append((ch,z))
for r in sorted(tot): print(r,'positions',tot[r],'worked on',made[r],'| proof: sides',len(need[r]),'positions',len({i for i,_ in need[r]}),'worked',why[r,'worked'],'base',why[r,'base'],'kin/none',why[r,'kin or none'],'rows',rows[r],'cells',cells[r])
print('last ticks of the proof',len({i for i,_ in last}),'of',n['lasts'],'cells',sum(cells.values()))
# where the rest goes
E1=arr('ests.bin','f')
by=defaultdict(lambda:[0]*8)
for i in range(num):
    r=dep(i)
    if not u(i,772): continue
    nn=struct.unpack_from('<2H',Q,i*N+280); few=struct.unpack_from('<2H',Q,i*N+276); xd=struct.unpack_from('<2H',Q,i*N+296)
    a=(i,0) in need[r]; b=(i,1) in need[r]
    lo,hi=B[2*i],B[2*i+1]
    done='closed' if hi-lo<.05 else 'lo>=0' if lo>-.05 else 'hi<=0' if hi<.05 else 'neither'
    bare='shots' if S[i*Z+4] else 'bare'
    for key in ((r,'floor' if a and not b else 'ceil' if b and not a else 'both' if a else 'no'),(r,'no' if not(a or b) else 'yes',done,bare)):
        e=by[key]; e[0]+=1; e[1]+=nn[0]; e[2]+=nn[1]; e[3]+=few[0]; e[4]+=few[1]; e[5]+=xd[0]; e[6]+=xd[1]; e[7]+=u(i,784)
print('                                  positions  rows ours theirs  few ours theirs  shots ours theirs  passes')
for k in sorted(by,key=str): e=by[k]; print('%-36s %7d  '%(k,e[0])+'  '.join('%6.1f'%(x/e[0]) for x in e[1:]))
