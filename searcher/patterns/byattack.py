# byattack.py REC KEY..: our pick beside today's on the played-out turns, by what today's bot does and what we do with weapons: turns, hp after 6, 12, 24 ticks, and the sum
import json,sys,collections,numpy as np
key=lambda w:(w['go'],w['attack']); R={}
MARK=float(__import__('os').environ.get('MARK',.7))
def solved(W,k):
    # the records are made without the solver (--ms 0): what it says each way gives up is in the key; counted as in the bot
    if any(w['gives'] is not None for w in W): return W
    g=[k[key(w)].get('gives') for w in W]; m=max([x for x in g if x is not None],default=0); return [{**w,'total':w['total']-MARK*(m if x is None else x),'gives':x} for w,x in zip(W,g)]
for l in open(sys.argv[1]): j=json.loads(l); R[(j['game'],j['tick'],j['seat'])]=j
P=collections.defaultdict(list); n=0
nm={None:'none','ranged':'gun','frostburst':'frost','repulsor':'push'}
mv=lambda g:'dash' if 'dash' in g else 'step' if 'step' in g else 'stand'
for f in sys.argv[2:]:
    for l in open(f):
        j=json.loads(l); r=R.get((j['game'],j['tick'],j['seat']))
        if not r: continue
        t=[w for w in j['ways'] if w['kind']=='today']; k={key(w):w for w in j['ways'] if w['kind']=='way'}; W=solved([w for w in r['ways'] if key(w) in k],k)
        if not t or len(W)<2: continue
        b=max(W,key=lambda w:w['total']); a=k[key(b)]; n+=1; d=np.array(a['hp'])-t[0]['hp']; d=np.r_[d,50*(a['seen'][3]-t[0]['seen'][3])]
        P['weapon: we %s, today %s'%(nm[a['attack']],nm[t[0]['attack']])].append(d); P['move: we %s, today %s'%(mv(a['go']),mv(t[0]['go']))].append(d); P['all'].append(d)
print(n,'turns')
for k,v in sorted(P.items(),key=lambda x:(x[0].split(':')[0],np.sum(x[1],0)[3])):
    v=np.array(v); print('%-34s %4d  %s | sum at 12 %+.0f, at 24 %+.0f, wins %+.0f'%(k,len(v),'  '.join('%+.2f+-%.2f'%(v[:,i].mean(),1.96*v[:,i].std()/len(v)**.5) for i in (1,2,3)),v[:,2].sum(),v[:,3].sum(),v[:,4].sum()))
