# the frost file of a map from the solved kinds. args: MAP KINDS OUT answers..
import json,sys,hashlib,collections
M,KF,OUT=sys.argv[1:4]; A={}
for p in sys.argv[4:]:
    for l in open(p):
        v=json.loads(l); r=[x for x in v['rows'] if x.get('d')==7 and x.get('worth') is not None]; A[v['g']]=(r[0]['worth'],r[0]['ours']) if r else None
FX={'E':'W','W':'E'}; FY={'N':'S','S':'N'}
def flips(a,b): return min(((((a[1] if not j else 20-a[1]),(a[0] if not i else 20-a[0]),(b[1] if not j else 20-b[1]),(b[0] if not i else 20-b[0])),i,j) for i in (0,1) for j in (0,1)))
def turn(z,i,j):
    o={}
    for k,v in z.items():
        if k=='tick': continue
        if k in ('move','dash') and isinstance(v,str): v=''.join((FY.get(c,c) if j else c) if c in 'NS' else (FX.get(c,c) if i else c) for c in v)
        if k=='attack' and v and v.get('target'): v=dict(v); t=v['target']; v['target']=[20-t[0] if i else t[0],20-t[1] if j else t[1]]
        o[k]=v
    return o
allk=0; done=0; openk=0; R=[]; rank=0
for l in open(KF):
    k=json.loads(l); allk+=k['n']; F,N=A.get(k['id']+'F','-'),A.get(k['id']+'N','-')
    if F=='-' or N=='-': continue
    if F is None or N is None: openk+=k['n']; continue
    done+=k['n']; a,b=k['f']; pl,i,j=flips(a,b); y,x,y2,x2=pl; st=k['key'][4]
    r={'id':hashlib.sha1(json.dumps([M,k['key']]).encode()).hexdigest()[:10],'me':[x,y],'them':[x2,y2],'their_dash':'just used' if st==1 else 'stunned' if st==2 else '7 or more','they_are_held':b[4]+1 if b[3] else 0,
       'me_step':a[5],'them_step':b[5],'adds':round(F[0]-N[0],2),'worth':round(F[0],2),'without':round(N[0],2),'ticks':7,'moves':[[round(p,3),turn(z,i,j)] for z,p in F[1]],
       'waits':{'me':dict(zip(('step','dash','gun','push'),a[5:9])),'them':dict(zip(('step','dash','gun','push','frost'),b[5:10]))},'real_turns':k['n']}
    R.append(r)
with open(OUT+'.part','w') as o:
    for r in R: o.write(json.dumps(r,separators=(',',':'))+'\n')
import os; os.replace(OUT+'.part',OUT)
W=sum(r['real_turns'] for r in R); th=lambda r:sum(p for p,z in r['moves'] if (z.get('attack') or {}).get('name')=='frostburst')
def aim(r): return sum(p for p,z in r['moves'] if (z.get('attack') or {}).get('name')=='frostburst' and max(abs(z['attack']['target'][i]-r['them'][i]) for i in (0,1))==0)
print(M,len(R),'kinds in,',f"{done/allk:.0%} of the real frost turns, not finished {openk/allk:.0%}")
for n,q in (('all',lambda r:1),('just used',lambda r:r['their_dash']=='just used'),('7 or more',lambda r:r['their_dash']=='7 or more'),('stunned',lambda r:r['their_dash']=='stunned')):
    L=[r for r in R if q(r)]
    if L: w=sum(r['real_turns'] for r in L); print(f"  {n}: {len(L)} kinds, adds {sum(r['adds']*r['real_turns'] for r in L)/w:.1f} hp a turn, 5 or more in {sum(r['real_turns'] for r in L if r['adds']>=5)/w:.0%}; exact play throws at once {sum(th(r)*r['real_turns'] for r in L)/w:.0%}, straight at it {sum(aim(r)*r['real_turns'] for r in L)/w:.0%}")
