# pat_key.py MODEL.. [--rec REC]: what the patterns say of each way on the played-out turns (its next positions by the other's likely moves), alone and beside our look
import json,sys,numpy as np,lightgbm as lgb
W=90; A=sys.argv[1:]; WAYS='key/pat/ways3.f32'
if '--old' in A: A.remove('--old'); WAYS='key/pat/ways.f32'
REC='key/st/base.rec'
if '--rec' in A: i=A.index('--rec'); REC=A[i+1]; A=A[:i]+A[i+2:]
a=np.fromfile(WAYS,dtype=np.float32); a=a[:len(a)//W*W].reshape(-1,W)
ms=[lgb.Booster(model_file=m) for m in A]; n=ms[0].num_feature(); X=a[:,4:4+n]; live=X.any(1)
val=np.zeros(len(a)); val[live]=np.mean([m.predict(X[live]) for m in ms],0); val+=a[:,3]
now=a[:,3]; tab=np.where(live,X[:,n-8:n-4].sum(1)-X[:,n-4:n].sum(1),0)+now
V={}
for k,w,p,v,t in zip(a[:,0].astype(int),a[:,1].astype(int),a[:,2],val,tab):
    z=V.setdefault((k,w),[0,0,0]); z[0]+=p; z[1]+=p*v; z[2]+=p*t
key=lambda w:(w['go'],w['attack']); R={}
for l in open(REC):
    j=json.loads(l); R[(j['game'],j['tick'],j['seat'])]={key(w):w for w in j['ways']}
rows=[];Y=[];S=[0];TD=[];HP=[]
for k,l in enumerate(open('key/all-h.jsonl')):
    j=json.loads(l); r=R.get((j['game'],j['tick'],j['seat']))
    if not r: continue
    L=[(i,w) for i,w in enumerate(j['ways']) if w['kind']=='way' and (k,i) in V and key(w) in r]
    if len(L)<3: continue
    for i,w in L:
        v=r[key(w)]; z=V[(k,i)]; rows.append([v['ours']-v['theirs']+v['nudge'],z[1]/z[0],z[2]/z[0],v.get('gives') or 0]); Y.append(w['hp'][2:4])
    HP.append([j['us']['hp'],j['them']['hp'],j['tick'],j['us']['dash'],j['them']['dash']]); S.append(len(Y)); t=[w['hp'][2:4] for w in j['ways'] if w['kind']=='today']; TD.append(t[0] if t else [np.nan]*2)
M=np.array(rows);Y=np.array(Y,float);TD=np.array(TD,float); C=M.copy();Yc=Y.copy()
for p,q in zip(S[:-1],S[1:]): C[p:q]-=C[p:q].mean(0); Yc[p:q]-=Yc[p:q].mean(0)
pick=lambda s:np.array([p+s[p:q].argmax() for p,q in zip(S[:-1],S[1:])]); b=pick(C[:,0]); y=Yc.mean(1)
ok=~np.isnan(TD[:,0]); gap=lambda i:(Y[i]-TD)[ok]
def show(n,s):
    i=pick(s); e=Yc[i]-Yc[b]; g=gap(i); f=1.96/len(e)**.5
    print('%-34s r %.3f | less our look: 12 %+.3f+-%.3f, 24 %+.3f+-%.3f | less today\'s pick: 12 %+.2f+-%.2f, 24 %+.2f+-%.2f | %d%% other picks'%(n,np.corrcoef(s,y)[0,1],e[:,0].mean(),f*e[:,0].std(),e[:,1].mean(),f*e[:,1].std(),g[:,0].mean(),1.96*g[:,0].std()/len(g)**.5,g[:,1].mean(),1.96*g[:,1].std()/len(g)**.5,100*(i!=b).mean()))

HP=np.array(HP); lo=HP[:,:2].min(1); hi=HP[:,:2].max(1)
def line(n,s,q):
    i=pick(s); g=(Y[i]-TD)[ok&q]; f=1.96/max(len(g),1)**.5
    return '%s %+.2f+-%.2f/%+.2f+-%.2f'%(n,g[:,0].mean(),f*g[:,0].std(),g[:,1].mean(),f*g[:,1].std())
for name,q in (('all',lo>=0),('least 1-24',lo<=24),('least 25-48',(lo>24)&(lo<=48)),('least 49-80',(lo>48)&(lo<=80)),('least 81+',lo>80),('we 1-36, they more',(HP[:,0]<=36)&(HP[:,1]>HP[:,0]+12)),('they 1-36, we more',(HP[:,1]<=36)&(HP[:,0]>HP[:,1]+12)),('both to 48',hi<=48),('both to 72',hi<=72)):
    print('%-20s %4d turns: '%(name,q.sum())+' | '.join(line(n,s,q) for n,s in (('look',C[:,0]),('patterns',C[:,1]),('look+2p',C[:,0]+2*C[:,1]),('look+6p',C[:,0]+6*C[:,1]))))
