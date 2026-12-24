# canon.py TAKE...: how many different games there are among a round's last ticks once what cannot matter is left out:
# shots on tiles nobody of that side ends on, the zone where it reaches nobody, and hp where nobody can die in the tick
import numpy as np, sys
sys.argv,av=['x'],sys.argv; exec(open('/Users/me/Projects/victris/accel/src/last_same.py').read().split("if __name__")[0]); sys.argv=av
def rotl(x,k): return ((x<<k)|(x>>(64-k)))&(2**64-1)
for t in av[1:]:
    n=int(rd(t,26,'<u4')[0]); s=rd(t,4,S); w=rd(t,6,W); m=rd(t,27,M); n=min(n,len(s),len(m),len(w)//16); w=w[:n*16].reshape(n,16)
    _,u=np.unique(m['k'][:n],axis=0,return_index=True)
    d=rd(t,93,'<u8'); d=d[:len(d)//4*4].reshape(-1,4); d=d[d[:,1]!=0]; E=rd(t,94,'<u4').reshape(-1,2)
    st={}
    for a in d.tolist(): st[(a[0]^a[1]^rotl(a[2],29)^rotl(a[3],13))]=a
    byside={}
    for k,a in st.items(): byside.setdefault(k&((1<<47)-1)&~(1<<39),[]).append((k,a))
    got=miss=0; keys=set(); hpk=set(); kill=0; reach={}
    for i in u.tolist():
        f=s['f'][i]; x=0 if tuple(f['p'][0])==((int(m['side'][i,0])>>38)&255,(int(m['side'][i,0])>>30)&255) else 1
        c=byside.get(int(m['side'][i,0])&~(1<<39)&((1<<47)-1))
        if not c: miss+=1; continue
        pw=(int(f['pow'][x])!=-1, int(f['pow'][1-x])!=-1)
        k,a=c[0]
        if k not in reach:
            n0,n1=(a[1]>>32)&255,(a[1]>>40)&255; q=E[(a[1]&0xFFFFFFFF)-1:][:n0*n1]
            r=[]
            for z in (0,1):
                e=q[:,z]; tt=np.unique((e>>12)&1023); nd=np.unique(((e>>12)&1023)[((e>>28)&1)==0]); r.append((set(((v&31)-16,(v>>5)-16) for v in tt.tolist()),set(((v&31)-16,(v>>5)-16) for v in nd.tolist()),int((e&255).max()),bool((e&0xB00).any())))
            reach[k]=r
        r=reach[k]; got+=1; ky=[k]; full=[]
        for z in (0,1):
            who=x if z==0 else 1-x; fx,fy=f['p'][who]; hits={}; dm=0
            for j in range(int(s['np'][i])):
                g=w[i,j]
                if g['n']<=0 or int(g['owner'])==who: continue
                seen=set()
                for l in range(min(int(g['n']),7)):
                    p=(int(g['on'][2*l])-int(fx),int(g['on'][2*l+1])-int(fy))
                    if p in r[z][1] and p not in seen: seen.add(p); hits[p]=hits.get(p,0)+int(g['d'])
            dm=max(hits.values(),default=0)
            zr=int(s['zr'][i]); cx,cy=(0,0)
            ky.append(tuple(sorted(hits.items())))
            L=r[z][2]+dm+30+25
            hp=int(f['hp'][who]); full.append(hp); ky.append(hp if hp<=L or r[z][3] else -1); kill+=hp<=L
            ky.append((zr,int(f['out'][who])))
        keys.add(tuple(ky)); hpk.add((tuple(ky),tuple(full)))
    print(t,len(u),'last ticks with different keys,',got,'on a stand that was there; different with hp',len(hpk),'; without what cannot matter',len(keys),f'; sides that could die {kill/2/max(got,1):.2f}')
