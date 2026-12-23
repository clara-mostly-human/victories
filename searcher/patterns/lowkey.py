# lowkey.py [--make] MODEL..: the turns with little hp, each way played on 8 times: picks held against today's bot's in wins (points of 100) and hp after 30 ticks
import json,sys,glob,os,subprocess,numpy as np,lightgbm as lgb
A=sys.argv[1:]; W=90
if '--make' in A:
    A.remove('--make'); F=json.load(open('key/low.files')); n=0
    with open('key/low-h.jsonl','w') as o:
        for f in sorted(glob.glob('/mnt/project-files/solver-race/costly/seven/jobs/express/out/*low57-*.jsonl')):
            for l in open(f):
                j=json.loads(l); p=F[j['game']]; j['game']=p if p[0]=='/' else '/home/user/search/'+p; o.write(json.dumps(j)+'\n'); n+=1
    subprocess.run(['bin/patterns-9','dec239q','ways','key/low-h.jsonl','key/pat/waysl.f32'],check=True); print(n,'turns')
a=np.fromfile('key/pat/waysl.f32',dtype=np.float32); a=a[:len(a)//W*W].reshape(-1,W); X=a[:,4:85]; live=X.any(1)
P=[]
for m in A:
    b=lgb.Booster(model_file=m); v=np.zeros(len(a)); v[live]=b.predict(X[live],num_threads=2)
    v[~live]=0; P.append(v+a[:,3])
# where someone died this tick: a kill is a win
key=lambda w:(w['go'],w['attack']); R={}
for l in open('key/st/low.rec'):
    j=json.loads(l); R[(j['game'],j['tick'],j['seat'])]={key(w):w for w in j['ways']}
V={}
for i,(k,w,p) in enumerate(zip(a[:,0].astype(int),a[:,1].astype(int),a[:,2])):
    z=V.setdefault((k,w),np.zeros(1+len(A))); z[0]+=p; z[1:]+=p*np.array([q[i] for q in P])
rows=[];Y=[];S=[0];TD=[];HP=[];src=[]
for k,l in enumerate(open('key/low-h.jsonl')):
    j=json.loads(l); r=R.get((j['game'],j['tick'],j['seat']))
    if not r: continue
    L=[(i,w) for i,w in enumerate(j['ways']) if w['kind']=='way' and (k,i) in V and key(w) in r]
    if len(L)<3: continue
    for i,w in L:
        v=r[key(w)]; z=V[(k,i)]; g=v.get('gives') or 0; rows.append([v['ours']-v['theirs']+v['nudge'],g,v['nudge'],*(z[1:]/z[0])]); Y.append([50*w['seen'][3],50*w['seen'][2],w['hp'][3]])
    S.append(len(Y)); t=[w for w in j['ways'] if w['kind']=='today'][0]; TD.append([50*t['seen'][3],50*t['seen'][2],t['hp'][3]]); HP.append([j['us']['hp'],j['them']['hp'],j['tick']]); src.append(j['group'])
M=np.array(rows);Y=np.array(Y);TD=np.array(TD);HP=np.array(HP);src=np.array(src); q=[(p,s) for p,s in zip(S[:-1],S[1:])]
C=M.copy(); Yc=Y.copy()
for p,s in q: C[p:s]-=C[p:s].mean(0); Yc[p:s]-=Yc[p:s].mean(0)
np.savez('key/pat/low.npz',M=M,Y=Y,TD=TD,HP=HP,S=np.array(S),src=src)
def show(n,s,ok=None):
    i=np.array([p+s[p:e].argmax() for p,e in q]); g=Y[i]-TD; ok=np.ones(len(g),bool) if ok is None else ok; g=g[ok]; f=1.96/max(len(g),1)**.5
    print('  %-34s r %.3f | less today: wins %+.2f+-%.2f (12 ticks %+.2f+-%.2f), hp %+.2f+-%.2f'%(n,np.corrcoef(s,Yc[:,0])[0,1],g[:,0].mean(),f*g[:,0].std(),g[:,1].mean(),f*g[:,1].std(),g[:,2].mean(),f*g[:,2].std()))
print(len(q),'turns; today brings %.1f'%TD[:,0].mean()); best=np.array([Y[p:e,0].max() for p,e in q]); print('  the best way in hindsight %+.2f, one at random %+.2f'%((best-TD[:,0]).mean(),(np.array([Y[p:e,0].mean() for p,e in q])-TD[:,0]).mean()))
look,g=C[:,0],C[:,1]
show('look',look); show('look - 0.7 solver',look-.7*g)
for i,m in enumerate(A):
    t=C[:,3+i]; print(os.path.basename(m)); show('patterns',t); show('patterns - 0.7 solver',t-.7*g)
    for w in (1,2,4,8): show('look + %d patterns - 0.7 solver'%w,look+w*t-.7*g)
    show('0.25 look + 2 patterns - 0.7 solver',.25*look+2*t-.7*g)
for nm,ok in (('both under 40',HP[:,:2].max(1)<=40),('we less',HP[:,0]<HP[:,1]-10),('they less',HP[:,1]<HP[:,0]-10)):
    print(nm,ok.sum()); show('look - 0.7 solver',look-.7*g,ok); [show('look + 2 %s - 0.7 s'%os.path.basename(m),look+2*C[:,3+i]-.7*g,ok) or show('2 %s - 0.7 s'%os.path.basename(m),2*C[:,3+i]-.7*g,ok) for i,m in enumerate(A)]
