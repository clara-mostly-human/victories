# lowrec.py REC..: picks of records on the played-out turns with little hp (key/low-h.jsonl, solver from the key): wins (points of 100) and hp less today's bot's, and less the first record's
import json,sys,numpy as np
key=lambda w:(w['go'],w['attack']); K=[json.loads(l) for l in open('key/low-h.jsonl')]; R=[{(j['game'],j['tick'],j['seat']):j for j in map(json.loads,open(f))} for f in sys.argv[1:]]; b=None
T=[j for j in K if all((j['game'],j['tick'],j['seat']) in r for r in R)]; print(len(T),'turns')
C=np.array([j['us']['hp']-j['them']['hp'] for j in T])
for f,r in zip(sys.argv[1:],R):
    E=[]
    for j in T:
        k={key(w):w for w in j['ways'] if w['kind']=='way'}; td=[w for w in j['ways'] if w['kind']=='today']; W=[w for w in r[(j['game'],j['tick'],j['seat'])]['ways'] if key(w) in k]
        if not td or len(W)<2: E.append([np.nan]*4); continue
        g=[k[key(w)].get('gives') for w in W]; m=max([x for x in g if x is not None],default=0); a=k[key(max(zip(W,g),key=lambda z:z[0]['total']-.7*(m if z[1] is None else z[1]))[0])]
        E.append([50*(a['seen'][3]-td[0]['seen'][3]),a['hp'][1]-td[0]['hp'][1],a['hp'][2]-td[0]['hp'][2],a['hp'][3]-td[0]['hp'][3]])
    E=np.array(E); ok=~np.isnan(E[:,0]); s=lambda x:'  '.join('%s %+.2f+-%.2f'%(n,x[:,i].mean(),1.96*x[:,i].std()/len(x)**.5) for i,n in enumerate(('wins','hp 6','hp 12','hp 24')))
    print('%-22s less today: %s'%(f.split('/')[-1],s(E[ok])))
    if b is None: b=E
    else: print('%-22s less the first: %s'%('',s((E-b)[ok]))); print('%-22s   they behind %+.2f, level %+.2f, we behind %+.2f wins'%('',*(np.nanmean((E-b)[ok&c,0]) for c in (C>10,abs(C)<=10,C<-10))))
