# the first move of 1 and 3 trees at equal time against three long searches of 1,600,000 lines; and pair by pair where the long ones agree
import glob,re
P={}
for f in glob.glob('/Users/me/Projects/victris/race/trees-run/equal/*-21-*.txt')+glob.glob('/Users/me/Projects/victris/race/trees-run/three/*-21-*.txt'):
    m=re.match(r'.*/(\w+-21)-',f)[1]
    for l in open(f):
        if not l.startswith('SAID'): continue
        h,*x=l.rstrip('\n').split('|'); h=h.split()
        P[(m,int(h[1]),h[2])]=[[a.split(':')[0] for a in y.split()] for y in x]
one={'columns-21':'g746501f512t8','pillars-21':'g850628f512t8'}; three={'columns-21':'g1060557k3w1024f512t8','pillars-21':'g1194646k3w1024f512t8'}
refs=['g1600000f512','g1600000f512t8','g1600000k3w1024f512t8']
for m in ('columns-21','pillars-21'):
    pos=sorted({k[1] for k in P if k[0]==m}); n=0; a=[0]*3; b=[0]*3; all3=x=y=both=0
    for p in pos:
        need=[(m,p,w) for w in [one[m],three[m]]+refs]
        if any(k not in P for k in need): continue
        for s in (0,1):
            o,t,*r=[P[k][s] for k in need]
            if len(o)<2 or not all(r): continue
            n+=1
            for i in range(3): a[i]+=o[0]==r[i][0]; b[i]+=t[0]==r[i][0]
            if r[0][0]==r[1][0]==r[2][0]:
                all3+=1; both+=o[0]==t[0]==r[0][0]; x+=o[0]==r[0][0]!=t[0]; y+=t[0]==r[0][0]!=o[0]
    print(m,n,'decisions | same first move as each long search (1 tree, 1 tree with groups, 3 trees): 1 tree',a,'3 trees',b,'| all long ones agree:',all3,'both right',both,'only 1 tree right',x,'only 3 trees right',y)
