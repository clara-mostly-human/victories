# Run ./ceiling PART, one part per gap, parts 2, 1, 3, only while neither shock-trooper nor spy-master is in a match;
# kill it if one starts (the part is retried in a later gap). Give up after 60 min.
import os,subprocess,time,signal
D=os.path.dirname(os.path.abspath(__file__))
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
def state(b):
    with open(L%(b,b),'rb') as f:
        f.seek(0,2); n=f.tell(); f.seek(max(0,n-400000)); lines=f.read().decode(errors='ignore').splitlines()
    for l in reversed(lines):
        if '"t":"match"' in l: return 'idle'
        if '"t":"hello"' in l or '"t":"tick"' in l: return 'busy'
    return 'idle'
log=open(os.path.join(D,'gap.log'),'a')
def say(*a): print(time.strftime('%H:%M:%SZ',time.gmtime()),*a,file=log,flush=True)
t0=time.time(); todo=['2','1','3']; say('watching for gaps')
while todo and time.time()-t0<3600:
    if [state('shock-trooper'),state('spy-master')]==['idle','idle']:
        part=todo[0]; say('gap: both idle, starting part',part)
        out=open(os.path.join(D,f'part{part}.txt'),'w')
        p=subprocess.Popen(['./ceiling',part],cwd=D,stdout=out,stderr=subprocess.STDOUT)
        stopped=False
        while p.poll() is None:
            time.sleep(0.25)
            s=[state('shock-trooper'),state('spy-master')]
            if 'busy' in s: p.send_signal(signal.SIGTERM); p.wait(); stopped=True; say('STOPPED part',part,': a match started',s); break
        if not stopped: say('FINISHED part',part,'exit',p.returncode); todo.pop(0)
        time.sleep(2)
    time.sleep(0.5)
say('done' if not todo else 'gave up after 60 min, left: '+','.join(todo))
