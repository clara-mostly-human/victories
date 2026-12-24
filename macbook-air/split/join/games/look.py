# numbers of a duel: python3 -I games/look.py NAME   (reads games/NAME.txt and the logs of both sides)
import json,sys,glob,collections,math
name=sys.argv[1]; d='games/'
G=[json.loads(l) for l in open(d+name+'.txt') if '"result"' in l]
b=sum(g['result']=='loss' for g in G); a=sum(g['result']=='win' for g in G); n=len(G)
if n:
    p=(b+1)/(n+2) if n else 0; w=1.96*math.sqrt(p*(1-p)/(n+3))
    print(f'{name}: b {b} won, {a} lost, {n-a-b} drawn; share {(b+(n-a-b)/2)/n:.0%} ({max(0,p-w):.0%} to {min(1,p+w):.0%})')
    for g in G:
        s=g.get('stats'); print(g['game'],g['map'],'b won' if g['result']=='loss' else 'a won' if g['result']=='win' else 'draw',g['ticks'],g['reason'],'timeouts',g['a_timeouts'],g['b_timeouts'],'max ms',g['a_ms']['max'],g['b_ms']['max'], '' if not s else {k:(v,s['b'].get(k)) for k,v in s['a'].items() if isinstance(v,(int,float)) and k not in('id',)})
for side in 'ab':
    T=[json.loads(l) for f in glob.glob(d+f'logs-{name}-{side}/*.jsonl') for l in open(f)]
    T=[l for l in T if l.get('t')=='tick']
    if not T: continue
    q=lambda x,p: sorted(x)[min(len(x)-1,int(p*len(x)))] if x else None
    fr=[l['fresh'] for l in T if l.get('fresh') and l['why'].startswith('pv-gpu-flow') and 'guess' not in l['why']]
    print(side,len(T),'ticks; lines median',q(fr,.5),'of',len(fr),'; ms median',q([l['us'] for l in T if l.get('fresh')],.5)/1e3,'99%',q([l['us'] for l in T if l.get('fresh')],.99)/1e3,'max',max(l['us'] for l in T)/1e3)
    print('  ',dict(collections.Counter(l['why'] for l in T).most_common(12)))
    S=[l['solver'] for l in T if l.get('solver')]
    if S:
        print('   solver: ticks',dict(collections.Counter(x.get('ticks') for x in S)),'changed the move',sum(bool(x.get('changed')) for x in S),'left',round(sum(x['left'][0] for x in S if x.get('left'))/max(1,sum(x['turns'][0] for x in S if x.get('turns'))),3))
        for t in (3,4,5): 
            m=[x['ms'] for x in S if x.get('ticks')==t]; print('   last word at',t,'ticks:',len(m),'ms median',q(m,.5),'90%',q(m,.9))
