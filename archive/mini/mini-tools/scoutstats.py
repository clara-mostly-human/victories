import json,sys,statistics as st,collections
bot,ver=sys.argv[1],sys.argv[2]
day=sys.argv[3] if len(sys.argv)>3 else '2026-12-22'
M=collections.OrderedDict()
for l in open(f'/Volumes/Projects/victris/logs/{bot}/{bot}-{day}.jsonl'):
    try:d=json.loads(l)
    except:continue
    if d.get('version')!=ver: continue
    m=d.get('match')
    if not m: continue
    r=M.setdefault(m,{'map':None,'us':[],'fresh':[],'why':collections.Counter(),'end':None})
    if d.get('t')=='hello': r['map']=d.get('map')
    elif d.get('t')=='tick':
        if 'us' in d: r['us'].append(d['us']/1000)
        if d.get('fresh') is not None: r['fresh'].append(d['fresh'])
        r['why'][d.get('why')]+=1
    elif d.get('t')=='match': r['end']=d
for m,r in M.items():
    us=sorted(r['us']); fr=sorted(r['fresh']); e=r['end'] or {}
    p=lambda a,q: a[min(len(a)-1,int(len(a)*q))] if a else None
    gw={k:v for k,v in r['why'].items() if k and k.startswith('pv')}
    print(f"{m} {r['map']} {'done' if e else 'live'} result={e.get('result')} ticks={len(us)} think p50={p(us,.5):.0f} p99={p(us,.99):.0f} max={us[-1] if us else 0:.0f} >510={sum(1 for x in us if x>510)} fresh_med={p(fr,.5)} lost_turns={e.get('charge_ms',{}).get('lost_turns')} charge_p99={e.get('charge_ms',{}).get('p99')} why={dict(gw)}")
