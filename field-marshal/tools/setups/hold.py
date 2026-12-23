# do setups made from one set of games cover the winning positions of others? args: boxes files.. ; level
import sys
lev=float(sys.argv[1]); files=sys.argv[2:]; sys.argv=['x']
from prog import *
import patterns as pt
B=[];P=collections.defaultdict(list)
for p in files:
    for l in open(p):
        b=json.loads(l)
        for q in ([b] if 'me' in b else [{'pl':b['pl'],'me':o[0],'th':o[1],'w':o[2]} for o in b.get('ok',())]):
            if q['w']<lev-.15: continue
            q['pl']=tuple(q['pl']); B.append(q); P[q['pl']].append(q)
print(len(B),'setups on',len(P),'placements;',len({pt.shape(b) for b in B}),'shapes')
Q=collections.defaultdict(list)
for b in B:
    y,x,y2,x2=b['pl']
def cover(T,H,E,games,name):
    n=c=0; pl=0; hp=hc=0
    for (g,t),v in T.items():
        if g not in games: continue
        a,b=v['f']
        if max(abs(a[0]-b[0]),abs(a[1]-b[1]))>7: continue
        for seat,(x,y) in enumerate(((a,b),(b,a))):
            w=worth(T,g,t,seat)
            if w is None or w<lev-.1: continue
            k=key(x,y,N); n+=1; pl+=tuple(k[:4]) in P; c+=pt.find(P,k,3) is not None
    print('%-40s %6d turns worth %g+; tiles known %.0f%%, covered %.1f%%'%(name,n,lev,100*pl/max(n,1),100*c/max(n,1)))
if __name__=='__main__':
    S=json.load(open('groups.json')); T1,H1,E1=load(); T2,H2,E2=load('ticks-more.jsonl')
    cover(T1,H1,E1,set(E1),'the 420 songbird games (made from)')
    old=set(E1)
    for k,L in S.items(): cover(T2,H2,E2,set(L)-old,k)
