# layers.py TAG [ticks of the last solve only]: of a run with VLAST_RUNS=1: ms by kernel and layer (r), groups too
import re,sys
t=open('/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src/last.rs').read(); t=t[t.index('const KERNELS'):]; t=t[t.index('= [')+2:t.index('];')]
N=re.findall(r'"([^"]*)"',t); T={}; last={}; S=[]
for l in open('/Users/me/Projects/victris/race/runs/fx_%s.err'%sys.argv[1],errors='replace'):
    if l.startswith('RUN'):
        k,r,n,ms=l.split()[1:]; c=T.setdefault((N[int(k)],int(r)),[0,0,0.0]); c[0]+=1; c[1]+=int(n); c[2]+=float(ms)
    elif 'ticks: Went' in l: last=T; T={}
T=last or T
K={}
for (k,r),c in T.items(): K.setdefault(k,{})[r]=c
tot=sum(c[2] for c in T.values()); print('all %.0f ms'%tot)
for k in sorted(K,key=lambda k:-sum(c[2] for c in K[k].values()))[:int(sys.argv[2]) if len(sys.argv)>2 else 22]:
    print('%-12s %6.0f ms |'%(k,sum(c[2] for c in K[k].values())),'  '.join('r%d %.0f ms %d groups %.2f us'%(r,c[2],c[1],1000*c[2]/max(1,c[1])) for r,c in sorted(K[k].items())))
