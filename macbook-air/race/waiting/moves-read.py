# main against waiting at equal lines: same first move as each long search (old program, one tree without and with groups), and value differences
import glob,re,sys
W=sys.argv[1] if len(sys.argv)>1 else 'g850000f512t8'
def rd(fs,key):
    P={}
    for f in fs:
        m=re.search(r'(\w+-21)-',f.split('/')[-1].replace('main-','').replace('waiting-',''))[1]
        for l in open(f):
            if l.startswith('SAID'):
                h,*x=l.rstrip('\n').split('|'); h=h.split(); s=[]
                for y in x:
                    t=[a.split(':') for a in y.split()]; tot=sum(int(a[1]) for a in t) or 1; s.append(({a[0]:int(a[1])/tot for a in t},t[0][0] if t else None))
                P[(m,int(h[1]),key or h[2])]=(float(h[6]),s,int(h[5]))
    return P
D='/Users/me/Projects/victris/race/'
P=rd(glob.glob(D+'trees-run/equal/*-21-*.txt'),None)
for v in ('main','waiting'): P.update(rd(glob.glob(D+f'waiting/moves/{v}-*{W}.txt'),v))
R=['g1600000f512','g1600000f512t8']
for m in ('columns-21','pillars-21'):
    pos=sorted({k[1] for k in P if k[0]==m and k[2]=='waiting'}); n=0; c={v:[0,0] for v in ('main','waiting')}; sh={v:0 for v in c}; dv={v:[] for v in c}; signed={v:[] for v in c}; pair=[0,0,0,0]; same=0; ms={v:[] for v in c}
    for p in pos:
        if any((m,p,w) not in P for w in ['main']+R): continue
        ref=sum(P[(m,p,r)][0] for r in R)/2
        for v in c: dv[v].append(abs(P[(m,p,v)][0]-ref)); signed[v].append(P[(m,p,v)][0]-ref); ms[v].append(P[(m,p,v)][2])
        for s in (0,1):
            a,b=P[(m,p,'main')][1][s],P[(m,p,'waiting')][1][s]; r=[P[(m,p,q)][1][s] for q in R]
            if len(a[0])<2 or not all(x[1] for x in r): continue
            n+=1; same+=a[1]==b[1]
            for v,x in (('main',a),('waiting',b)):
                for i in (0,1): c[v][i]+=x[1]==r[i][1]
                sh[v]+=sum(sum(min(x[0].get(k,0),y[0].get(k,0)) for k in x[0]) for y in r)/2
            if r[0][1]==r[1][1]: pair[0]+=1; pair[1]+=a[1]==b[1]==r[0][1]; pair[2]+=a[1]==r[0][1]!=b[1]; pair[3]+=b[1]==r[0][1]!=a[1]
    k=len(dv['main'])
    if k: print(m,k,'positions',n,'decisions | main and waiting the same first move',same,'|',{v:c[v] for v in c},'shared',{v:round(sh[v]/n,3) for v in c},'value off',{v:round(sum(dv[v])/k,4) for v in c},'signed',{v:round(sum(signed[v])/k,4) for v in c},'ms',{v:round(sum(ms[v])/k) for v in c},'| long ones agree',pair[0],'both',pair[1],'only main',pair[2],'only waiting',pair[3])
