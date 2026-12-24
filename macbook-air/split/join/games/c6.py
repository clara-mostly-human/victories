# c6.py: the changes possible with no limit of time (by 5 ticks, by 4), solved exactly at the true tile over 4, 5 and 6 ticks
import json,glob,math
R=[json.loads(l) for f in glob.glob('ceil6.g?') for l in open(f) if l.endswith('\n')]
def ms(l):
    if not l: return '-'
    m=sum(l)/len(l); return f'{m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}, sum {sum(l):+.0f}; better {sum(v>.4 for v in l)} worse {sum(v<-.4 for v in l)}'
g=lambda r,n:next((u['gives_up'] for u in r['by'] if u['ticks']==n),None)
for name in ('five','four'):
    q=[r for r in R if r['game'].endswith(name)]
    print(name,len(q),'graded')
    for n in (3,4,5,6): print('  over',n,'ticks:',len([1 for r in q if g(r,n)]),ms([g(r,n)[0]-g(r,n)[1] for r in q if g(r,n)]))
    s=[r for r in q if g(r,6)]; print('  the same moves, those with 6 ticks: over 4',ms([g(r,4)[0]-g(r,4)[1] for r in s]),'| over 5',ms([g(r,5)[0]-g(r,5)[1] for r in s]))
