import re,sys
src=open('/Users/me/Projects/victris/accel/gpu-last/field-marshal/crates/gpu/src/last.rs').read()
K=re.findall(r'"([^"]+)"',src[src.index('const KERNELS'):src.index('pub(crate) const fn kernel')])
f=sys.argv[1]
r=[(m.group(1),float(m.group(2)),int(m.group(3))) for m in re.finditer(r'^\s*(\S+)\s+([\d.]+) ms\s+(\d+) runs',open(f).read(),re.M)]
if not r:
    l=[x for x in open(f) if x.startswith('PROF')][-1].split()[2:]
    r=[(K[int(a)],float(b),int(c)) for a,b,c in (x.split(':') for x in l)]
base=float(sys.argv[2]) if len(sys.argv)>2 else 1.55e-3
last={'last_bodies','last_shots','last_bounds','miss_groups','ones_same','ones_groups','sides_need','need_groups','sides_bodies','ones_make','ends_groups','sides_shots','sides_put','ones_turns','turns_groups','last_alone','last_pairs','hard_groups','ones_put','mixed_groups','ones_mixed','cells_fill'}
r=[(b-base*c,k,c) for k,b,c in r]; tot=sum(x[0] for x in r); lt=sum(x[0] for x in r if x[1].rstrip('@') in last)
print(f'total {tot:.0f} ms, last tick {lt:.0f} ms = {100*lt/tot:.1f}%')
for ms,k,c in sorted(r,reverse=True)[:26]: print(f'{k:16s}{ms:8.0f} ms {100*ms/tot:5.1f}%  {c} runs, {ms/c*1000:7.1f} us each', '*' if k.rstrip('@') in last else '')
