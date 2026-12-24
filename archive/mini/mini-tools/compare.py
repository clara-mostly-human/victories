# what rating a version's games amount to against the opponents it met: compare.py [name:version:since_ms ...]
import sqlite3,math,collections,sys
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
CLEAN=1797959580000
P={'win':1,'draw':.5,'loss':0}
def rows(b,v,since): return c.execute("SELECT opponent,opponent_rating,result,map FROM matches WHERE bot=? AND version=? AND result IS NOT NULL AND voided=0 AND started_ms>=?",(b,v,max(since,CLEAN))).fetchall()
def perf(r):
    r=[x for x in r if x[1]]; s=sum(P[x[2]] for x in r)
    if not r or s in(0,len(r)): return None
    E=lambda R:sum(1/(1+10**((x[1]-R)/400)) for x in r)
    lo,hi=1000,4500
    for _ in range(60):
        m=(lo+hi)/2
        if E(m)<s: lo=m
        else: hi=m
    p=[1/(1+10**((x[1]-lo)/400)) for x in r]; se=400/math.log(10)/math.sqrt(sum(q*(1-q) for q in p))
    return round(lo),round(se),'n',len(r),'avg opp',round(sum(x[1] for x in r)/len(r))
def rec(r): k=collections.Counter(x[2] for x in r); return '%d-%d-%d'%(k['win'],k['loss'],k['draw'])
for a in sys.argv[1:]:
    b,v,s=a.split(':'); r=rows(b,v,int(s)); ns=[x for x in r if 'bird' not in x[0]]
    print(b,v,rec(r),perf(r),'| no songbirds',rec(ns),perf(ns),'|',{m:rec([x for x in r if x[3].startswith(m)]) for m in('arena','columns','pillars')})
