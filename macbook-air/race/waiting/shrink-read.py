# apart from the lean: are the values of the waiting search nearer to 0? size of (v - w)/2 on the 48 positions
import glob,re
D='/Users/me/Projects/victris/race/'
def rd(fs,way=None):
    P={}
    for f in fs:
        m=re.search(r'(columns-21|pillars-21)',f.split('/')[-1])[1]
        for l in open(f):
            h=l.split('|')[0].split()
            if h and h[0]=='SAID' and (way is None or h[2]==way): P[(m,int(h[1]))]=(float(h[6]),[(y.split() or [':'])[0].split(':')[0] for y in l.split('|')[1:]])
    return P
a={w:(rd(glob.glob(D+'trees-run/equal/*-21-*.txt'),w),rd(glob.glob(D+f'waiting/swap/*-{w}.txt'),w)) for w in ('g850000f512t8','g1600000f512t8')}
a['waiting 850000']=(rd(glob.glob('lean/w48-*-swap.txt')),rd(glob.glob('lean/w48-*-swap1.txt')))
S={w:{k:(x[k][0]-y[k][0])/2 for k in x if k in y} for w,(x,y) in a.items()}
ref=S['g1600000f512t8']
for w in ('g850000f512t8','waiting 850000'):
    ks=[k for k in S[w] if k in ref]; big=[k for k in ks if abs(ref[k])>.1]
    print(w,len(ks),'positions: off the long search by',round(sum(abs(S[w][k]-ref[k]) for k in ks)/len(ks),4),'| where the long one is beyond 0.1 (',len(big),'): size against it',round(sum(abs(S[w][k]) for k in big)/sum(abs(ref[k]) for k in big),3),'nearer to 0 in',sum(abs(S[w][k])<abs(ref[k]) for k in big))
    r=a['g1600000f512t8'][0]; q=a['g1600000f512t8'][1]; x,y=a[w]; same=tot=0
    for k in ks:
        for i in (0,1):
            for mine,his in ((x[k][1][i],r[k][1][i]),(y[k][1][i],q[k][1][i])):
                if his: tot+=1; same+=mine==his
    print('   same first move as it, both ways round:',same,'of',tot)
