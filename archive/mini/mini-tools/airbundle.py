# foot-soldier's games for the Air: replay, message recording, the mini's tick log and who played each turn, zipped after a check for secrets.  airbundle.py NAME=MATCH ...
import sys,glob,gzip,re,json,zipfile,urllib.request,collections
O='/Volumes/Projects/infra/ha/out/air/'; V='/Volumes/Projects/victris/'
SECRET=re.compile(rb'token|authorization|bearer|secret|api[_-]?key|password|cookie',re.I)
for a in sys.argv[1:]:
    n,m=a.split('=')
    rep=urllib.request.urlopen(f'https://victrisarena.com/replays/{m}.jsonl.gz',timeout=30).read()
    rec=open(glob.glob(f'{V}data/fights/*/{m}-foot-soldier.jsonl.gz')[0],'rb').read()
    log=''.join(l for l in open(sorted(glob.glob(V+'logs/foot-soldier/foot-soldier-*.jsonl'))[-1]) if m in l)
    who=[l for l in open(V+'logs/foot-soldier/link.jsonl') if m in l]
    parts={f'{m}.jsonl.gz':rep,f'{m}-foot-soldier-messages.jsonl.gz':rec,f'{m}-mini-ticks.jsonl':log.encode(),f'{m}-who-played.jsonl':''.join(who).encode()}
    bad=[k for k,b in parts.items() if SECRET.search(gzip.decompress(b) if k.endswith('.gz') else b)]
    if bad: print('NOT BUNDLED',m,bad); continue
    with zipfile.ZipFile(O+n+'.zip','w',zipfile.ZIP_DEFLATED) as z:
        for k,b in parts.items(): z.writestr(k,b)
    t=[json.loads(l) for l in who]; t=[x for x in t if x['t']=='turn']; ms=sorted(x['ms'] for x in t if x['by']=='far')
    late=[json.loads(l) for l in log.splitlines() if '"t":"tick"' in l]
    print(O+n+'.zip',dict(collections.Counter(x['by'] for x in t)),'Air ms median',ms[len(ms)//2],'99%',ms[len(ms)*99//100],'longest',ms[-1],'mini lines',round(sum(x.get('fresh') or 0 for x in late if (x.get('fresh') or 0)>0)/max(1,sum((x.get('fresh') or 0)>0 for x in late))))
