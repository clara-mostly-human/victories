# items from argv file (json list of [name, cmd, cwd, ticks_index or -1]) in ordinary gaps; a cut item is retried with fewer ticks.
import os,subprocess,time,signal,json,sys
D='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
items=json.load(open(sys.argv[1]))
def state(b):
    with open(L%(b,b),'rb') as f:
        f.seek(0,2); n=f.tell(); f.seek(max(0,n-400000)); lines=f.read().decode(errors='ignore').splitlines()
    for l in reversed(lines):
        if '"t":"match"' in l: return 'idle'
        if '"t":"hello"' in l or '"t":"tick"' in l: return 'busy'
    return 'idle'
log=open(os.path.join(D,'gaps8.log'),'a')
def say(*a): print(time.strftime('%H:%M:%SZ',time.gmtime()),*a,file=log,flush=True)
def snap():
    sw=subprocess.run(['sysctl','-n','vm.swapusage'],capture_output=True,text=True).stdout.split('free')[0].strip()
    mp=subprocess.run(['memory_pressure','-Q'],capture_output=True,text=True).stdout.strip().splitlines()[-1:]
    return '%s | %s | qm %s'%(sw,' '.join(mp),state('quarter-master'))
say('queue:',[i[0] for i in items]); t0=time.time()
while items and time.time()-t0<7200:
    if [state('shock-trooper'),state('spy-master')]==['idle','idle']:
        name,cmd,cwd,ti=items[0]
        say('gap:',name,' '.join(cmd[1:]),'|',snap())
        fn=os.path.join(D,name+'.txt'); out=open(fn,'w'); ts=time.time()
        p=subprocess.Popen(cmd,cwd=cwd,env=dict(os.environ,RUST_BACKTRACE='1'),stdout=out,stderr=subprocess.STDOUT,start_new_session=True); stopped=False
        while p.poll() is None:
            time.sleep(0.25)
            if 'busy' in [state('shock-trooper'),state('spy-master')]: os.killpg(p.pid,signal.SIGTERM); p.wait(); stopped=True; say('STOPPED',name,'after %.1fs'%(time.time()-ts)); break
            if time.time()-ts>150: os.killpg(p.pid,signal.SIGKILL); p.wait(); stopped=True; say('KILLED',name,'at 150 s'); break
        if stopped:
            if ti>=0:
                t=int(cmd[ti]); cmd[ti]=str({8:5,5:3,24:15,15:10,10:6}.get(t,max(2,t-1)))
            os.rename(fn,fn.replace('.txt','-cut%d.txt'%int(time.time())))
        else:
            say('FINISHED',name,'in %.1fs exit'%(time.time()-ts),p.returncode,'|',snap()); items.pop(0)
        time.sleep(2)
    time.sleep(0.4)
say('queue empty' if not items else 'gave up')
