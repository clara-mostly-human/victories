import sys
from collections import defaultdict
for f in sys.argv[1:]:
    P={};S=defaultdict(dict)
    for l in open(f):
        w=l.split(' | '); h=w[0].split()
        if h[0]=='PLACE': P[int(h[1])]=h[2:]
        if h[0]=='SAID': S[int(h[1])][h[2]]=(int(h[3]),int(h[4]),int(h[5]),float(h[6]),[[(int(a),int(b),float(c)) for a,b,c in (t.split(':') for t in x.split())] for x in w[1:]],h[7:])
    ways=list(next(iter(S.values())))
    print(f.split('/')[-1],len(P),'places',ways)
    for w in ways:
        n=[s[w] for s in S.values() if w in s]
        print(f"  {w}: new lines {sum(x[0] for x in n)/len(n):.0f}, kept {sum(x[1] for x in n)/len(n):.0f}, ms {sum(x[2] for x in n)/len(n):.0f} (max {max(x[2] for x in n)}), value {sum(x[3] for x in n)/len(n):+.4f}")
    for i,a in enumerate(ways):
        for b in ways[i+1:]:
            same=tot=0;dv=0;ov=0
            for s in S.values():
                if a not in s or b not in s: continue
                dv+=abs(s[a][3]-s[b][3])
                for x in range(2):
                    p,q=s[a][4][x],s[b][4][x]
                    if len(p)<2 and len(q)<2: continue
                    tot+=1; same+=p[0][0]==q[0][0]
                    A=sum(t[1] for t in p);B=sum(t[1] for t in q);d={t[0]:t[1]/B for t in q}
                    ov+=sum(min(t[1]/A,d.get(t[0],0)) for t in p)
            print(f"  {a} v {b}: same first turn {same} of {tot}, lines on the same turns {ov/tot:.3f}, value apart {dv/len(S):.4f}")
