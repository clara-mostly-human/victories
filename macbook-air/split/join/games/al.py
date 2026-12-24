# al.py: the rule as it is against the one with every number of ticks from 4 on by itself, turn by turn; hp saved at the true tile by ticks
import json,glob,math,collections
R=[json.loads(l) for f in sorted(glob.glob('hra-*.w?')) for l in open(f) if l.endswith('\n')]
def ms(l):
    if not l: return '-'
    m=sum(l)/len(l); return f'{m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}, sum {sum(l):+.0f}'
print(len(R),'hidden turns of',len({r['game'] for r in R}),'games')
for k in range(len(R[0]['ways'])):
    w=[(r,r['ways'][k]) for r in R]; ch=[x for x in w if x[1]['changed']]
    print('alone',w[0][1]['alone'],'depth',sorted(collections.Counter(x[1]['depth'] for x in w).items()),'refused some',sum(x[1]['refused'] for x in w),'changed',len(ch))
    for d in (4,5,6):
        l=[x[0]['gives'][d-1]-x[1]['gives'][d-1] for x in ch if len(x[1]['gives'])>=d]
        print(f'   over {d} ticks, {len(l)} moves: {ms(l)}; better {sum(v>.4 for v in l)} worse {sum(v<-.4 for v in l)}')
    print('   ',[(x[0]['game'][:8],x[0]['tick'],x[0]['since'],[round(a-b,1) for a,b in zip(x[0]['gives'],x[1]['gives'])][3:]) for x in ch])
