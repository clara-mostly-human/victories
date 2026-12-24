import json,sys,re,collections
T=sys.argv[1]; got=collections.OrderedDict()
for l in open(T,errors='replace'):
    if 'read_project_file' not in l: continue
    try: c=json.loads(l).get('message',{}).get('content',[])
    except Exception: continue
    if isinstance(c,str): continue
    for b in c:
        if b.get('type')=='tool_use' and b['name'].endswith('read_project_file'): got.setdefault(b['input'].get('path',''),0)
g=collections.Counter()
for p in got: g[re.sub(r'\d+(?=of|\.az|$)','#',p.rsplit('/',1)[0] if '/' in p else re.sub(r'\d\dof','#of',p))]+=1
for k,n in sorted(g.items()): print(n,k)
open('out/got.txt','w').write('\n'.join(got))
