# lasthit.py NAME..: from the first tick that one side alone has at most 12 hp (a shot kills it): who wins, how long it takes, shots a tick of both sides, tiles between them, share of ticks out of sight
import json,sys,glob,os,collections,numpy as np
W=int(os.environ.get('GUN',4))
Z={s:collections.defaultdict(list) for s in ('they are down','we are down')}
for n in sys.argv[1:]:
    R=collections.defaultdict(dict)
    for l in open(f'end/{n}/hits.out'):
        if l[0]!='{': continue
        j=json.loads(l)
        if 'k' in j: R[j['g']][j['tick']]=j
    for p in glob.glob(f'end/{n}/rep/*'):
        g=os.path.basename(p)[:-6]; r=R.get(g)
        if not r: continue
        L=open(p).read().strip().split('\n'); a=[b['name'] for b in json.loads(L[0])['bots']].index('A'); e=json.loads(L[-1]); w=e.get('winner'); T=sorted(r); lim=int(os.environ.get('LIM',12))
        for t in T:
            u,v=r[t]['side'][a],r[t]['side'][1-a]
            if (u['hp']<=lim)!=(v['hp']<=lim):
                down=u['hp']<=lim; z=Z['we are down' if down else 'they are down']; after=[r[k] for k in T if k>=t]
                me=1-a if down else a # the one ahead
                z['wins'].append(1 if w==me+1 else 0 if w in(1,2) else .5); z['ahead hp'].append(r[t]['side'][me]['hp']); z['down hp'].append(r[t]['side'][1-me]['hp']); z['ticks to the end'].append(T[-1]-t); z['at tick'].append(t)
                z['shots a 100 ticks, ahead'].append((sum(k['side'][me]['fires']==1 for k in after),len(after))); z['shots a 100 ticks, down'].append((sum(k['side'][1-me]['fires']==1 for k in after),len(after)))
                z['frost a 100, ahead'].append((sum(k['side'][me]['fires']==0 for k in after),len(after))); z['frost a 100, down'].append((sum(k['side'][1-me]['fires']==0 for k in after),len(after)))
                z['push a 100, ahead'].append((sum(k['side'][me]['fires']==2 for k in after),len(after))); z['push a 100, down'].append((sum(k['side'][1-me]['fires']==2 for k in after),len(after)))
                z['in sight %'].append((sum(bool(k['side'][me]['sees']) for k in after),len(after))); z['tiles apart x100'].append((sum(k['gap'] for k in after),len(after)))
                z['healed, down side'].append(sum(max(0,y['side'][1-me]['hp']-x['side'][1-me]['hp']) for x,y in zip(after,after[1:]))); z['healed, ahead'].append(sum(max(0,y['side'][me]['hp']-x['side'][me]['hp']) for x,y in zip(after,after[1:])))
                f=[k for k in after[:12]]; z['first 12: in sight %'].append((sum(bool(k['side'][me]['sees']) for k in f),len(f))); z['first 12: tiles x100'].append((sum(k['gap'] for k in f),len(f)))
                z['first 12: ahead fires %'].append((sum(k['side'][me]['fires']>=0 for k in f),len(f))); z['gun ready in sight, not fired %'].append((sum(bool(k['side'][me]['sees']) and k['side'][me]['wait'][W]==0 and k['side'][me]['fires']!=1 for k in after),max(1,sum(bool(k['side'][me]['sees']) and k['side'][me]['wait'][W]==0 for k in after))))
                break
print('%-28s %14s %14s'%('','they are down','we are down'))
for k in Z['they are down']:
    f=lambda v:'%.1f'%(100*sum(x[0] for x in v)/max(1,sum(x[1] for x in v))) if isinstance(v[0],tuple) else ('%.2f+-%.2f'%(np.mean(v),1.96*np.std(v)/len(v)**.5))
    print('%-28s %14s %14s'%(k,f(Z['they are down'][k]),f(Z['we are down'][k])))
print('games',*(len(z['wins']) for z in Z.values()))
