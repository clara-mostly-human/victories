import gzip,json,glob,collections
c=collections.defaultdict(list)
for f in sorted(glob.glob('/Volumes/Projects/victris/data/fights/2026-12-22/*-quarter-master.jsonl.gz')):
    m=None
    for l in gzip.open(f,'rt'):
        x=json.loads(l)
        if x['t']!='in': continue
        g=x['msg']
        if g.get('type')=='hello': m=g['map_name']
        if g.get('type')=='observation' and g['enemies']:
            c[m].append((g['tick'],g['enemies'][0]['hp'],sum(p.get('ready_in')==0 and p['kind']=='health' for p in g['pickups']))); break
for m,v in c.items():
    late=[t for t,h,p in v if t>=20]
    print(m,'games',len(v),'opponent first seen at tick 20 or later',len(late),'median first tick',sorted(t for t,_,_ in v)[len(v)//2],'examples',v[:6])
