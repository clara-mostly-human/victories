# dep.py FILE...: which numbers of ticks to go by: refusals by the costs over 4 ticks alone, 3 and 4, 4 and 5, 5 alone; true cost: the lesser of 4 and 5
import json,sys,math
R=[json.loads(x) for f in sys.argv[1:] for x in open(f) if x.endswith('\n')]; R=[r for r in R if len(r['turns'])>1]
print(len(R),'turns worked out in full')
by={'3 and 4':lambda c:min(c[0],c[1]),'4 alone':lambda c:c[1],'4 and 5':lambda c:min(c[1],c[2]),'5 alone':lambda c:c[2],'mean of 4 and 5':lambda c:(c[1]+c[2])/2}
def one(r,f,m,tiles=3):
    w=r['weights'][:tiles]; s=sum(w); c=[sum(a*f(b[i]) for a,b in zip(w,r['costs']))/s for i in range(len(r['turns']))]
    ok=[i for i in range(len(c)) if c[i]<min(c)+m-1e-6]; return max(ok,key=lambda i:r['turns'][i][1])
if __name__=='__main__':
    for n,f in by.items():
        for m in (0.5,1,1.5,3):
            g=[]
            for r in R:
                i=one(r,f,m)
                if i: g.append([r['true'][0][k]-r['true'][i][k] for k in (1,2)]+[min(r['true'][0][1:])-min(r['true'][i][1:])])
            print(f"{n:16} limit {m}: {len(g):3} changes; saved over 4 ticks {sum(a[0] for a in g):+.0f}, over 5 {sum(a[1] for a in g):+.0f}, lesser of both {sum(a[2] for a in g):+.0f}; worse {sum(a[2]<-.4 for a in g)}")
