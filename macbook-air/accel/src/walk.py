import numpy as np,sys
D='/Users/me/Projects/victris/race/'+sys.argv[1]+'/'; nmax=3500000
nt=np.dtype([('ab','f4',2),('strip','u4',(2,24)),('list','u4',2),('nt','u2',2),('n','u2',2),('fresh','u4',2),('on','u2',(2,24)),('used','u1',(2,24)),('made','u4')])
N=np.fromfile(D+'nodes.bin',nt); C=np.fromfile(D+'cells.bin',np.dtype([('child','u4'),('gain','i2'),('turn','u2')])); T=np.fromfile(D+'turns.bin','u4'); B=np.fromfile(D+'bounds.bin','f4').reshape(-1,2); LB=np.fromfile(D+'lasts_bounds.bin','f4').reshape(-1,2); S=np.fromfile(D+'states.bin','u1').reshape(-1,198); LS=np.fromfile(D+'lasts_states.bin','u1').reshape(-1,198)
def st(ch):
    b=(LS[nmax-1-ch] if ch>=nmax-len(LS) else S[ch]).tobytes(); h=np.frombuffer(b[:4],'i2'); f=[np.frombuffer(b[10+18*i:18+18*i],'i2').tolist()+np.frombuffer(b[18+18*i:28+18*i],'i1').tolist() for i in (0,1)]
    return dict(tick=int(h[0]),shots=b[4],areas=b[5],x=b[7],me=f[b[7]],you=f[1-b[7]],p=[np.frombuffer(b[46+12*j:50+12*j],'i2').tolist()+np.frombuffer(b[50+12*j:58+12*j],'i1').tolist() for j in range(b[4])])
code=lambda t:(int(t&31),int(t>>5&7))+(((int(t>>8&255)-64,int(t>>16&255)-64),) if (t>>5&7) in (1,3) else ())
def show(i,z=0):
    n=N[i]; print('node',i,'bounds',B[i],st(i)); K=n['nt'][1-z]
    for g in range(n['n'][z]):
        c=C[n['strip'][z][g]:][:K]; w=np.array([x['gain']+(0 if x['child']==0xffffffff else (LB[nmax-1-x['child']] if x['child']>=nmax-len(LS) else B[x['child']])[z]) for x in c]); o=np.argsort(w if z==0 else -w)[:3]
        print('  turn',code(T[n['list'][z]+n['on'][z][g]]),'fresh',n['fresh'][z]>>g&1,'worst:',[(code(T[n['list'][1-z]+j]),float(w[j]),int(c[j]['gain']),int(c[j]['child'])) for j in o])
if __name__=='__main__':
    for a in sys.argv[2:]: show(int(a))
