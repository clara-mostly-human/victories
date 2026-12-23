# whole.py NAME [LAST_WHOLE_NAME..]: whole games: won/lost/drawn, net hp (heals in) by hundred ticks, what took hp, uses, power, where both stand at 320 and 400
import sys,json,glob,os,collections,numpy as np
from subprocess import run
P='/mnt/project-files/setups'
for n in sys.argv[1:]:
    reps=sorted(glob.glob(f'end/{n}/rep/*')); lst=f'/tmp/w-{n}.list'; open(lst,'w').write('\n'.join(reps)+'\n'); out=f'end/{n}/hits.out'
    if not os.path.exists(out) or os.path.getsize(out)==0 or os.path.getmtime(out)<max(map(os.path.getmtime,reps)):
        run(['/home/user/tsearch/release/hitcount','columns-21',P+'/columns-5hp-dec23a.pack',P+'/columns-12hp.pack',lst],stdout=open(out,'w'),stderr=open('/dev/null','w'))
    R=collections.defaultdict(dict);H=collections.defaultdict(list)
    for l in open(out):
        if l[0]!='{': continue
        d=json.loads(l)
        if 'k' in d: R[d['g']][d['k']]=d
        else: H[d['g']].append(d)
    W=collections.Counter();by=collections.Counter();Ph=[];Pp=collections.Counter();U=[collections.Counter(),collections.Counter()];pw=np.zeros(2);res=[];out3=collections.Counter()
    for p in reps:
        g=os.path.basename(p)[:-6]; r=R[g]; L=open(p).read().strip().split('\n'); h=json.loads(L[0]); a=[b['name'] for b in h['bots']].index('A'); e=json.loads(L[-1])
        w=e.get('winner'); w=w if w is not None else (e.get('result') or {}).get('winner'); o='won' if w==a+1 else 'lost' if w in(1,2) else 'drawn'; W[o]+=1
        ph=np.zeros(8)
        for x in H[g]:
            s=1 if x['v']!=a else -1; ph[min(7,x['tick']//100)]+=s*x['hp']; by[('we ' if s<0 else 'they ')+x['by']]+=x['hp']
            if x['tick']<100: Pp['0-100',('we ' if s<0 else 'they ')+x['by']]+=x['hp']
        Ph.append(ph); last=max(v['tick'] for v in r.values())
        ts=sorted(r); hh=collections.Counter()
        for x in H[g]: hh[x['v'],x['tick']]+=x['hp']
        for t,u in zip(ts,ts[1:]):
            for v in(0,1):
                up=r[u]['side'][v]['hp']-r[t]['side'][v]['hp']+hh[v,t]
                if up>0: ph[min(7,t//100)]+=up*(1 if v==a else -1); by['we healed' if v==a else 'they healed']+=up
                if r[u]['side'][v]['power']>r[t]['side'][v]['power']: by['we power-ups' if v==a else 'they power-ups']+=1
        for v in r.values():
            for who in(0,1):
                s=v['side'][a if who==0 else 1-a]; U[who]['dash']+=s['go']>8; U[who]['gun']+=s['fires']==1; U[who]['push']+=s['fires']==2; U[who]['frost']+=s['fires']==0; pw[who]+=s['power']>0
            if v['tick'] in(320,380,400,440):
                for who in(0,1):
                    s=v['side'][a if who==0 else 1-a]; d=((s['pos'][0]-10)**2+(s['pos'][1]-10)**2)**.5; out3[v['tick'],'we' if who==0 else 'they']+=d
                out3[v['tick'],'n']+=1
        res.append('%s %s t%d %s'%(h['seed'],o,last,' '.join('%+d'%x for x in ph)))
    q=len(reps); Ph=np.array(Ph); print('==',n,q,'games',dict(W)); print('net hp (heals in) by hundred ticks:',' '.join('%+.0f'%x for x in Ph.mean(0)),' total %+.1f+-%.1f'%(Ph.sum(1).mean(),1.96*Ph.sum(1).std()/q**.5))
    print('hp lost, healed, power-ups a game:',{k:round(v/q,2) for k,v in sorted(by.items())}); print('uses a game: we',{k:round(v/q,1) for k,v in U[0].items()},'they',{k:round(v/q,1) for k,v in U[1].items()},'| ticks powered: we %.0f they %.0f'%tuple(pw/q))
    print('tiles from the middle:',{t:('we %.1f they %.1f'%(out3[t,'we']/out3[t,'n'],out3[t,'they']/out3[t,'n']),out3[t,'n']) for t in(320,380,400,440) if out3[t,'n']}); print('  '+'\n  '.join(res))
