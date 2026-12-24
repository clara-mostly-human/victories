# one speed run of d33ce3e1f in an ordinary gap (shock-trooper and spy-master idle), with memory and who-has-the-GPU noted
import os,subprocess,time,signal
D='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
FM='/Volumes/Projects/victris-flow2/field-marshal'; N='/Volumes/Projects/victris/data/scout-nets/big-gpu'
B='/private/tmp/claude-501/s/780094771699/scratchpad/flow2-build.log'
while 'TESTBUILD_OK' not in open(B).read():
    if 'error' in open(B).read().split('BUILD_OK')[0] and 'could not compile' in open(B).read(): raise SystemExit('build failed')
    time.sleep(5)
def state(b):
    with open(L%(b,b),'rb') as f:
        f.seek(0,2); n=f.tell(); f.seek(max(0,n-400000)); lines=f.read().decode(errors='ignore').splitlines()
    for l in reversed(lines):
        if '"t":"match"' in l: return 'idle'
        if '"t":"hello"' in l or '"t":"tick"' in l: return 'busy'
    return 'idle'
log=open(os.path.join(D,'gaps6.log'),'a')
def say(*a): print(time.strftime('%H:%M:%SZ',time.gmtime()),*a,file=log,flush=True)
def snap():
    sw=subprocess.run(['sysctl','-n','vm.swapusage'],capture_output=True,text=True).stdout.strip()
    mp=subprocess.run(['memory_pressure','-Q'],capture_output=True,text=True).stdout.strip().splitlines()[-1:]
    ld=subprocess.run(['sysctl','-n','vm.loadavg'],capture_output=True,text=True).stdout.strip()
    return 'swap %s | %s | load %s | bots %s'%(sw,' '.join(mp),ld,{b:state(b) for b in ('shock-trooper','spy-master','quarter-master')})
say('built; waiting for a gap'); t0=time.time(); tries=0
while time.time()-t0<3600 and tries<12:
    if [state('shock-trooper'),state('spy-master')]==['idle','idle']:
        tries+=1; say('gap: speed d33ce3e1f patience 2 s, try',tries,'|',snap())
        out=open(os.path.join(D,'diag-patience2.txt'),'w'); ts=time.time()
        p=subprocess.Popen(['/private/tmp/claude-501/s/780094771699/scratchpad/speed-patience2',N,'450','100','1000000','15'],cwd=FM,env=dict(os.environ,RUST_BACKTRACE='1'),stdout=out,stderr=subprocess.STDOUT); stopped=False
        while p.poll() is None:
            time.sleep(0.25)
            if 'busy' in [state('shock-trooper'),state('spy-master')]: say('STOPPED after %.1fs: a match started |'%(time.time()-ts),snap()); p.send_signal(signal.SIGTERM); p.wait(); stopped=True; break
            if time.time()-ts>60: p.kill(); p.wait(); say('KILLED at 60 s'); stopped=True; break
        if not stopped:
            say('FINISHED in %.1fs exit'%(time.time()-ts),p.returncode,'|',snap()); break
        if 'panicked' in open(os.path.join(D,'diag-patience2.txt')).read() or 'new lines a move' in open(os.path.join(D,'diag-patience2.txt')).read(): say('output already has a result'); break
        time.sleep(2)
    time.sleep(0.4)
say('done')
