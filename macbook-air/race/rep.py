# rep.py DUMP: how often two-tick games are worked out again
import sys,collections
seen={}; n=0; again=collections.Counter(); per=collections.Counter()
for l in open(sys.argv[1]):
    a=l.split()
    if a[2]!='2': continue
    n+=1; k=a[0]; lo,hi=float(a[3]),float(a[4]); ex=hi-lo<1e-6
    if k in seen:
        w=seen[k]; again[('exact' if w else 'bound','exact' if ex else 'bound')]+=1
        seen[k]=w or ex
    else: seen[k]=ex
    per[k]+=1
print(n,'results of',len(seen),'games;',dict(again)); 
c=collections.Counter(min(v,10) for v in per.values()); print(sorted(c.items()))
