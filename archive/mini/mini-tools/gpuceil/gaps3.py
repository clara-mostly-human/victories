# One item per gap, in order, only while neither shock-trooper nor spy-master is in a match; an item cut off by a match start is retried.
import os,subprocess,time,signal
D='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
GRID='256:64:2:1 1024:256:2:1 256:32:4:1 256:43:4:1 256:32:3:1 256:64:3:1 256:64:2:2 256:32:4:2 128:16:4:1 128:16:4:2'.split()
KB='/private/tmp/claude-501/s/780094771699/scratchpad/kit4/x/gpu-search-kit4/metal/target/release/examples'
todo=[('flow-metal-big',['/Volumes/Projects/victris-flow/field-marshal/target/release/deps/metal-ff9ffb740a22f299','--nocapture']),('flow-speed-15',['/Volumes/Projects/victris-flow/field-marshal/target/release/examples/speed','/Volumes/Projects/victris/data/scout-nets/big-gpu','450','100','1000000','15'])]
todo+=[('ways-v9-1024-1-%d'%i,['/Volumes/Projects/victris-scouts/field-marshal/target/release/examples/ways','arena-21','/Volumes/Projects/victris/data/scout-nets/big-gpu/arena-21.json','10','450','1024','1']) for i in (2,3,4)]
todo+=[('ceiling-%s'%p,['./ceiling',p]) for p in ('2','1','3')]
CWD={'flow-metal-big':'/Volumes/Projects/victris-flow/field-marshal/crates/gpusearch','flow-speed-15':'/Volumes/Projects/victris-flow/field-marshal'}
_old={n:'/private/tmp/claude-501/s/780094771699/scratchpad/kit4/x/gpu-search-kit4' for n in ('kit4-flowrun-arena-21','kit4-flowrun-columns-21','kit4-flowrun-pillars-21','kit4-leafcheck','kit4-walkcost-1','kit4-walkcost-6')}
def state(b):
    with open(L%(b,b),'rb') as f:
        f.seek(0,2); n=f.tell(); f.seek(max(0,n-400000)); lines=f.read().decode(errors='ignore').splitlines()
    for l in reversed(lines):
        if '"t":"match"' in l: return 'idle'
        if '"t":"hello"' in l or '"t":"tick"' in l: return 'busy'
    return 'idle'
log=open(os.path.join(D,'gaps3.log'),'a')
def say(*a): print(time.strftime('%H:%M:%SZ',time.gmtime()),*a,file=log,flush=True)
t0=time.time(); say('watching for gaps,',len(todo),'items')
while todo and time.time()-t0<5400:
    if [state('shock-trooper'),state('spy-master')]==['idle','idle']:
        name,cmd=todo[0]; say('gap: starting',name)
        out=open(os.path.join(D,name+'.txt'),'w'); ts=time.time()
        p=subprocess.Popen(cmd,cwd=CWD.get(name,D),env=dict(os.environ,GPUSEARCH_NETS='/Volumes/Projects/victris/data/scout-nets/big-gpu'),stdout=out,stderr=subprocess.STDOUT); stopped=False
        while p.poll() is None:
            time.sleep(0.25)
            s=[state('shock-trooper'),state('spy-master')]
            if 'busy' in s: p.send_signal(signal.SIGTERM); p.wait(); stopped=True; say('STOPPED',name,'after %.1fs: a match started'%(time.time()-ts),s); break
            if time.time()-ts>60: p.kill(); p.wait(); say('KILLED',name,'at the 60 s limit; not retried'); todo.pop(0); stopped=True; break
        if not stopped: say('FINISHED',name,'in %.1fs exit'%(time.time()-ts),p.returncode); todo.pop(0)
        time.sleep(2)
    time.sleep(0.5)
say('all done' if not todo else 'gave up, left: '+','.join(n for n,_ in todo))
