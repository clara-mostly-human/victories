# how well 330,000 lines (batches at once, and fuller ones) agree with 900,000 lines of either kind
import sys
def load(f):
    P={}
    for l in open(f):
        if not l.startswith('SAID'): continue
        h,*x=l.rstrip('\n').split('|'); h=h.split()
        s=[]
        for y in x:
            t=[a.split(':') for a in y.split() if a.count(':')==2]; tot=sum(int(a[1]) for a in t) or 1
            s.append(({a[0]:int(a[1])/tot for a in t},t[0][0] if t else None,{a[0]:float(a[2]) for a in t}))
        P[(int(h[1]),h[2][:7])]=(float(h[6]),s,int(h[5]))
    return P
for m in ('columns-21','pillars-21'):
    A,B=load(m+'-0.txt'),load(m+'-512.txt')
    for rn,R in (('900k at once',A),('900k 512',B)):
        for n,S in (('330k at once',A),('330k 512',B)):
            same=k=0; ov=[]; dv=[]
            for (p,w),v in S.items():
                if w!='g330000' or (p,'g900000') not in R: continue
                r=R[(p,'g900000')]; dv.append(abs(v[0]-r[0]))
                for x,y in zip(v[1],r[1]):
                    if len(x[0])<2 or not y[0]: continue
                    k+=1; same+=x[1]==y[1]; ov.append(sum(min(x[0].get(a,0),y[0].get(a,0)) for a in x[0]))
            print(f'{m} {n} against {rn}: same first turn {same}/{k}, visits shared {sum(ov)/k:.3f}, value apart {sum(dv)/len(dv):.4f}')
    print(m,'ms for 330k:',[sum(v[2] for (p,w),v in S.items() if w=='g330000')//24 for S in (A,B)])
