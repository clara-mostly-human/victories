# ends.py NAME..: games from real positions with 10 to 40 hp on both sides, both seats: won, lost, and the same starts compared
import json,sys,glob,collections
R={}
for n in sys.argv[1:]:
    r=collections.defaultdict(list)
    for d in glob.glob(f'end/{n}')+glob.glob(f'end/{n}[b-f]'):
        for p in glob.glob(d+'/rep/*'):
            L=open(p).read().split('\n'); h=json.loads(L[0]); a=[b['name'] for b in h['bots']].index('A'); e=json.loads([x for x in L if x.strip()][-1]); w=e.get('winner',e.get('result',{}).get('winner') if isinstance(e.get('result'),dict) else None)
            r[h['seed'],a].append(1 if w==a+1 else 0 if w in (1,2) else .5)
    v=[x for k in r.values() for x in k]; m=sum(v)/max(len(v),1); print('%-4s %4d games: won %d lost %d drawn %d = %.1f%% +-%.1f'%(n,len(v),v.count(1),v.count(0),v.count(.5),100*m,196*(m*(1-m)/max(len(v),1))**.5)); R[n]={k:sum(x)/len(x) for k,x in r.items()}
N=sys.argv[1:]
for n in N[1:]:
    K=[k for k in R[n] if k in R[N[0]]]; d=[R[n][k]-R[N[0]][k] for k in K]; m=sum(d)/max(len(d),1); print('%s less %s on %d same starts: %+.1f +-%.1f points'%(n,N[0],len(K),100*m,196*(sum((x-m)**2 for x in d)/max(len(d),1)**2)**.5))
