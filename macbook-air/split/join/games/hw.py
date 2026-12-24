# python3 -I hw.py FILE...: what the playbooks of hiddenworth are worth against the first one, a hidden turn, 95% intervals over whole games
import json,sys,random,collections
P=[json.loads(l) for f in sys.argv[1:] if not f.startswith('-') for l in open(f) if l[0]=='{']
S=[p for p in P if p['books'][0]['note'].startswith('pv')]; n=len(S[0]['books']); G=sorted({p['game'] for p in S})
print(len(P),'hidden turns of',len({p['game'] for p in P}),'games;',len(S),'searched,',collections.Counter(b['note'] for p in S for b in p['books'][-1:]).most_common(4),'lines',[round(sorted(p['books'][i]['lines'] for p in S)[len(S)//2]) for i in range(n)])
def ci(f):
    by=collections.defaultdict(list)
    for p in S: by[p['game']].append(p)
    r=random.Random(3); v=[]
    for _ in range(600):
        s=[p for g in r.choices(G,k=len(G)) for p in by[g]]; v.append(f(s))
    v.sort(); return f(S),v[15],v[584]
W=lambda p,i:p['books'][i]['worth'] if p['books'][i]['worth'] is not None else 0.0
def C(p,i,k=None):  # hp given up on the true position over the deepest ticks solved (or k), at most 40
    c=p['books'][i]['gives']
    if not c: return 0.0
    return min(c[-1] if k is None else c[min(k,len(c)-1)],40)
deep=collections.Counter(len(p['books'][0]['gives'])+2 for p in S if p['books'][0]['worth'] is not None)
print('solved for ticks:',dict(sorted(deep.items())))
for i in range(1,n):
    d=sum(p['books'][i]['turn']!=p['books'][0]['turn'] for p in S)
    print(f'book {i}: {d} of {len(S)} turns differ from book 0; worth a turn %+.5f [%+.5f, %+.5f]'%ci(lambda s:sum(W(p,i)-W(p,0) for p in s)/len(s)),'; hp given up a turn %+.3f [%+.3f, %+.3f]'%ci(lambda s:sum(C(p,i)-C(p,0) for p in s)/len(s)))
m=lambda f,p:(f(p,0)+f(p,1))/2
for i in range(2,n):
    print(f'book {i} against the mean of 0 and 1: worth a turn %+.5f [%+.5f, %+.5f]'%ci(lambda s:sum(W(p,i)-m(W,p) for p in s)/len(s)),'; hp given up a turn %+.3f [%+.3f, %+.3f]'%ci(lambda s:sum(C(p,i)-m(C,p) for p in s)/len(s)))
for i in range(n): print(f'book {i}: where turns differ, gives up 8 hp or more {sum(C(p,i)>=8 for p in S)} times, 15 or more {sum(C(p,i)>=15 for p in S)}, together {sum(C(p,i) for p in S):.0f} hp')
if '-v' in sys.argv:
    for p in sorted((p for p in S if p['books'][0]['worth'] is not None),key=lambda p:-abs(W(p,2)-m(W,p)))[:15]:
        print(p['game'],p['tick'],p['map'],'since',p['since'],'at',p['at'],'hp',p['hp'],'|',[(json.dumps(b['turn']).replace('"',''),round(b['worth'],3),b['gives']) for b in p['books']])
