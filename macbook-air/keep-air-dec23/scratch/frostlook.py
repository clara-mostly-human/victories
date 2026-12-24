import json
M='/Users/me/Projects/victris/movement-data/onepass/'
j=json.load(open(M+'habits/habits-columns.json')); T=j['tiles']; W=j['waits']; n=len(T); w=len(W)
H=[t for t in T if t[0]<=10 and t[1]<=10]; assert len(H)==111
K=len(H)*w*w*n
wi={ (x[0],x[1]):i for i,x in reversed(list(enumerate(W)))}
def mean(f,z,wa,wb,lo,hi):
    s=c=0
    for h,a in enumerate(H):
        base=z*K+((h*w+wa)*w+wb)*n; row=f[base:base+n]
        for b,t in enumerate(T):
            d=max(abs(a[0]-t[0]),abs(a[1]-t[1]))
            if lo<=d<=hi: x=row[b]; s+=x-256 if x>127 else x; c+=1
    return s/c/8
dash={0:wi[(0,0)],3:wi[(0,3)],7:wi[(0,7)],9:wi[(0,9)],10:wi[(0,10)]}
for lo,hi in((3,4),(5,7)):
  for c in (0,1,3,5,8,12):
    f=open(M+f'hot/columns-frost-theirs-{c}.add','rb').read(); assert len(f)==2*K
    print(f'{lo}-{hi} tiles, their frost waits {c:2d}: what we get / they get more, by our dash wait:',' '.join(f'{d}: {mean(f,0,x,0,lo,hi):+.2f}/{mean(f,1,x,0,lo,hi):+.2f}' for d,x in dash.items()))
