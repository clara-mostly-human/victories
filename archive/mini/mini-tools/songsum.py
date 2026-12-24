import glob
def LOGS(b): return sorted(glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-1*.jsonl')+glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-2027-*.jsonl'))[-2:]
def LINES(b):
    for f in LOGS(b): yield from open(f)
import json,re,sys
for bot,m in re.findall(r"\('([\w-]+)', '(\w+)'\)",sys.argv[1]):
    open('/private/tmp/claude-501/s/780094771699/scratchpad/songs-seen.txt','a').write(m+'\n')
    f=[]
    for l in LINES(bot):
        if m not in l: continue
        d=json.loads(l)
        if d.get('t')=='tick' and str(d.get('why','')).startswith('pv-gpu-flow'): f.append(d.get('fresh') or 0)
        if d.get('t')=='match':
            dm=d.get('damage') or {}; s=lambda p:sum(v for k,v in dm.items() if k.startswith(p))
            import time
            print(bot,m,d.get('result'),d.get('opponent'),d.get('map'),d.get('version'),time.strftime('%H:%MZ',time.gmtime(d['ts']/1000)),d.get('charge_ms'),'refused',d.get('server_refusals'),'dealt',s('dealt'),'taken',s('taken'))
    if f: print('  GPU search moves',len(f),'mean new lines',sum(f)//len(f))
