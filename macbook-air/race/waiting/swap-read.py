# how far the values lean towards fighter 0: v is the value as fighter 0 sees it, w the same position with the fighters changed over; without a lean w = -v
import glob,re,math
D='/Users/me/Projects/victris/race/'
def rd(fs):
    P={}
    for f in fs:
        m=re.match(r'(\w+-21)-',f.split('/')[-1])[1]; hid=None
        for l in open(f):
            h=l.split('|')[0].split()
            if h and h[0]=='PLACE': hid=h[5]
            if h and h[0]=='SAID':
                r=[y.split()[0].split(':')[0] if y.split() else None for y in l.rstrip('\n').split('|')[1:]]
                P[(m,int(h[1]),h[2])]=(float(h[6]),r,hid)
    return P
A=rd(glob.glob(D+'trees-run/equal/*-21-*.txt')); B=rd(glob.glob(D+'waiting/swap/*-21-*.txt'))
for w in ('g850000f512','g850000f512t8','g1600000f512t8'):
    for m in ('columns-21','pillars-21','all'):
        ks=[k for k in B if k[2]==w and (m=='all' or k[0]==m) and (k in A)]
        if not ks: continue
        L=[(A[k][0]+B[k][0])/2 for k in ks]; n=len(L); mean=sum(L)/n; sd=(sum((x-mean)**2 for x in L)/max(1,n-1))**.5
        move=sum(A[k][1][0]==B[k][1][1] for k in ks if A[k][1][0])+sum(A[k][1][1]==B[k][1][0] for k in ks if A[k][1][1]); of=sum(A[k][1][0] is not None for k in ks)+sum(A[k][1][1] is not None for k in ks)
        print(w,m,n,'positions | lean to fighter 0: mean %+.4f, margin %.4f, positive in %d, most %+.3f, least %+.3f'%(mean,2*sd/math.sqrt(n),sum(x>0 for x in L),max(L),min(L)),f'| same first move after the swap {move} of {of}')
        big=sorted(((round(x,3),k[0][:3],k[1],A[k][2],A[k][0],B[k][0]) for x,k in zip(L,ks)),reverse=True)
        if m=='all': print('   ',big[:6],big[-3:])
