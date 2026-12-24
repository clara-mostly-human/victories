# hsum.py FILE...: by setting: how often it changes the move, exact hp saved at the true place, split by whether the true tile was looked at
import json,math,sys,collections
R=[json.loads(l) for f in sys.argv[1:] for l in open(f)]
def ms(l):
    if not l: return '-'
    m=sum(l)/len(l); return f'{m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}'
print(len(R),'hidden turns; the true tile among the places at',collections.Counter('none' if r['among'] is None else '1-3' if r['among']<3 else '4-10' if r['among']<10 else '11+' for r in R))
cost=lambda r,n:(r['gives'][n-1] if len(r['gives'])>=n else None)
both=[min(cost(r,4),cost(r,5)) for r in R if cost(r,5) is not None]
print('the search\'s move gives up at the true place over 4 and 5 ticks: 1.5+ hp on',sum(v>=1.5 for v in both),', 3+ on',sum(v>=3 for v in both),', all together',round(sum(both)))
for k in range(len(R[0]['ways'])):
    w=[(r,r['ways'][k]) for r in R]; c=[(r,x) for r,x in w if x['changed']]
    d=collections.Counter(x['depth'] for _,x in w); f=sorted(x['first'] for _,x in w if x['first'] is not None)
    print(f"tiles {w[0][1]['tiles']} hp {w[0][1]['hp']} step {w[0][1].get('step')} cores {w[0][1].get('cores')} alone {w[0][1].get('alone')}: refused some on {sum(x['refused'] for _,x in w)}, changed {len(c)} ({100*len(c)/len(w):.1f}%); depth {sorted(d.items())}; first word half by {f[len(f)//2] if f else 0:.0f} ms, nine of ten by {f[len(f)*9//10] if f else 0:.0f} ms")
    for name,S in (('all',c),('true tile looked at',[(r,x) for r,x in c if x['true']>0]),('not looked at',[(r,x) for r,x in c if not x['true']>0])):
        o=[]
        for n in (4,5,6):
            v=[r['gives'][n-1]-x['gives'][n-1] for r,x in S if len(r['gives'])>=n]; o.append(f"{n} ticks {ms(v)} (sum {sum(v):+.0f}, better {sum(a>.5 for a in v)}, worse {sum(a<-.5 for a in v)})")
        print(f"   {name}: {len(S)}; "+'; '.join(o))
