#!/bin/zsh
# each.sh BIN KERNEL [N together] [ticks]: every run of one kernel as a batch of its own: groups and time; fitted: the time of an empty one, and per group
unsetopt bgnice; cd /Users/me/Projects/victris/race
K=$(python3 - $2 <<'P'
import re,sys
t=open('/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src/last.rs').read(); t=t[t.index('const KERNELS'):]; t=t[t.index('= [')+2:t.index('];')]
print(re.findall(r'"([^"]*)"',t).index(sys.argv[1]))
P
)
MOST=${MOST:-60} VLAST_PROF=1 VLAST_EACH=$K ./mix.sh $1 ${4:-5} ${3:-20} each >/dev/null 2>&1
python3 - "$2" <<'P'
import sys
v=[(int(l.split()[1]),float(l.split()[2])*1000) for l in open('runs/fx_each.err',errors='replace') if l.startswith('EACH')]
print(sys.argv[1],len(v),'runs, all',round(sum(x[1] for x in v)/1000),'ms,',sum(x[0] for x in v),'groups')
B={}
for n,t in v:
    k=0
    while n>=1<<k: k+=1
    B.setdefault(k,[]).append((n,t))
for k in sorted(B):
    b=sorted(B[k],key=lambda x:x[1]); print('  up to %6d groups: %5d runs, mean %7.0f groups, us least %6.0f middle %6.0f most %7.0f, sum %6.0f ms, us a group %.2f'%((1<<k)-1,len(b),sum(x[0] for x in b)/len(b),b[0][1],b[len(b)//2][1],b[-1][1],sum(x[1] for x in b)/1000,sum(x[1] for x in b)/max(1,sum(x[0] for x in b))))
P
