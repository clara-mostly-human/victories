import time,subprocess,json,os
G='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'
while time.gmtime().tm_hour*60+time.gmtime().tm_min < 8*60+15: time.sleep(5)
log=open(G+'/gaps9.log').read().split('08:11:29Z queue')[-1]
if 'FINISHED' in log: raise SystemExit
# wait until no item is mid-run, then switch to the held queue
while True:
    t=open(G+'/gaps9.log').read().splitlines()[-1]
    if ' gap: ' not in t: break
    time.sleep(1)
subprocess.run(['pkill','-f','gaps9.py q9.json']); time.sleep(1)
subprocess.Popen(['python3','-I','gaps9.py','q9.json','hold'],cwd=G,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
