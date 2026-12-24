# spent.py DIR (after proof.py's code): plays by layer: of rows the proof stands on, other rows of that side, the other side of such a position, positions it does not need
import sys,io,contextlib
with contextlib.redirect_stdout(io.StringIO()): exec(open('proof.py').read())
P=defaultdict(lambda:[0,0,0,0]); K=defaultdict(Counter); R=defaultdict(lambda:[0,0,0])
for i in range(num):
    if not u(i,772): continue
    r=dep(i); nn=struct.unpack_from('<2H',Q,i*N+280); few=struct.unpack_from('<2H',Q,i*N+276); xd=struct.unpack_from('<2H',Q,i*N+296)
    inn=[(i,z) in need[r] for z in (0,1)]
    for z in (0,1):
        mix=struct.unpack_from('<%df'%nn[z],Q,i*N+452+128*z)
        for j in range(nn[z]):
            s=u(i,8+128*z+4*j)
            if s==0xffffffff: continue
            at=T[4*s+2]; c=few[1-z]+sum(C[4*k]!=0xfffffffc for k in range(at+few[1-z],at+few[1-z]+xd[1-z]))
            w=0 if inn[z] and mix[j]>.0005 else 1 if inn[z] else 2 if inn[1-z] else 3
            P[r][w]+=c; 
        R[r][0]+=inn[z]; 
print('plays by layer: proof rows, other rows of that side, other side, positions not needed')
for r in sorted(P): print(r,P[r],sum(P[r]))
