import time,subprocess,os,re
G='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'; DEC='/private/tmp/claude-501/s/780094771699/scratchpad/v10d/DECIDED'
L=G+'/gaps14.log'
while True:
    t=open(L).read() if os.path.exists(L) else ''
    m=re.search(r'(\d\d):(\d\d):(\d\d)Z spy-master idle and held',t)
    if m:
        g=time.gmtime(); now=g.tm_hour*3600+g.tm_min*60+g.tm_sec; h=int(m[1])*3600+int(m[2])*60+int(m[3])
        if now-h>20*60: break
    time.sleep(5)
if not os.path.exists(DEC):
    r=subprocess.run(['/Volumes/Projects/victris/data/bin/fleet','resume','spy-master'],cwd='/Volumes/Projects/victris',capture_output=True,text=True)
    open(L,'a').write(time.strftime('%H:%M:%SZ',time.gmtime())+' WATCHDOG: no decision 13 min after hold start; fleet resume spy-master -> '+(r.stdout+r.stderr).strip()[:120]+'\n')
