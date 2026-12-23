# the 12+ setups we had against songbird on columns and didn't cash in: what did they ask for, what did we do?
import sys
from prog import *; import patterns as pt
B=collections.defaultdict(list)
for p in glob.glob('res/a--00setl12-*'):
    for l in open(p):
        b=json.loads(l)
        if 'stat' not in b: b['pl']=tuple(b['pl']); B[b['pl']].append(b)
T,H,E=load(); by=collections.defaultdict(list)
for g,t in T: by[g].append(t)
WN={0:'',1:'shot',2:'push',3:'frost'}
def did(u): return (('dash ' if u[0]>=9 else 'step ' if u[0] else '')+WN[u[1]]).strip() or 'nothing'
def best(b):
    u=max(b['ours'],key=lambda q:q[1])[0]; a=u.get('attack',{}).get('name'); return (('dash ' if 'dash' in u else 'step ' if 'move' in u else '')+{'ranged':'shot','repulsor':'push','frostburst':'frost',None:''}[a]).strip() or 'nothing'
for who in (1,0):
    A=collections.defaultdict(lambda:[0,0,0.,0.]); D=collections.defaultdict(collections.Counter); n=0
    for g,ts in by.items():
        s=sb(E[g]); seat=s if who==0 else 1-s; free=-1
        for t in sorted(ts):
            if t<free or not T[(g,t)]['saw']: continue
            w=worth(T,g,t,seat)
            if w is None or w<11.9: continue
            free=t+3; v=T[(g,t)]; f=v['f']; m=pt.find(B,key(f[seat],f[1-seat],N),3)
            if not m: continue
            k=best(m); d=did(v['u'][seat]); net=sum(h['hp']*(1 if h['by']-1==seat else -1) for h in H[g] if h['by'] and t<=h['at']<=t+2)
            z=A[k]; z[0]+=1; z[1]+=net<=0; z[2]+=w; z[3]+=net; D[k][d]+=1; n+=1
    print(['SONGBIRD','WE'][who],n,'setups of 12+; first move asked for, how often, worth, taken, nothing gained | what was done first')
    for k,z in sorted(A.items(),key=lambda x:x[1][3]-x[1][2]):
        if z[0]<25: continue
        print('  %-12s %4.2f a game worth %4.1f took %4.1f, left %4.1f hp a game, nothing in %2.0f%% | %s'%(k,z[0]/420,z[2]/z[0],z[3]/z[0],(z[2]-z[3])/420,100*z[1]/z[0],', '.join('%s %.0f%%'%(a,100*c/z[0]) for a,c in D[k].most_common(5))))
