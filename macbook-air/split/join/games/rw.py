# python3 -I rw.py FILE...: hiddenworth with `real`: the playbooks against the mean of 0 and 1 (the same playbook twice), 95% over whole games
import json,sys,random,collections
P=[json.loads(l) for f in sys.argv[1:] if not f.startswith('-') for l in open(f) if l.startswith('{') and l.endswith('}\n')]
P=[p for p in P if p['books'][0]['note'].startswith('pv')]
def ci(S,f):
    by=collections.defaultdict(list); [by[p['game']].append(p) for p in S]; G=list(by); r=random.Random(3); v=[]
    for _ in range(500):
        s=[p for g in r.choices(G,k=len(G)) for p in by[g]]; v.append(sum(f(p) for p in s)/len(s))
    v.sort(); return sum(map(f,S))/len(S),v[12],v[487]
N=lambda b:b['worth'] or 0.0
def R(b):   # hp lead won over the last two horizons solved, the mean of them (a hit can land and be paid back a tick later)
    l=b.get('real')
    return 0.0 if not l else sum(l[-2:])/len(l[-2:])
def E(b): c=b['gives']; return -min(c[-1],40) if c else 0.0
for name,S in (('in sight',[p for p in P if p['since']==0]),('out of sight',[p for p in P if p['since']>0])):
    if not S: continue
    n=len(S[0]['books']); print(f"{name}: {len(S)} turns of {len({p['game'] for p in S})} games, lines",[sorted(p['books'][i]['lines'] for p in S)[len(S)//2] for i in range(n)])
    for i in range(1,n):
        base=(lambda f,p:f(p['books'][0])) if i==1 else (lambda f,p:(f(p['books'][0])+f(p['books'][1]))/2)
        d=sum(p['books'][i]['turn']!=p['books'][0]['turn'] for p in S)
        print(f'  book {i}, {d} turns differ from book 0. A turn: value %+.4f [%+.4f, %+.4f]'%ci(S,lambda p:N(p['books'][i])-base(N,p)),'| hp lead after the true answer %+.3f [%+.3f, %+.3f]'%ci(S,lambda p:R(p['books'][i])-base(R,p)),'| hp against best play %+.3f [%+.3f, %+.3f]'%ci(S,lambda p:E(p['books'][i])-base(E,p)))
