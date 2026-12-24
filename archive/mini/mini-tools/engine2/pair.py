import re,random,statistics as st
src=open('live.py').read().split("if len(sys.argv)>1:")[0].replace("out[b,k]=x","out[b,k]=x; ALL.setdefault(b,[]).extend((gm,k,f/base[m]) for t,m,f,u,gm in T if m in base for a,z,q in W if q==k and a<=t<=z)").replace("out={}","out={}; ALL={}")
exec(src)
random.seed(1)
def boot(P,k):
    by={}
    for b,g,q,v in P: by.setdefault((b,g),[]).append((q,v))
    K=list(by); r=[]
    for _ in range(3000):
        s=[by[random.choice(K)] for _ in K]; a=[v for x in s for q,v in x if q==k]; c=[v for x in s for q,v in x if q=='pause']
        if a and c: r.append(st.mean(a)/st.mean(c))
    r.sort(); return r[len(r)//20],r[-len(r)//20]
for b in list(ALL)+['all five']:
    P=[(c,)+y for c in ALL for y in ALL[c] if b in(c,'all five')]
    for k in('spare 1','spare 2'):
        a=[v for _,_,q,v in P if q==k]; c=[v for _,_,q,v in P if q=='pause']
        lo,hi=boot(P,k); print(f"{b:15} {k}: {st.mean(a)/st.mean(c):.2f} of its pauses, 90% between {lo:.2f} and {hi:.2f}")
