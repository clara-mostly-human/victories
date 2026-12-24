# share.py LOG..: what batches of one or two searches did on the GPU: length, waiting before the start, and how much of the time two ran at once
import sys,bisect,statistics as st
L={p:[tuple(map(float,l.split())) for l in open(p)] for p in sys.argv[1:]}
L={p:[x for x in v if x[2]>0] for p,v in L.items()}
t0=max(min(x[2] for x in v) for v in L.values()); t1=min(max(x[3] for x in v) for v in L.values())
def union(iv):
    out=[]
    for a,b in sorted(iv):
        if out and a<=out[-1][1]: out[-1][1]=max(out[-1][1],b)
        else: out.append([a,b])
    return out
def total(u): return sum(b-a for a,b in u)
U={}
for p,v in L.items():
    v=sorted([x for x in v if x[2]>=t0 and x[3]<=t1],key=lambda x:x[2]); n=len(v)
    if n<10: print(p,'too few in common'); continue
    ex=[x[3]-x[2] for x in v]; wait=[x[2]-max(x[0],v[i-1][3] if i else 0) for i,x in enumerate(v)]
    U[p]=union([(x[2],x[3]) for x in v])
    print(f"{p}: {n} batches in {t1-t0:.1f} s; on the GPU {1e6*st.median(ex):.0f} us each in the middle ({1e6*sum(ex)/n:.0f} on average), {100*total(U[p])/(t1-t0):.0f}% of the time; from when it could start to its start {1e6*st.median(wait):.0f} us in the middle, {1e6*sum(wait)/n:.0f} on average; seen {1e6*st.median([x[4]-x[3] for x in v]):.0f} us after its end")
if len(U)==2:
    a,b=U.values(); both=total(a)+total(b)-total(union([tuple(x) for x in a]+[tuple(x) for x in b]))
    print(f"both had a batch on the GPU {100*both/(t1-t0):.0f}% of the time, one or the other {100*(total(a)+total(b)-both)/(t1-t0):.0f}%")
