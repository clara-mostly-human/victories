# shock-trooper v16's finished columns games: bundles replay, tick log and message recording of each into out/live80, after a check for secrets.
#   live100.py bundle          makes what is missing, prints the new files
#   live100.py watch           waits until a songbird game or three games are finished and not bundled, then says so
import json,glob,os,sys,time,zipfile,gzip,re,urllib.request
O='/Volumes/Projects/infra/ha/out/qm13/'; os.makedirs(O,exist_ok=True); V='/Volumes/Projects/victris/'
BOTS=(('quarter-master',('v13','v15')),)
def games():
    g={}
    for f,bot,vs in [(f,b,v) for b,v in BOTS for f in sorted(glob.glob(V+f'logs/{b}/{b}-202*.jsonl'))[-2:]]:
        cur=None
        for l in open(f):
            if not any(f'"{v}"' in l for v in vs): continue
            if '"t":"tick"' in l:
                if cur: cur.append(l)
                continue
            try: d=json.loads(l)
            except ValueError: continue
            if d.get('t')=='hello': cur=[l] if d['map'] in ('columns-21','pillars-21') and d['version'] in vs else None
            elif d.get('t')=='match' and cur is not None:
                cur.append(l); g[d['match']]=(dict(d,bot=bot),cur); cur=None
    return g
def name(m,d): return ('0-' if 'bird' in d['opponent'] else '1-')+d['map'][:7]+'-qm13-'+m+'-'+d['opponent']+'-'+d['result']+'.zip'
SECRET=re.compile(rb'token|authorization|bearer|secret|api[_-]?key|password|cookie',re.I)
if sys.argv[1]=='watch':
    while True:
        w=[(m,d) for m,(d,_) in games().items() if not os.path.exists(O+name(m,d))]
        if any('bird' in d['opponent'] or d['result']!='win' for _,d in w): print('LIVE100',[m for m,_ in w]); break
        time.sleep(30)
else:
    toks=[]
    for m,(d,ls) in games().items():
        p=O+name(m,d)
        if os.path.exists(p): continue
        rep=urllib.request.urlopen(f'https://victrisarena.com/replays/{m}.jsonl.gz',timeout=30).read()
        rec=open(glob.glob(f'{V}data/fights/*/{m}-{d["bot"]}.jsonl.gz')[0],'rb').read()
        log=''.join(ls).encode(); parts={f'{m}.jsonl.gz':rep,f'{m}-{d["bot"]}-ticks.jsonl':log,f'{m}-{d["bot"]}-messages.jsonl.gz':rec}
        bad=[(n,sorted({x.group().decode() for x in SECRET.finditer(gzip.decompress(b) if n.endswith('.gz') else b)})) for n,b in parts.items() if SECRET.search(gzip.decompress(b) if n.endswith('.gz') else b)]
        if bad: print('NOT BUNDLED, look first:',m,bad); continue
        with zipfile.ZipFile(p,'w',zipfile.ZIP_DEFLATED) as z:
            for n,b in parts.items(): z.writestr(n,b)
        print(p,d['map'],d['opponent'],d['result'],'ticks',len(ls)-2,'bytes',os.path.getsize(p))
