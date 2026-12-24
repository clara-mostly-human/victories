# shock-trooper v16's finished columns games: bundles replay, tick log and message recording of each into out/live80, after a check for secrets.
#   live100.py bundle          makes what is missing, prints the new files
#   live100.py watch           waits until a songbird game or three games are finished and not bundled, then says so
import json,glob,os,sys,time,zipfile,gzip,re,urllib.request
O='/Volumes/Projects/infra/ha/out/live100/'; os.makedirs(O,exist_ok=True); V='/Volumes/Projects/victris/'
BOTS=(('shock-trooper',('v16','v17','v18','v19','v20','v21','v22','v23')),('spy-master',('v13','v14','v15','v16','v17','v18','v19')))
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
            if d.get('t')=='hello': cur=[l] if d['map']=='columns-21' and d['version'] in vs else None
            elif d.get('t')=='match' and cur is not None:
                cur.append(l); g[d['match']]=(dict(d,bot=bot),cur); cur=None
    return g
def name(m,d): return ("live220" if (d["bot"],d["version"]) in (("spy-master","v16"),("shock-trooper","v21"),("spy-master","v17"),("shock-trooper","v22"),("spy-master","v18"),("spy-master","v19"),("shock-trooper","v23")) else "live200" if (d["bot"],d["version"]) in (("spy-master","v15"),("shock-trooper","v20")) else "live160" if (d["bot"],d["version"])==("shock-trooper","v19") else "live140" if (d["bot"],d["version"]) in (("shock-trooper","v18"),("spy-master","v14")) else "live100")+f"-{m}-"+("spy-" if d["bot"]=="spy-master" else "")+f"{d['opponent']}-{d['result']}.zip"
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
