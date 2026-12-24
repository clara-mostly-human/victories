import sys; s=int(sys.argv[1]); sys.path.insert(0,'/Users/me/Projects/victris/accel/src')
import numpy as np, mixes as M
R=M.R; W=np.fromfile(R+'waits.raw',np.uint32).reshape(-1,4)
at={int(np.frombuffer(M.O[i][:4].tobytes(),np.uint32)[0]):i for i in range(M.no)}
C,lo,hi,sh,f,g,S=M.game(at[int(W[s,0])])
L=open(R+f'brute_{s}.txt').read().split('\n'); n0,n1,h0,h1=map(int,L[0].split()); t0=np.array(L[1].split(),int); t1=np.array(L[2].split(),int)
G=np.fromfile(R+f'brute_{s}.i16',np.int16).reshape(n1,n0).T+h0-h1
# our bodies: match rows by code
bod=np.fromfile(R+'bodies.raw',np.uint32).reshape(-1,4)
import struct
b=M.O[at[int(W[s,0])]].tobytes(); ends,to0,to1=struct.unpack_from('<III',b,16)
# find our list of bodies: search the stand by its turns' place is not kept here, so match by the columns without a shot
code=lambda c:(c&15,c>>4&15,c>>8&7)
rows=[]; 
base=[j for j,t in enumerate(S[1]) if t[1]==0]
bb=[j for j in range(n1) if t1[j]>>8==0]
print('their bodies',[S[1][j][0] for j in base],'brute',[code(int(t1[j])) for j in bb])
print('no-shot part GPU\n',C[:,base]); print('brute\n',G[:,bb])
ro=[0,1]+[2*(1+d)+k for d in range(8) if not np.array_equal(G[2*(1+d)],G[0]) or not np.array_equal(G[2*(1+d)+1],G[1]) for k in (0,1)]
ro=sorted(ro,key=lambda r:(r&1,r)); print('rows used',ro)
co=[j for j in bb if j==bb[0] or not np.array_equal(G[:,j],G[:,bb[0]])]
print('same without shots',np.array_equal(G[np.ix_(ro,co)],C[:,base]) if len(ro)==C.shape[0] and len(co)==len(base) else (len(ro),len(co),C.shape,len(base)))
end=bb+[n1]
for k,j0 in enumerate(co):
    j1=end[bb.index(j0)+1]; H=G[ro][:,j0+1:j1]-G[ro][:,[j0]]   # hits by aim
    mine=[i for i,t in enumerate(S[1]) if t[0]==k and t[1]!=0]; K=C[:,mine]-C[:,[base[k]]]
    bad=[(int(j)) for j in range(H.shape[1]) if not any(np.all(K[:,i]<=H[:,j]) for i in range(K.shape[1])) and H[:,j].min()<0]
    print('their body',k,'aims',H.shape[1],'kept',K.shape[1],'not stood for',len(bad),'kept that no aim gives',sum(not any(np.array_equal(K[:,i],H[:,j]) for j in range(H.shape[1])) for i in range(K.shape[1])))
    seen=set()
    for j in bad:
        h=tuple(np.nonzero(H[:,j]<0)[0]); 
        if h in seen: continue
        seen.add(h); c=int(t1[j0+1+j])>>8; print('    aim',((c>>6)&255)-64,((c>>14)&255)-64,'hits our',h,'nearest kept',max((tuple(np.nonzero(K[:,i]<0)[0]) for i in range(K.shape[1])),key=lambda q:len(set(q)&set(h))))
    for j in bad[:3]: print('   H',H[:,j].tolist(),'\n   K',K.T.tolist(),'\n   G alone',G[ro][:,j0].tolist(),'C alone',C[:,base[k]].tolist(), 'aim code',hex(int(t1[j0+1+j])))
print('=== rows by hand')
code=lambda c:(c&15,c>>4&15,'%d/%d'%((c>>8)&7,(c>>11)&7),((c>>14)&255)-64,((c>>22)&255)-64)
S0=np.fromfile('/Users/me/Projects/victris/race/wavedump2/states.bin',np.int32).reshape(-1,368)[s]; print('fighters',S0[14:48].reshape(2,17).tolist())
print('row 13 is',code(int(t0[ro[13]])),'their body 4 is',code(int(t1[co[4]])))
j0=co[4]; j1=end[bb.index(j0)+1]
v,c=np.unique(G[ro[13]][j0:j1],return_counts=True); print('row 13 by aims',dict(zip(v.tolist(),c.tolist())))
for val in v: 
    a=[code(int(t1[j]))[3:] for j in range(j0,j1) if G[ro[13]][j]==val]; print(val,a[:14])
