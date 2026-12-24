import sys,bisect,statistics as st
A,B=[sorted([tuple(map(float,l.split())) for l in open(p)],key=lambda x:x[2]) for p in sys.argv[1:3]]
lo,hi=max(A[0][2],B[0][2]),min(A[-1][3],B[-1][3])
def over(a,b,V,S):
    i=bisect.bisect_left(S,a-0.02); t=0
    while i<len(V) and V[i][2]<b:
        t+=max(0,min(b,V[i][3])-max(a,V[i][2])); i+=1
    return t
for V,W,n in ((A,B,'first'),(B,A,'second')):
    S=[x[2] for x in W]; pts=[]; gaps=[]
    for a,b in zip(V,V[1:]):
        if not lo<b[2]<hi: continue
        pts.append((b[3]-b[2],over(b[2],b[3],W,S)))
        if a[3]-b[0]>2e-4 and 2e-5<b[2]-a[3]<5e-3: gaps.append((b[2]-a[3],over(a[3],b[2],W,S)))
    clear=[e for e,o in pts if o==0]; full=[e for e,o in pts if o>0.9*e]; half=[e for e,o in pts if 0.4*e<o<0.6*e]
    f=lambda x:f'{1e6*st.median(x):.0f} us ({len(x)})' if x else '-'
    print(f'{n}: a batch alone on the GPU {f(clear)}, half of it beside another\'s {f(half)}, all of it {f(full)}')
    if gaps: print(f'   batches ready 0.2 ms before their turn, that still began 20 us or more after it: {len(gaps)}; the other search was on the GPU for {100*sum(o for g,o in gaps)/sum(g for g,o in gaps):.0f}% of that wait (it is there {100*sum(x[3]-x[2] for x in W if lo<x[2]<hi)/(hi-lo):.0f}% of all the time)')
