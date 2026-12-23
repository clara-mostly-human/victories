# the first count: setups, positions each stands for, share of songbird's hp on us they account for. args: least hp, files
import sys
lev=float(sys.argv[1]); files=sys.argv[2:]; sys.argv=['x']
from prog import *
import patterns as pt
P=collections.defaultdict(list); SH=collections.Counter()
for p in files:
    for l in open(p):
        b=json.loads(l)
        if 'stat' in b: continue
        for q in ([b] if 'me' in b else [{'pl':b['pl'],'me':o[0],'th':o[1],'w':o[2]} for o in b['ok']]):
            if q['w']<lev-.15: continue
            q['pl']=tuple(q['pl']); q['s']=pt.shape(q); P[q['pl']].append(q); SH[q['s']]+=1
n=sum(map(len,P.values())); print(n,'setups on',len(P),'placements,',len(SH),'shapes')
R=[2,12,6,12,14]
def size(q):
    m,t=q['me'],q['th']; r=1
    for i,k in enumerate(R): r*=min(m[i+2]+1,k); r*=k if t[i+2]==0 else max(k-t[i+2],1) if t[i+2]<8 else max(k-3,1)
    return r*(1 if m[7] else 2)*(2 if t[7] else 1)
import statistics as st
z=[size(q) for L in P.values() for q in L]; print('positions a setup stands for: middle %d, mean %.3g'%(st.median(z),sum(z)/len(z)))
def match(k): 
    pl,me,th=pt.split(k,3); return [b for b in P.get(pl,()) if pt.inside(me,th,b['me'],b['th'])]
T,H,E=load(); hp=[0,0]; cov=[0,0]; by=[collections.Counter(),collections.Counter()]; turns=[0,0]; tc=[0,0]
memo={}
def m2(k):
    if k not in memo: memo[k]=match(k)
    return memo[k]
for g in H:
    s=sb(E[g])
    for h in H[g]:
        if not h['by']: continue
        who=0 if h['by']-1==s else 1; hp[who]+=h['hp']; v=T.get((g,h['at']))
        if not v: continue
        a,b=v['f'][h['by']-1],v['f'][h['on']-1]
        if max(abs(a[0]-b[0]),abs(a[1]-b[1]))>7: continue
        r=m2(key(a,b,N))
        if r: cov[who]+=h['hp']; by[who][max(r,key=lambda q:SH[q['s']])['s']]+=h['hp']
for who in (0,1):
    c=[x for _,x in by[who].most_common()]; t=sum(c)
    f=lambda q:next((i+1 for i in range(len(c)) if sum(c[:i+1])>=q*t),0)
    print(['songbird on us','we on songbird'][who],'hp a game %.1f, from a setup %.0f%%'%(hp[who]/len(E),100*cov[who]/hp[who]),'; shapes used',len(c),', half of it from',f(.5),', 80% from',f(.8))
u=collections.Counter()
for (g,t),v in T.items():
    a,b=v['f']
    if max(abs(a[0]-b[0]),abs(a[1]-b[1]))>7: continue
    for x,y in ((a,b),(b,a)):
        for q in {q['s'] for q in m2(key(x,y,N))}: u[q]+=1
c=u.most_common(); print('played turns a shape was on: used at all',len(c),'; top',[x for _,x in c[:6]],'; middle',c[len(c)//2][1])
for s,x in c[:12]: print('  ',x,'turns, apart',s[0],'worth',s[3],'|',pt.words({'me':s[1],'th':s[2]}))
