import sys
def load(p):
    t={}
    for l in open(p):
        f=l.split()
        if len(f)<5: continue
        k=f[0]; d=int(f[2]); lo,hi=float(f[3]),float(f[4])
        if k in t: 
            a=t[k]; t[k]=(d,max(a[1],lo),min(a[2],hi)) if a[0]==d else a
            if a[0]!=d: print('two depths',k,a,d)
        else: t[k]=(d,lo,hi)
        k2=f[1]
        if k2 not in t: t[k2]=(d,-hi,-lo)
    return t
a,b=load(sys.argv[1]),load(sys.argv[2])
both=0; bad={}
for k in a.keys()&b.keys():
    x,y=a[k],b[k]
    both+=1
    if x[1]>y[2]+3e-5 or y[1]>x[2]+3e-5: bad.setdefault(x[0],[]).append((k,x,y))
print(len(a),len(b),both,{d:len(v) for d,v in bad.items()})
for d in bad:
    for q in sorted(bad[d],key=lambda q:-abs(q[1][1]-q[2][1]))[:12]: print(q)
