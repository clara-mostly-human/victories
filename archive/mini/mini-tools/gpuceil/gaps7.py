# mini-check parts 1..5 of 435299d15 in ordinary gaps (shock-trooper and spy-master idle); a cut part is retried with fewer moves.
import os,subprocess,time,signal
D='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
FM='/Volumes/Projects/victris-flow3/field-marshal'; N='/Volumes/Projects/victris/data/scout-nets/big-gpu'; SP=FM+'/target/release/examples/speed'
B='/private/tmp/claude-501/s/780094771699/scratchpad/flow3-build.log'
while 'BUILD_OK' not in open(B).read():
    if 'could not compile' in open(B).read(): raise SystemExit('build failed')
    time.sleep(5)
subprocess.run(['pkill','-f','gaps6.py'])
parts=[(5,{},'1000000','3')]+[(100+p,{},'','') for p in (4,1,5,7,6,2,3)]+[(3,{},'500000','2'),(1,{},'1000000','2'),(4,{},'250000','2'),(2,{'GPUSEARCH_TRACKED':'1'},'1000000','2')]
def state(b):
    with open(L%(b,b),'rb') as f:
        f.seek(0,2); n=f.tell(); f.seek(max(0,n-400000)); lines=f.read().decode(errors='ignore').splitlines()
    for l in reversed(lines):
        if '"t":"match"' in l: return 'idle'
        if '"t":"hello"' in l or '"t":"tick"' in l: return 'busy'
    return 'idle'
log=open(os.path.join(D,'gaps7.log'),'a')
def say(*a): print(time.strftime('%H:%M:%SZ',time.gmtime()),*a,file=log,flush=True)
def snap():
    sw=subprocess.run(['sysctl','-n','vm.swapusage'],capture_output=True,text=True).stdout.split('free')[0].strip()
    mp=subprocess.run(['memory_pressure','-Q'],capture_output=True,text=True).stdout.strip().splitlines()[-1:]
    return '%s | %s | qm %s'%(sw,' '.join(mp),state('quarter-master'))
say('built bdf735a58; waiting for gaps'); ticks={}
t0=time.time()
while parts and time.time()-t0<7200:
    if [state('shock-trooper'),state('spy-master')]==['idle','idle']:
        k,env,room,ahead=parts[0]; t=ticks.get(k,15)
        say('gap: part',k,'ticks',t,'|',snap())
        fn=os.path.join(D,'mini-part%d.txt'%k); out=open(fn,'w'); ts=time.time()
        cmd=['zsh','./run.sh',str(k-100)] if k>100 else [FM+'/target/release/examples/steps',N,'arena-21'] if k==6 else [SP,N,'450','100',room,str(t),ahead]
        p=subprocess.Popen(cmd,cwd='/private/tmp/claude-501/s/780094771699/scratchpad/ane/run' if k>100 else FM,env=dict(os.environ,RUST_BACKTRACE='1',**env),stdout=out,stderr=subprocess.STDOUT,start_new_session=True); stopped=False
        while p.poll() is None:
            time.sleep(0.25)
            if 'busy' in [state('shock-trooper'),state('spy-master')]: os.killpg(p.pid,signal.SIGTERM); p.wait(); stopped=True; say('STOPPED part',k,'after %.1fs'%(time.time()-ts)); break
            if time.time()-ts>90: os.killpg(p.pid,signal.SIGKILL); p.wait(); stopped=True; say('KILLED part',k,'at 90 s'); break
        if stopped:
            got=open(fn).read().count('new lines a move')
            ticks[k]={15:10,10:6}.get(t,4)
            if got: os.rename(fn,fn.replace('.txt','-cut%d.txt'%t)); say('  (kept %d maps from the cut run)'%got)
        else:
            say('FINISHED part',k,'in %.1fs exit'%(time.time()-ts),p.returncode,'|',snap()); parts.pop(0)
        time.sleep(2)
    time.sleep(0.4)
say('done' if not parts else 'gave up')
