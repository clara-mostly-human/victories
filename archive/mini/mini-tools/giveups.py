# per scout and game since its version began: "no answer" lines in run.log (tied to a game by the result line that follows) and the turns played by the older search (pv-gpu, pv...), with and without a build beside
import json,re,collections,datetime,sqlite3,os,sys
os.chdir('/Volumes/Projects/victris')
T=lambda s: datetime.datetime.strptime('2026-12-23 '+s,'%Y-%m-%d %H:%M').timestamp()*1000
W=[(T(a),T(b)) for a,b in (x.split('-') for x in sys.argv[1:])]
V=[('spy-master','v18'),('spy-master','v19'),('shock-trooper','v23'),('quarter-master','v13'),('quarter-master','v15')]
c=sqlite3.connect('file:data/fleet.db?mode=ro',uri=True)
for b,v in V:
    L=open(f'logs/{b}/run.log',errors='replace').read().splitlines()
    st=[i for i,l in enumerate(L) if 'supervisor: started' in l]
    i0=max(i for i in st if f' as {v},' in L[i]); later=[i for i in st if i>i0]; L=L[i0:later[0] if later and v!=V[-1][1] else None]
    runs=[]; cur=[0,0,[]]
    for l in L:
        if 'no answer in' in l and l.startswith('gpu: '): cur[1]+=1; cur[2].append('off' if '; off' in l else l.split(' on ')[-1].split(' (')[0])
        elif 'no answer' in l: cur[0]+=1
        m=re.match(r'\[[a-z-]+\] (win|loss|draw) vs (\S+) on (\S+) \(\S+ tick (\d+)\)',l) or re.match(r'\[[a-z-]+\] (win|loss|draw) vs (\S+) on (\S+) \(.*tick (\d+)',l)
        if m: runs.append((m.groups(),cur)); cur=[0,0,[]]
    G=collections.OrderedDict(); t=None
    for l in open(f'logs/{b}/{b}-2026-12-23.jsonl'):
        if '"t":"tick"' in l:
            d=json.loads(l)
            if d.get('version')!=v: continue
            g=G.setdefault(d['match'],{'old':0,'n':0,'t0':d['ts'],'t1':0,'last':0}); g['n']+=1; g['t1']=d['ts']; g['last']=d['tick']; g['oldt']=g.get('oldt',[])
            if d['why'].startswith('pv') and 'flow' not in d['why']: g['old']+=1; g['oldt'].append(d['tick'])
    ms=list(G); ended=ms[:len(runs)] if len(ms)>=len(runs) else ms
    # a game may be missing on one side: line both lists up by the last tick
    j=0; R2=[]; M2=[]
    for m in ms:
        for k in range(j,min(j+3,len(runs))):
            if abs(int(runs[k][0][3])-G[m]['last'])<=2:
                for q in range(j,k): runs[k][1][0]+=runs[q][1][0]; runs[k][1][1]+=runs[q][1][1]
                R2.append(runs[k]); M2.append(m); j=k+1; break
    runs,ms=R2,M2
    ok=sum(abs(int(r[0][3])-G[m]['last'])<=2 for r,m in zip(runs,ms))
    print(f'== {b} {v}: games in the tick log {len(ms)}, results in run.log {len(runs)}, matched by last tick {ok}, still open: {cur[:2]}')
    tot=collections.Counter()
    for r,m in zip(runs,ms):
        g=G[m]; load=any(g['t0']<z and g['t1']>a for a,z in W); k='build' if load else 'quiet'
        tot[k,'games']+=1; tot[k,'turns']+=g['n']; tot[k,'giveups']+=r[1][1]; tot[k,'old']+=g['old']; tot[k,'hit']+=(r[1][1]>0)
        if r[1][1] and (b!='quarter-master' or '-v' in sys.argv): print('  ',m,datetime.datetime.fromtimestamp(g['t0']/1000).strftime('%H:%M'),k,r[0][0],r[0][1],r[0][2],'give-ups',r[1][1],'turns on the older search',g['old'],g['oldt'][:12])
    for k in ('quiet','build'):
        if tot[k,'games']: print('  ',k,{x:tot[k,x] for x in ('games','hit','turns','giveups','old')},'give-ups per 1000 turns %.2f'%(1000*tot[k,'giveups']/tot[k,'turns']),'older search %.1f%%'%(100*tot[k,'old']/tot[k,'turns']))
