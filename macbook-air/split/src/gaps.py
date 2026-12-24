import sys,statistics as st
for p in sys.argv[1:]:
    v=sorted([tuple(map(float,l.split())) for l in open(p)],key=lambda x:x[2]); v=[x for x in v if x[2]>0]
    q=[];late=[];fresh=[]
    for a,b in zip(v,v[1:]):
        ahead=a[3]-b[0]   # how long before the end of the one before it was handed over
        gap=b[2]-a[3]
        if gap>0.005: continue
        if ahead>0: q.append((ahead,gap))
        else: fresh.append(b[2]-b[0])
    f=lambda x: ' '.join(f'{1e6*y:.0f}' for y in (st.quantiles(x,n=10)[0],st.median(x),st.quantiles(x,n=10)[8]))
    print(p,'handed over while the one before still ran:',len(q),'; gap on the GPU between them (us; 10%, middle, 90%):',f([g for _,g in q]))
    for lo,hi in ((0,5e-5),(5e-5,1e-4),(1e-4,2e-4),(2e-4,1)):
        z=[g for a,g in q if lo<=a<hi]
        if len(z)>20: print(f'    {1e6*lo:.0f} to {1e6*hi:.0f} us before its end: {len(z)}, gap',f(z))
    if len(fresh)>20: print('    handed over with the GPU idle:',len(fresh),'; to its start',f(fresh))
