#!/bin/zsh
# twin.sh BIN SHADERS KERNEL%[,KERNEL%] [ticks] [N] [waves]: runs those kernels of SHADERS beside the real ones on the very same work: us a group by layer, and numbers left that differ (jobs, found)
unsetopt bgnice; cd /Users/me/Projects/victris/race
S=$TMPDIR/twin.metal; for n in step last cells chain stand sides ones stands mixed holds duo trio twos wave field wave2 lists ends rows; do cat $2/$n.metal; done > $S
export VLAST_TWIN=$S:$3 VLAST_PROF=1 WAVE_THREADS=6 NODES=1.8 LASTS=0.8 PLANS=220 TURNS=60 CELLS=45 MOST=${6:-40}
CHECK=0 ./fix.sh $1 ${4:-5} ${5:-59} twin > /dev/null 2>&1
python3 - <<'P'
import re
t=open('/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src/last.rs').read(); t=t[t.index('const KERNELS'):]; t=t[t.index('= [')+2:t.index('];')]
N=re.findall(r'"([^"]*)"',t); T={}
for l in open('runs/fx_twin.err',errors='replace'):
    if l.startswith('TWIN'):
        k,r,n,a,b,d8,d9=l.split()[1:]; 
        for q in (int(r),99):
            c=T.setdefault((N[int(k)],q),[0,0.0,0.0,0,0]); c[0]+=int(n); c[1]+=float(a); c[2]+=float(b); c[3]+=int(d8); c[4]+=int(d9)
for (k,r),c in sorted(T.items()): print('%-12s %s: twin %7.1f ms, real %7.1f ms (%.2f) | %d groups, us %.3f %.3f | differ %d %d'%(k,'r%d'%r if r<99 else 'all',c[1],c[2],c[1]/max(c[2],1e-9),c[0],1e3*c[1]/max(1,c[0]),1e3*c[2]/max(1,c[0]),c[3],c[4]))
if not T: print(open('runs/fx_twin.err',errors='replace').read()[:1500])
P
