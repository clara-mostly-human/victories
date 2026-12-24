# one scout game that ran over midnight UTC (its log is in two files): onebundle.py BOT MATCH OUT.zip
import sys,glob,gzip,re,zipfile,urllib.request
b,m,out=sys.argv[1:]; V='/Volumes/Projects/victris/'
S=re.compile(rb'token|authorization|bearer|secret|api[_-]?key|password|cookie',re.I)
log=''.join(l for f in sorted(glob.glob(V+f'logs/{b}/{b}-202*.jsonl'))[-2:] for l in open(f) if m in l).encode()
p={f'{m}.jsonl.gz':urllib.request.urlopen(f'https://victrisarena.com/replays/{m}.jsonl.gz',timeout=30).read(),f'{m}-{b}-ticks.jsonl':log,f'{m}-{b}-messages.jsonl.gz':open(glob.glob(f'{V}data/fights/*/{m}-{b}.jsonl.gz')[0],'rb').read()}
bad=[n for n,x in p.items() if S.search(gzip.decompress(x) if n.endswith('.gz') else x)]
if bad: sys.exit(f'NOT BUNDLED {bad}')
with zipfile.ZipFile(out,'w',zipfile.ZIP_DEFLATED) as z: [z.writestr(n,x) for n,x in p.items()]
print(out,log.count(b'"t":"tick"'),'ticks')
