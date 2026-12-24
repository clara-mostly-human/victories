# After the second finished game, when no new one has begun for 60 s: the groups timing, then the marshal tests. Whatever runs is ended when a game begins.
import json,glob,os,subprocess,time,signal
D=os.path.expanduser('~/Projects/victris/race/'); L=D+'air-bot/logs/foot-soldier/'
def state():
    hello=ends=0; last=0
    for f in sorted(glob.glob(L+'*.jsonl')):
        for l in open(f):
            try: d=json.loads(l)
            except ValueError: continue
            hello+=d.get('t')=='hello'; ends+='final_tick' in d and d.get('t')!='tick'; last=max(last,d.get('ts',0))
    return hello,ends,last/1e3
def say(*a): print(time.strftime('%H:%M:%S'),*a,flush=True)
say('waiting',state())
while True:
    h,e,t=state()
    if e>=2 and h==e and time.time()-t>=60: break
    time.sleep(2)
say('the block begins',state()); begun=h
env=dict(os.environ,NAME='groups',WAYS='g@450f512 g@450f512t8 g@450k2w1024f512t8 g@450k3w1024f512t8 g@450k4w1024f512 g@450k4w1024f512t8 g@450f512')
jobs=[('groups',['caffeinate','-i','sh',D+'trees-kit/trees.sh',D+'trees-build','speed'],D+'trees-run/groups',env),
      ('tests',['caffeinate','-i','cargo','test','--release','-p','marshal','--no-fail-fast'],D+'trees-build/field-marshal',dict(os.environ))]
for name,cmd,where,en in jobs:
    out=open(D+f'trees-run/block-{name}.log','w'); p=subprocess.Popen(cmd,cwd=where,env=en,stdout=out,stderr=subprocess.STDOUT,start_new_session=True); say(name,'started')
    while p.poll() is None:
        if state()[0]>begun:
            os.killpg(p.pid,signal.SIGTERM); say('a game began:',name,'ended before its time'); raise SystemExit
        time.sleep(1)
    say(name,'done, exit',p.returncode)
say('the block is over')
