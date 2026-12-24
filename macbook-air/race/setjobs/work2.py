#!/usr/bin/env python3
# work.py Q.q TOGETHER [FROM_NAME] [ONLY,NAMES]: runs the setup5/setup3 jobs of a queue file with the CPU solver, TOGETHER at once, one thread each.
# out/NAME.jsonl when a job is whole (jobs that have one are skipped). Stops handing out jobs when `touch stop`.
# The number in the file `together` counts instead of TOGETHER while it is there. POLICY: put before each job, `taskpolicy -c utility`.
# Memory: all its programs together never more than LIMIT GB, and none is started while less than FREE % of the Mac's memory is free;
# over the limit, or under 12% free, the youngest job is stopped and goes back to the end of the list.
import json,os,subprocess,sys,time,shutil,signal
W=os.path.dirname(os.path.abspath(__file__)); LIMIT=float(os.environ.get('LIMIT','9.5')); FREE=float(os.environ.get('FREE','20'))
SOLVER=os.environ.get('SOLVER',W+'/kit/solver'); OUT=os.environ.get('OUTDIR',W+'/out'); os.makedirs(OUT,exist_ok=True)
q,K=sys.argv[1],int(sys.argv[2]); frm=sys.argv[3] if len(sys.argv)>3 else ''; only=set(sys.argv[4].split(',')) if len(sys.argv)>4 else None
jobs=[]; cur=None
for l in open(q):
    if l[0]=='#': cur=[l[2:].strip(),None,[]]; jobs.append(cur)
    elif l[0]=='{': cur[2].append(l)
    elif l.strip(): cur[1]=l.split()
jobs=[j for j in jobs if j[0]>=frm and (only is None or j[0] in only) and not os.path.exists(f'{OUT}/{j[0]}.jsonl')]
print(len(jobs),'jobs',flush=True)
def flags(c): return {c[i]:c[i+1] for i in range(1,len(c)-1,2)}
def start(j):
    f=flags(j[1]); assert j[1][0] in('setup5','setup3') and f['--max'].isdigit() and set(f)<={'--map','--in','--out','--max','--least'},j[1]
    d=f'{W}/run/{j[0]}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d)
    open(d+'/in','w').writelines(j[2])
    e=dict(os.environ,MAP=f.get('--map','columns-21'))
    p=subprocess.Popen(os.environ.get('POLICY','').split()+[sys.executable,'-I',W+'/kit/spreadq2.py',f['--max'],d+'/in',d+'/out',W+'/kit/hitread',SOLVER,d+'/t',f['--least']],env=e,stdout=open(d+'/log','w'),stderr=subprocess.STDOUT,start_new_session=True)
    return p,j,time.time(),d
def held():
    g={r[0].pid for r in run}; s=0
    for l in subprocess.run(['ps','axo','pgid=,rss='],capture_output=True,text=True).stdout.split('\n'):
        t=l.split()
        if len(t)==2 and int(t[0]) in g: s+=int(t[1])
    return s/1e6
def free():
    # 0 when the Mac has put more than 1 GB on its disk
    s=subprocess.run(['sysctl','-n','vm.swapusage'],capture_output=True,text=True).stdout
    if float(s.split('used =')[1].split('M')[0])>1000: return 0.0
    t=subprocess.run(['memory_pressure','-Q'],capture_output=True,text=True).stdout
    return float(t.rsplit(':',1)[1].strip().rstrip('%\n '))
run=[]
def bye(*_):
    for r in run: os.killpg(r[0].pid,signal.SIGTERM)
    sys.exit('ended')
signal.signal(signal.SIGTERM,bye)
t0=time.time(); done=0; said=0
while jobs or run:
    if os.path.exists(W+'/together'): K=int(open(W+'/together').read())
    for r in run[:]:
        p,j,t,d=r
        if p.poll() is None: continue
        run.remove(r)
        if p.returncode==0 and os.path.exists(d+'/out'):
            os.replace(d+'/out',f'{OUT}/{j[0]}.jsonl'); shutil.rmtree(d); done+=1
            print(f'{j[0]} done in {time.time()-t:.0f} s, {done} done, {len(jobs)} wait, {time.time()-t0:.0f} s',flush=True)
        else: print(f'{j[0]} FAILED {p.returncode}: {open(d+"/log").read()[-400:]}',flush=True)
    h,f=held() if run else 0,free()
    if run and (h>LIMIT or f<12):
        r=run.pop(); os.killpg(r[0].pid,signal.SIGTERM); r[0].wait(); jobs.append(r[1])
        print(f'MEMORY {h:.1f} GB held, {f:.0f}% free: {r[1][0]} goes back',flush=True); time.sleep(5); continue
    if len(run)<K and jobs and f>FREE and h<LIMIT*0.92 and not os.path.exists(W+'/stop'): run.append(start(jobs.pop(0))); time.sleep(0.2); continue
    if not run and os.path.exists(W+'/stop'): break
    if time.time()-said>120: said=time.time(); print(f'  {len(run)} run, {h:.2f} GB held, {f:.0f}% free',flush=True)
    time.sleep(1)
print(f'ALL {done} done in {time.time()-t0:.0f} s',flush=True)
