# evalrec.py REC..: the pick of each record on the played-out turns (key/all-h.jsonl) against today's bot's: hp after ?,6,12,24 ticks, on the turns all of them have
import json,sys,numpy as np
key=lambda w:(w['go'],w['attack']); K={}
MARK=float(__import__('os').environ.get('MARK',.7))
def solved(W,k):
    # the records are made without the solver (--ms 0): what it says each way gives up is in the key; counted as in the bot
    if any(w['gives'] is not None for w in W): return W
    g=[k[key(w)].get('gives') for w in W]; m=max([x for x in g if x is not None],default=0); return [{**w,'total':w['total']-MARK*(m if x is None else x),'gives':x} for w,x in zip(W,g)]
for f in ('key/all-h.jsonl','key/low-h.jsonl') if '--low' in sys.argv else ('key/all-h.jsonl',):
    for l in open(f): j=json.loads(l); K[(j['game'],j['tick'],j['seat'])]=j
A=[a for a in sys.argv[1:] if a[0]!='-']; R=[]
for f in A:
    r={}
    for l in open(f): j=json.loads(l); r[(j['game'],j['tick'],j['seat'])]=j
    R.append(r)
T=[t for t in K if all(t in r for r in R)]; first=None; print(len(T),'turns')
for f,r in zip(A,R):
    E=[];P=[];Q=[];ms=[]
    for t in T:
        k={key(w):w for w in K[t]['ways'] if w['kind']=='way'}; td=[w for w in K[t]['ways'] if w['kind']=='today']; W=solved([w for w in r[t]['ways'] if key(w) in k],k)
        if not td or len(W)<2: E.append([np.nan]*4); continue
        ms.append(r[t]['ms'][0]); best=max(W,key=lambda w:w['total']); E.append(np.array(k[key(best)]['hp'])-td[0]['hp']); a=np.array([w['total'] for w in W]); b=np.array([k[key(w)]['hp'][1:] for w in W]); P.append(a-a.mean()); Q.append(b-b.mean(0))
    E=np.array(E); ok=~np.isnan(E[:,0]); g=E[ok]; p=np.concatenate(P); q=np.concatenate(Q); s=lambda g:'  '.join('%+.2f+-%.2f'%(g[:,k].mean(),1.96*g[:,k].std()/len(g)**.5) for k in range(4))
    print('%-26s r at 6,12,24 %s | less today: %s | look %.0f ms'%(f.split('/')[-1],' '.join('%.3f'%np.corrcoef(p,q[:,k])[0,1] for k in range(3)),s(g),np.mean(ms)))
    if first is None: first=E
    else: print('%-26s   less the first: %s'%('',s((E-first)[ok])))
