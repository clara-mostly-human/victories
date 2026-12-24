import json,array
M='/Users/me/Projects/victris/movement-data/onepass/'
j=json.load(open(M+'habits/habits-columns.json')); T=j['tiles']; W=j['waits']; n=len(T); w=len(W); size=n*n*w
def rd(f):
    a=array.array('f'); a.frombytes(open(f,'rb').read()); return a
E=rd(M+'columns-guns11-dec23-weapons.f32'); F=rd(M+'columns-guns11-dec23-fit.f32'); print(len(E)/size,len(F)/size)
wi={}
for i,x in enumerate(W): wi.setdefault(x[1],[]).append(i)
print(W)
D=[[max(abs(a[0]-b[0]),abs(a[1]-b[1])) for b in T] for a in T]
for lo,hi in((1,2),(3,4),(5,7)):
  P=[(a,b) for a in range(0,n,3) for b in range(n) if lo<=D[a][b]<=hi]
  for z,who in((0,'ours'),(1,'theirs')):
    for x in (0,)+tuple(i for d in (1,3,5,7,9,10,11) for i in wi.get(d,[])[:1]):
      e=sum(E[(z*3+2)*size+(a*n+b)*w+x] for a,b in P)/len(P); f=[sum(F[(z*6+q)*size+(a*n+b)*w+x] for a,b in P)/len(P) for q in (2,5)]
      print(lo,hi,who,W[x],'hp a tick on average %.3f; ready %.3f, used when ready %.3f; a ready tick %.3f'%(e,f[0],f[1],e/max(f[0],1e-9)))
