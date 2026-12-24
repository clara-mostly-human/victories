import time,subprocess
G='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'
while time.gmtime().tm_hour*60+time.gmtime().tm_min < 9*60+5: time.sleep(5)
log=open(G+'/gaps9.log').read().split(' queue: ')[-1]
if 'FINISHED' in log or 'queue empty' in log: raise SystemExit
while ' gap: ' in open(G+'/gaps9.log').read().splitlines()[-1]: time.sleep(1)
subprocess.run(['pkill','-f','gaps9.py q12.json']); time.sleep(1)
subprocess.Popen(['python3','-I','gaps9.py','q12.json','hold'],cwd=G,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
