import json,collections
def P(a,q): a=sorted(a); return a[min(len(a)-1,int(len(a)*q))] if a else 0
M=collections.OrderedDict()
for l in open('/Volumes/Projects/victris/logs/spy-master/spy-master-2026-12-22.jsonl'):
    if '"version":"v9"' not in l: continue
    d=json.loads(l); m=d.get('match')
    if not m: continue
    r=M.setdefault(m,{'map':None,'by':collections.defaultdict(list),'us':[],'end':None})
    if d['t']=='hello': r['map']=d['map']
    elif d['t']=='tick':
        r['us'].append(d.get('us',0)/1000); r['by'][d.get('why')].append(d.get('fresh') or 0)
    elif d['t']=='match': r['end']=d
for m,r in M.items():
    us=r['us']; e=r['end'] or {}
    print(m,r['map'],'done' if e else 'live',e.get('result'),e.get('opponent'),'ticks',len(us),'think p50 %.0f p99 %.0f max %.0f'%(P(us,.5),P(us,.99),max(us or [0])),'>510',sum(x>510 for x in us),'lost_turns',(e.get('charge_ms') or {}).get('lost_turns'),'refusals',e.get('server_refusals'))
    print('   ',{w:(len(f),P(f,.5)) for w,f in sorted(r['by'].items(),key=lambda x:-len(x[1])) if w and w.startswith('pv')})
