import sys
def load(f):
    P={}
    for l in open(f):
        if not l.startswith('SAID'): continue
        h,*x=l.rstrip('\n').split('|'); h=h.split(); s=[]
        for y in x:
            t=[a.split(':') for a in y.split() if a.count(':')==2]; tot=sum(int(a[1]) for a in t) or 1
            s.append(({a[0]:int(a[1])/tot for a in t},t[0][0] if t else None))
        P[(int(h[1]),h[2])]=(float(h[6]),s,int(h[5]))
    return P
tot={}
for m in ('columns-21','pillars-21'):
    P=load(m+'.txt'); W=sorted({w for _,w in P})
    small=[w for w in W if w.startswith('g33')]; big=[w for w in W if w.startswith('g9')]
    for r in big:
        for w in small+[b for b in big if b!=r]:
            same=k=0; ov=[]; dv=[]
            for (p,x),v in P.items():
                if x!=w or (p,r) not in P: continue
                q=P[(p,r)]; dv.append(abs(v[0]-q[0]))
                for a,b in zip(v[1],q[1]):
                    if len(a[0])<2 or not b[0]: continue
                    k+=1; same+=a[1]==b[1]; ov.append(sum(min(a[0].get(i,0),b[0].get(i,0)) for i in a[0]))
            print(f'{m} {w} against {r}: same first turn {same}/{k}, visits shared {sum(ov)/k:.3f}, value apart {sum(dv)/len(dv):.4f}')
            t=tot.setdefault(w,[0,0,0,0,0]); t[0]+=same; t[1]+=k; t[2]+=sum(ov); t[3]+=sum(dv); t[4]+=len(dv)
for w,t in tot.items(): print('ALL',w,f'{t[0]}/{t[1]}, shared {t[2]/t[1]:.3f}, value apart {t[3]/t[4]:.4f}')
