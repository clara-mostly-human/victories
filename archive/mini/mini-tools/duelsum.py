# duelsum.py DUEL.log LOGS: score, late and refused turns, and per side and map the new lines a move, turns on the older search and move times
import json,sys,glob,collections
g=[json.loads(l) for l in open(sys.argv[1]) if l[0]=='{']; c=collections.Counter((d['map'],d['result']) for d in g); t=collections.Counter(d['result'] for d in g)
print(len(g),'games, new one',dict(t),{f'{m} {r}':n for (m,r),n in sorted(c.items())})
print('longest turn new/old',max(d['a_ms']['max'] for d in g),max(d['b_ms']['max'] for d in g),'late',sum(d['a_timeouts'] for d in g),sum(d['b_timeouts'] for d in g),'refused',sum(d['a_refused'] for d in g),sum(d['b_refused'] for d in g))
R={}
for side in ('new','old'):
    n=collections.defaultdict(lambda:[0,0,0,0]); w=collections.Counter(); ms=[]
    for f in glob.glob(f'{sys.argv[2]}/{side}/*.jsonl')+glob.glob(f'{sys.argv[2]}/{side}/*/*.jsonl'):
        k=None
        for l in open(f):
            if '"t":"hello"' in l: k=json.loads(l)['map']
            elif '"t":"tick"' in l:
                d=json.loads(l); w[d['why']]+=1; r=n[k]
                if d['why'].startswith('pv'): r[2]+=1; r[3]+='flow' not in d['why']; ms.append(d['us']/1000)
                if d['why'].startswith('pv') and (d.get('fresh') or 0)>0: r[0]+=d['fresh']; r[1]+=1
    ms.sort(); R[side]=n; print(side,{m:f'{a/b/1000:.0f}k in {b} moves, {o} on the older search' for m,(a,b,s,o) in sorted(n.items()) if b},'ms median %.0f 99%% %.0f longest %.0f'%(ms[len(ms)//2],ms[len(ms)*99//100],ms[-1]),dict(w))
for m in sorted(R['new']):
    a,b=R['new'][m],R['old'].get(m)
    if b and a[1] and b[1]: print(m,'new against old %+.1f%%'%(100*((a[0]/a[1])/(b[0]/b[1])-1)))
A=[sum(v[i] for v in R['new'].values()) for i in (0,1)]; B=[sum(v[i] for v in R['old'].values()) for i in (0,1)]; print('all, new against old %+.1f%%'%(100*((A[0]/A[1])/(B[0]/B[1])-1)))
