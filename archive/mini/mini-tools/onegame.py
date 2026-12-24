# bundles one game: onegame.py MATCH BOT OUTFILE
import sys,glob,gzip,zipfile,urllib.request,json,re,os
src=open('/private/tmp/claude-501/s/780094771699/scratchpad/pil90.py').read()
SECRET=eval(re.search(r'^SECRET\s*=\s*(.*)$',src,re.M).group(1),{'re':re})
m,bot,p=sys.argv[1:]; V='/Volumes/Projects/victris/'
rep=urllib.request.urlopen(f'https://victrisarena.com/replays/{m}.jsonl.gz',timeout=30).read()
rec=open(glob.glob(f'{V}data/fights/*/{m}-{bot}.jsonl.gz')[0],'rb').read()
log=''.join(l for f in sorted(glob.glob(f'{V}logs/{bot}/{bot}-2026-12-2[23].jsonl')) for l in open(f) if m in l).encode()
parts={f'{m}.jsonl.gz':rep,f'{m}-{bot}-ticks.jsonl':log,f'{m}-{bot}-messages.jsonl.gz':rec}
raw=lambda n,b: gzip.decompress(b) if n.endswith('.gz') else b
bad=[n for n,b in parts.items() if SECRET.search(raw(n,b))]
if bad: sys.exit(f'NOT BUNDLED, look first: {bad}')
with zipfile.ZipFile(p,'w',zipfile.ZIP_DEFLATED) as z:
    for n,b in parts.items(): z.writestr(n,b)
print(p,os.path.getsize(p),'log lines',log.count(b'\n'))
