# spy-master held once (at most 10 min after it goes idle); GPU timing in gaps where shock-trooper and quarter-master are both idle.
import os,subprocess,time,signal
D='/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil'
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
V='/Volumes/Projects/victris'; FM='/Volumes/Projects/victris-flow/field-marshal'; N=V+'/data/scout-nets/big-gpu'
W='/Volumes/Projects/victris-scouts/field-marshal/target/release/examples/ways'
todo=[('flow-metal-big',[FM+'/target/release/deps/metal-ff9ffb740a22f299','--nocapture'],FM+'/crates/gpusearch'),
      ('flow-speed-15',[FM+'/target/release/examples/speed',N,'450','100','1000000','15'],FM)]
todo+=[('today-ways-%s'%m,[W,m,N+'/%s.json'%m,'10','450','1024','1'],D) for m in ('arena-21','columns-21','pillars-21')]
def state(b):
    with open(L%(b,b),'rb') as f:
        f.seek(0,2); n=f.tell(); f.seek(max(0,n-400000)); lines=f.read().decode(errors='ignore').splitlines()
    for l in reversed(lines):
        if '"t":"match"' in l: return 'idle'
        if '"t":"hello"' in l or '"t":"tick"' in l: return 'busy'
    return 'idle'
log=open(os.path.join(D,'gaps4.log'),'a')
def say(*a): print(time.strftime('%H:%M:%SZ',time.gmtime()),*a,file=log,flush=True)
def fleet(*a): r=subprocess.run([V+'/data/bin/fleet',*a],cwd=V,capture_output=True,text=True); say('fleet',*a,'->',(r.stdout+r.stderr).strip()[:200])
fleet('stop','spy-master','--reason','held once (max 10 min) to time the live patch on the GPU; coordinator')
while state('spy-master')=='busy': time.sleep(1)
held=time.time(); say('spy-master idle and held; 10-minute clock starts')
two=lambda:[state('shock-trooper'),state('quarter-master')]
speed_tries=0; why='all done'
while todo:
    if time.time()-held>600: why='10 minutes up'; break
    if two()==['idle','idle']:
        name,cmd,cwd=todo[0]; say('gap: starting',name)
        out=open(os.path.join(D,name+'.txt'),'w'); ts=time.time()
        p=subprocess.Popen(cmd,cwd=cwd,env=dict(os.environ,GPUSEARCH_NETS=N),stdout=out,stderr=subprocess.STDOUT); stopped=False
        while p.poll() is None:
            time.sleep(0.25)
            s=two()
            if 'busy' in s: p.send_signal(signal.SIGTERM); p.wait(); stopped=True; say('STOPPED',name,'after %.1fs: a match started'%(time.time()-ts),s); break
            if time.time()-ts>60 or time.time()-held>600: p.kill(); p.wait(); say('KILLED',name,'at a time limit'); todo.pop(0); stopped=True; break
        if not stopped: say('FINISHED',name,'in %.1fs exit'%(time.time()-ts),p.returncode); todo.pop(0)
        if name=='flow-speed-15' and stopped:
            speed_tries+=1
            if 'new lines a move' not in open(os.path.join(D,name+'.txt')).read() and speed_tries>=3: why='three speed tries, no full map'; break
        time.sleep(1)
    time.sleep(0.3)
say('stopping:',why,'; left:',','.join(n for n,_,_ in todo))
fleet('resume','spy-master')
