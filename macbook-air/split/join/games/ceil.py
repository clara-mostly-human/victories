# ceil.py FILE...: what refusing by exact costs over the likely tiles could save, with no limit of time, by tiles and limit
import json,sys,math
R=[json.loads(x) for f in sys.argv[1:] for x in open(f) if x.endswith('\n')]
n=len(R); L=sorted(r['lines'] for r in R)
print(n,'hidden turns, lines a turn: middle',L[n//2])
print('the search\'s move gives up at the true place: sum',round(sum(r['true'][0] for r in R)),'hp; 3+ hp on',sum(r['true'][0]>=3 for r in R),'; expected over the likely tiles: sum',round(sum(r['meant'] for r in R)),'hp; 3+ on',sum(r['meant']>=3 for r in R))
full=[r for r in R if len(r['turns'])>1]
print('worked out in full:',len(full),'; best move known at the true place there would save',round(sum(r['true'][0]-min(r['true']) for r in full)))
def ms(l):
    if not l: return '-'
    m=sum(l)/len(l); return f'{m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}'
for tiles in (3,10):
    for m in (0.25,0.5,1,1.5,2,3,6):
        g=[];e=[];hit=[]
        for r in full:
            w=r['weights'][:tiles]; s=sum(w); c=[sum(a*b[i] for a,b in zip(w,r['costs']))/s for i in range(len(r['turns']))]
            best=min(c); ok=[i for i in range(len(c)) if c[i]<best+m-1e-6]; now=max(ok,key=lambda i:r['turns'][i][1])
            if now!=0: g.append(r['true'][0]-r['true'][now]); e.append(c[0]-c[now]); hit.append(r['among'] is not None and r['among']<tiles)
        print(f"tiles {tiles:2} limit {m:4}: changes {len(g):3} ({100*len(g)/n:.1f}%), expected {ms(e)}, at the true place {ms(g)} each, sum {sum(g):+.0f} hp; better {sum(a>.4 for a in g)} worse {sum(a<-.4 for a in g)}; tile looked at: {sum(hit)} with {sum(a for a,h in zip(g,hit) if h):+.0f} hp, not: {len(hit)-sum(hit)} with {sum(a for a,h in zip(g,hit) if not h):+.0f}")
