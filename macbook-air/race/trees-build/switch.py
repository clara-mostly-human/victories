# After the end of the game under way: listener down, a short offline game on the open map with the new playbook against the old one, then the listener with the new playbook if the search played the unseen turns, with the old one if not.
import json,glob,os,re,subprocess,time,signal,sys
D=os.path.expanduser('~/Projects/victris/race/trees-build/'); os.chdir(D)
def say(*a): print(time.strftime('%H:%M:%S'),*a,flush=True)
def state():
    h=e=0
    for f in glob.glob('logs/foot-soldier/*.jsonl'):
        for l in open(f):
            if '"t":"tick"' in l: continue
            try: d=json.loads(l)
            except ValueError: continue
            if d.get('t')=='hello': h=max(h,d['ts']/1e3)
            elif 'final_tick' in d: e=max(e,d['ts']/1e3)
    return h,e
h0,e0=state(); say('waiting for the end of the game under way')
while True:
    h,e=state()
    if e>e0 and e>h: break
    time.sleep(.3)
pid=[int(l.split()[0]) for l in subprocess.run(['ps','axo','pid,command'],capture_output=True,text=True).stdout.split('\n') if 'link/brain_server.py' in l and 'caffeinate' not in l and 'Python' in l]
say('game over, listener down',pid)
for p in pid: os.kill(p,signal.SIGTERM)
time.sleep(1)
env=dict(os.environ,ARENA_MAPS='arena-21',ARENA_THINK='1',ARENA_STOP='60')
try: o=subprocess.run(['caffeinate','-i','field-marshal/target/release/arena','--pairs','1','--seed','21','--threads','1','--a','logs/flat-open.json','--b','logs/flat.json'],env=env,capture_output=True,text=True,timeout=150); o=o.stdout+o.stderr
except subprocess.TimeoutExpired as x: o='TIMEOUT '+str(x.stdout)[-2000:]
open('logs/open-check.log','w').write(o)
n=lambda w: int((re.search(r'^A '+w+r': (\d+) times',o,re.M) or [0,0])[1])
bad=re.search('TIMEOUT|panicked|came back|given up|cannot be true',o)
good=n('pv-gpu-flow-guess')>0 and not bad
say('check:', 'good' if good else 'NOT good','| A guess',n('pv-gpu-flow-guess'),'in sight',n('pv-gpu-flow'),'seek',n('seek'),'hold',n('hold'))
book='air-open-playbook.json' if good else 'air-groups-playbook.json'
s=open('start-brain.sh').read(); open('start-brain.sh','w').write(re.sub(r'air-\w+-playbook\.json',book,s))
subprocess.Popen(['sh','start-brain.sh'],stdout=open('logs/server.log','a'),stderr=subprocess.STDOUT,start_new_session=True)
say('listener up with',book)
