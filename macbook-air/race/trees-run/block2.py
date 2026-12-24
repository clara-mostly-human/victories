# After the first game that ends past AFTER, when no new one has begun for 60 s: the jobs one after the other. Whatever runs is ended when a game begins.
import json,glob,os,subprocess,time,signal
D=os.path.expanduser('~/Projects/victris/race/'); L=[D+'trees-build/logs/foot-soldier/',D+'air-bot/logs/foot-soldier/']
AFTER=time.mktime((2026,12,23,17,10,0,0,0,-1))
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
g='g@450f512t8 g@450k2w1024f512t8 g@450k3w1024f512t8'.split()
env=dict(os.environ,NAME='warm',WAYS=' '.join(g+g[::-1]+g))
if os.path.exists(D+'trees-run/halt'): os.unlink(D+'trees-run/halt')
clock=subprocess.Popen(['python3',D+'trees-run/clock.py',D+'trees-run/warm/clock.txt'],cwd=D+'trees-run')
jobs=[('quality',['sh',D+'trees-run/quality/run.sh'],D+'trees-run/quality',os.environ),
      ('metal',['sh',D+'trees-run/metal.sh'],D+'trees-run',os.environ),
      ('steps',['sh',D+'trees-run/steps.sh'],D+'trees-run',os.environ),
      ('again',['sh',D+'trees-run/again.sh'],D+'trees-run',os.environ),
      ('warm',['sh',D+'trees-kit/trees.sh',D+'trees-build','speed'],D+'trees-run/warm',env)]
try:
    for name,cmd,where,en in jobs:
        if name=='again' and not os.path.exists(cmd[1]): continue
        out=open(D+f'trees-run/block-{name}.log','w'); p=subprocess.Popen(['caffeinate','-i']+cmd,cwd=where,env=en,stdout=out,stderr=subprocess.STDOUT,start_new_session=True); say(name,'started')
        while p.poll() is None:
            if state()[0]>begun:
                os.killpg(p.pid,signal.SIGTERM); say('a game began:',name,'ended before its time'); raise SystemExit
            time.sleep(1)
        say(name,'done, exit',p.returncode)
    say('the block is over')
finally: open(D+'trees-run/halt','w').close(); clock.terminate()
