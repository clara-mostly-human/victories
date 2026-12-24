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
log=open(os.path.join(D,'gaps14.log'),'a')
def rel(sig):
    r=[]
    for pat in ('fleet release build --ref 3786fcc60','example speed > /private'):
        r+=subprocess.run(['pgrep','-f',pat],capture_output=True,text=True).stdout.split()[:1]
    for p in r:
        try: os.killpg(os.getpgid(int(p)),sig); say('build',p,'paused' if sig==signal.SIGSTOP else 'continued')
        except Exception as e: say('rel',e)
def say(*a): print(time.strftime('%H:%M:%SZ',time.gmtime()),*a,file=log,flush=True)
def snap():
    sw=subprocess.run(['sysctl','-n','vm.swapusage'],capture_output=True,text=True).stdout.split('free')[0].strip()
    mp=subprocess.run(['memory_pressure','-Q'],capture_output=True,text=True).stdout.strip().splitlines()[-1:]
    return '%s | %s | qm %s'%(sw,' '.join(mp),state('quarter-master'))
HOLD=len(sys.argv)>2 and sys.argv[2]=='hold'
V='/Volumes/Projects/victris'
def fleet(*a): r=subprocess.run([V+'/data/bin/fleet',*a],cwd=V,capture_output=True,text=True); say('fleet',*a,'->',(r.stdout+r.stderr).strip()[:160])
say('queue:',[i[0] for i in items],'HOLD' if HOLD else ''); t0=time.time(); held=None
if HOLD:
    fleet('stop','spy-master','--reason','held once (max 10 min) to time the GPU search; coordinator')
WATCH=['shock-trooper','spy-master']
while items and time.time()-t0<7200:
    if HOLD and held is None and state('spy-master')=='idle': held=time.time(); WATCH=['shock-trooper']; say('spy-master idle and held; 10-minute clock starts')
    if HOLD and held and time.time()-held>600: say('10 minutes up'); break
    if HOLD and held is None: time.sleep(1); continue
    if all(state(b)=='idle' for b in WATCH):
        name,cmd,cwd,ti=items[0]
        say('gap:',name,' '.join(cmd[1:]),'|',snap())
        fn=os.path.join(D,name+'.txt'); out=open(fn,'w'); ts=time.time()
        rel(signal.SIGSTOP)
        p=subprocess.Popen(cmd,cwd=cwd,env=dict(os.environ,RUST_BACKTRACE='1'),stdout=out,stderr=subprocess.STDOUT,start_new_session=True); stopped=False
        while p.poll() is None:
            time.sleep(0.25)
            if any(state(b)=='busy' for b in WATCH) or (HOLD and held and time.time()-held>600): os.killpg(p.pid,signal.SIGTERM); p.wait(); stopped=True; say('STOPPED',name,'after %.1fs'%(time.time()-ts)); break
            if time.time()-ts>300: os.killpg(p.pid,signal.SIGKILL); p.wait(); stopped=True; say('KILLED',name,'at 300 s'); break
        rel(signal.SIGCONT)
        if stopped:
            if ti>=0:
                t=int(cmd[ti]); cmd[ti]=str({8:5,5:3,24:15,15:10,10:6}.get(t,max(2,t-1)))
            os.rename(fn,fn.replace('.txt','-cut%d.txt'%int(time.time())))
        else:
            say('FINISHED',name,'in %.1fs exit'%(time.time()-ts),p.returncode,'|',snap()); items.pop(0)
        time.sleep(2)
    time.sleep(0.4)
say('queue empty' if not items else 'stopping, left: '+','.join(i[0] for i in items))
say('HOLD-END (spy-master still held; decision next)')
json.dump(items,open(sys.argv[1]+'.left','w'))
