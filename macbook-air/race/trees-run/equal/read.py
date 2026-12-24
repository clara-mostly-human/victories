import glob,re,sys
def load(f,P):
    m=re.match(r'.*/(\w+-21)-',f)[1]
    for l in open(f):
        if not l.startswith('SAID'): continue
        h,*x=l.rstrip('\n').split('|'); h=h.split(); s=[]
        for y in x:
            t=[a.split(':') for a in y.split() if a.count(':')==2]; tot=sum(int(a[1]) for a in t) or 1
            s.append(({a[0]:int(a[1])/tot for a in t},t[0][0] if t else None))
        P[(m,int(h[1]),h[2])]=(float(h[6]),s,int(h[5]))
P={}
for f in glob.glob(sys.argv[1]+'/*-21-*.txt'): load(f,P)
places=sorted({k[:2] for k in P}); W=sorted({k[2] for k in P}); big=[w for w in W if w.startswith('g16')]; small=[w for w in W if w not in big]
print(len(places),'positions',W)
only=[0,0]
for w in small+big[:1]:
    for r in big:
        if r==w: continue
        for m in ('columns-21','pillars-21','all'):
            k=same=0; ov=[]; dv=[]
            for p in places:
                if m!='all' and p[0]!=m or (*p,w) not in P or (*p,r) not in P: continue
                a,b=P[(*p,w)],P[(*p,r)]; dv.append(abs(a[0]-b[0]))
                for x,y in zip(a[1],b[1]):
                    if len(x[0])<2 or not y[0]: continue
                    k+=1; same+=x[1]==y[1]; ov.append(sum(min(x[0].get(i,0),y[0].get(i,0)) for i in x[0]))
            if k: print(w,'against',r,m,f'{same}/{k} shared {sum(ov)/k:.3f} value {sum(dv)/len(dv):.4f}')
if len(small)==2:
    a=b=n=0
    for p in places:
        if any((*p,w) not in P for w in W): continue
        for i in range(2):
            y=[P[(*p,w)][1][i] for w in small]; z=[P[(*p,r)][1][i][1] for r in big]
            if len(y[0][0])<2: continue
            if z[0]==z[1]:
                n+=1; a+=y[0][1]==z[0]!=y[1][1]; b+=y[1][1]==z[0]!=y[0][1]
    print('where both long searches say the same:',n,'| only',small[0],'agrees',a,'| only',small[1],'agrees',b)
