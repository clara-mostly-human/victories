# pr.py RUN: the last PROF line, by name
import re,sys
src=open('/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src/last.rs').read()
names=re.findall(r'"([^"]+)"',src[src.index('const KERNELS'):src.index('];',src.index('const KERNELS'))])
ls=[l for l in open(f'runs/{sys.argv[1]}.err') if l.startswith('PROF')]
def rd(l): return {int(a):(float(b),int(c)) for a,b,c in (x.split(':') for x in l.split()[2:])}
a=rd(ls[-1]); b=rd(ls[int(sys.argv[2])]) if len(sys.argv)>2 else {}
d={k:(v[0]-b.get(k,(0,0))[0],v[1]-b.get(k,(0,0))[1]) for k,v in a.items()}
t=sum(v[0] for v in d.values()); print(f'{len(ls)} lines, {t:.0f} ms')
for k,v in sorted(d.items(),key=lambda q:-q[1][0])[:24]:
    if v[1]: print(f'{names[k]:16} {v[0]:8.1f} ms {100*v[0]/t:5.1f}% {v[1]:6} runs {v[0]/v[1]:.3f}')
