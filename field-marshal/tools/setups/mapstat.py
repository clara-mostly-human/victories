# a map's games: where songbird's hp and ours came from, setups reached and taken by program. args: MAP answers..
import sys
from mk import *
M=sys.argv[1]; N=5; K={}; W={}
for l in open(f'keys-{M}.jsonl'):
    v=json.loads(l); K[v['id']]=tuple(v['k'])
for p in sys.argv[2:]:
    for l in open(p):
        v=json.loads(l)
        if 'rows' in v:
            r=[x['worth'] for x in v['rows'] if x.get('d')==3 and 'worth' in x]
            if r: W[K[v['g']]]=r[0]
        elif v['d']==3 and v['hi']-v['lo']<1: W[K[v['game']]]=(v['lo']+v['hi'])/2
T,H,E=load(f'ticks-{M}.jsonl'); S=json.load(open(f'groups-{M}.json')); by=collections.defaultdict(list)
for g,t in T: by[g].append(t)
def worth(g,t,seat):
    v=T.get((g,t))
    if not v: return None
    a,b=v['f']; ka,kb=key(a,b,N),key(b,a,N); w=W.get(min(ka,kb)); return None if w is None else w if seat==(0 if ka<=kb else 1) else -w
G=S['songbird v us']; n=len(G); tot=[0,0]; c5=[0,0]; c12=[0,0]; kinds=[collections.Counter(),collections.Counter()]
for g in G:
    s=sb(E[g])
    for h in H[g]:
        if not h['by']: continue
        who=0 if h['by']-1==s else 1; tot[who]+=h['hp']; kinds[who][h['what']]+=h['hp']; w=worth(g,h['at'],h['by']-1)
        if w is not None: c5[who]+=h['hp']*(w>=4.9); c12[who]+=h['hp']*(w>=11.9)
print(M,n,'songbird games, songbird ahead in',sum(E[g]['hp'][sb(E[g])]>E[g]['hp'][1-sb(E[g])] for g in G),'; solved',len(W))
for who in (0,1): print(['songbird on us','we on songbird'][who],'%.1f hp a game;'%(tot[who]/n),'from positions worth 5+: %.0f%%, 12+: %.0f%%'%(100*c5[who]/tot[who],100*c12[who]/tot[who]),{k:round(v/n,1) for k,v in kinds[who].items()})
def runs(g,seat,least):
    hs=[h for h in H[g] if h['by']]; free=-1; o=[]
    for t in sorted(by[g]):
        if t<free or not T[(g,t)]['saw']: continue
        w=worth(g,t,seat)
        if w is None or w<least: continue
        free=t+3; o.append((w,sum(h['hp']*(1 if h['by']-1==seat else -1) for h in hs if t<=h['at']<=t+2)))
    return o
def show(name,L,least):
    z=[runs(g,s,least) for g,s in L]; w=[sum(x[0] for x in q) for q in z]; k=[sum(x[1] for x in q) for q in z]; m=len(L); r=sum(k)/max(1,sum(w)); e=1.96*(sum((a-r*b)**2 for a,b in zip(k,w)))**.5/max(1,sum(w)); q=[x for y in z for x in y]
    print('  %-34s %3d games: %.1f a game worth %.0f, took %.0f = %.0f%% ±%.0f, nothing in %.0f%%'%(name,m,len(q)/m,sum(w)/m,sum(k)/m,100*r,100*e,100*sum(x[1]<=0 for x in q)/max(1,len(q))))
for least in (4.9,11.9):
    print(' setups worth',round(least)); show('songbird v us',[(g,sb(E[g])) for g in G],least); show('we v songbird',[(g,1-sb(E[g])) for g in G],least)
    for k,L in S.items():
        if k=='songbird v us' or not L: continue
        nm=k.split('/')[0]; show(k,[(g,E[g]['bots'].index(nm)) for g in L],least)
