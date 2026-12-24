# After the first game that ends past AFTER, when no new one has begun for 60 s: the jobs one after the other. Whatever runs is ended when a game begins.
import json,glob,os,subprocess,sys,time,signal
D=os.path.expanduser('~/Projects/victris/race/'); L=[D+'trees-build/logs/foot-soldier/',D+'air-bot/logs/foot-soldier/']
AFTER=time.mktime(time.strptime(time.strftime('%Y-%m-%d ')+sys.argv[1],'%Y-%m-%d %H:%M'))  # block4.py HH:MM
def state():
    hello=end=0
    for f in sum((glob.glob(l+'*.jsonl') for l in L),[]):
        for l in open(f):
            if '"t":"tick"' in l: continue
            try: d=json.loads(l)
            except ValueError: continue
            if d.get('t')=='hello': hello=max(hello,d['ts']/1e3)
            elif 'final_tick' in d: end=max(end,d['ts']/1e3)
    return hello,end
def say(*a): print(time.strftime('%H:%M:%S'),*a,flush=True)
say('waiting')
while True:
    h,e=state()
    if e>AFTER and e>h and time.time()-e>=60: break
    time.sleep(2)
say('the block begins'); begun=h
if os.path.exists(D+'trees-run/halt'): os.unlink(D+'trees-run/halt')
clock=subprocess.Popen(['python3',D+'trees-run/clock.py',D+'trees-run/three/clock.txt'],cwd=D+'trees-run')
jobs=[('three',['sh',D+'trees-run/three.sh'],D+'trees-run',os.environ,500),
      ('core',['sh',D+'trees-run/core.sh'],D+'trees-run',os.environ,120)]
stop=time.time()+640
try:
    for name,cmd,where,en,most in jobs:
        out=open(D+f'trees-run/block-{name}.log','w'); p=subprocess.Popen(['caffeinate','-i']+cmd,cwd=where,env=en,stdout=out,stderr=subprocess.STDOUT,start_new_session=True); say(name,'started'); t0=time.time()
        while p.poll() is None:
            if state()[0]>begun:
                os.killpg(p.pid,signal.SIGTERM); say('a game began:',name,'ended before its time'); raise SystemExit
            if time.time()-t0>most or time.time()>stop: os.killpg(p.pid,signal.SIGTERM); say(name,'ended: out of time'); p.wait(); break
            time.sleep(1)
        say(name,'done, exit',p.returncode)
    say('the block is over')
finally: open(D+'trees-run/halt','w').close(); clock.terminate()
