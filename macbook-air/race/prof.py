# prof.py TAG: the last PROF line of a run (VLAST_PROF=n): each kernel's time, runs, items (VLAST_ALONE=1), us a run and ns an item
import sys,re,os
b='/Users/me/Projects/victris/'
t=open(b+'air-gpu/field-marshal/crates/gpu/src/last.rs').read(); t=t[t.index('const KERNELS'):]; t=t[t.index('= [')+2:t.index('];')]
K=re.findall(r'"([^"]*)"',t)
L=[l for l in open(b+'race/runs/%s.err'%sys.argv[1],errors='replace') if l.startswith('PROF')]
r=[]
for x in L[-1].split()[2:]:
    p=x.split(':'); r.append((K[int(p[0])],float(p[1]),int(p[2]),int(p[3]) if len(p)>3 else 0))
print(L[-1].split()[1],'trips; all',round(sum(x[1] for x in r)),'ms')
for n,ms,runs,items in sorted(r,key=lambda x:-x[1]): print('%-14s %8.1f ms %7d runs %7.1f us a run %10d items %7.1f a run %8.0f ns an item'%(n,ms,runs,1e3*ms/runs,items,items/runs,1e6*ms/max(items,1)))
