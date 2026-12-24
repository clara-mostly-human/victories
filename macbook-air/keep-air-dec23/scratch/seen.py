# hp a tick by the rates, seen against hidden, by how far; the other's (the one shot at) feet and dash
import array,json,math
M='/Users/me/Projects/victris/movement-data/onepass/columns-guns11-dec23-'
a=array.array('f'); a.frombytes(open(M+'weapons.f32','rb').read()); n=410; w=22; size=n*n*w
W=json.load(open('/Users/me/Projects/victris/movement/field-marshal/crates/engine/data/columns-21.json'))['tiles']
T=[(x,y) for y in range(21) for x in range(21) if W[y][x]=='.']
print(len(T))
op=lambda p:0<=p[0]<21 and 0<=p[1]<21 and W[p[1]][p[0]]=='.'
def los(a,b):
    k=max(1,4*max(abs(a[0]-b[0]),abs(a[1]-b[1])))
    for i in range(1,k):
        if not op((int(math.floor(a[0]+(b[0]-a[0])*i/k+.5)),int(math.floor(a[1]+(b[1]-a[1])*i/k+.5)))): return 0
    return 1
import collections
s=collections.defaultdict(lambda:[0]+[[0.0]*6 for _ in range(w)])
for i in range(0,n,2):
    for j in range(n):
        d=max(abs(T[i][0]-T[j][0]),abs(T[i][1]-T[j][1]))
        if d in (3,4,5,6):
            c=s[(3 if d<5 else 5,los(T[i],T[j]))]; c[0]+=1
            for x in range(w):
                for q in (0,1):
                    for k in range(3): c[1+x][q*3+k]+=a[(q*3+k)*size+(i*n+j)*w+x]
for key in sorted(s):
    c=s[key]
    print(key,'pairs',c[0])
    for x in range(w): print('   wait',x,' others shoot: gun %.3f push %.3f frost %.3f | songbird shoots: gun %.3f push %.3f frost %.3f'%tuple(v/c[0] for v in c[1+x]))
