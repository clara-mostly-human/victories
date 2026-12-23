# real positions worth 12+ at 3 ticks: what are they worth 4 and 5 ticks ahead? by what the winner has and the other has
import sys
from prog import *
R=[]; seen=set()
for p in glob.glob('r4/a--00set*'):
    for l in open(p):
        try: v=json.loads(l)
        except: continue
        d={r['d']:r['worth'] for r in v['rows'] if 'worth' in r}
        if 3 not in d or abs(d[3])<11.9 or 4 not in d or v['g'] in seen: continue
        seen.add(v['g']); f=v['state']['fighters']; s=0 if d[3]>0 else 1; R.append((f[s],f[1-s],{k:x*(1 if s==0 else -1) for k,x in d.items()},v['state'].get('tick',30)))
print(len(R))
def line(n,q):
    if len(q)<15: return
    a5=[d for *_,d,_ in q if 5 in d]
    print('%-46s %5d: at 3 %.1f, at 4 %.1f (lost half or more %.0f%%)'%(n,len(q),sum(d[3] for *_,d,_ in q)/len(q),sum(d[4] for *_,d,_ in q)/len(q),100*sum(d[4]<d[3]/2 for *_,d,_ in q)/len(q)),'| solved to 5: %d, at 3 %.1f, at 4 %.1f, at 5 %.1f, lost half or more %.0f%%'%(len(a5),sum(d[3] for d in a5)/len(a5),sum(d[4] for d in a5)/len(a5),sum(d[5] for d in a5)/len(a5),100*sum(d[5]<d[3]/2 for d in a5)/len(a5)) if a5 else '')
line('all',R)
c=lambda f,k:f['cooldowns'][k]
line('they have gun ready within 1',[r for r in R if c(r[1],'ranged')<=1]); line('they have no gun for 3+',[r for r in R if c(r[1],'ranged')>=3])
line('they have the power-up',[r for r in R if r[1]['buffs']]); line('they have push ready within 1',[r for r in R if c(r[1],'repulsor')<=1])
line('we have the power-up',[r for r in R if r[0]['buffs']])
line('they stunned or just dashed',[r for r in R if r[1]['state']!='idle'])
