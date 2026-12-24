#!/usr/bin/env python3
# frost2.py LIST KEPT: the frost jobs (sit9) of LIST with the CPU solver. The file `slots` is read all the time: FAST SLOW LIMIT SLOWBUDGET, how many run on the
# fast cores (each position has 70 s by the clock), how many at utility on the slow ones (SLOWBUDGET s, the same work), and GB for all solvers.
# Positions answered in KEPT are left out and their answers put back into out/NAME.jsonl in the job's order.
# Memory: all solvers of this folder together, setup jobs too, never more than LIMIT GB: over it the youngest frost job goes back.
import json,os,subprocess,sys,time,signal
W=os.path.dirname(os.path.abspath(__file__)); os.chdir(W)
def slots(): a=open('slots').read().split(); return int(a[0]),int(a[1]),float(a[2]),a[3]
WANT='sit9 --situations IN --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --budget 70 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --out OUT'
jobs=[]; kept={}
for l in open(sys.argv[1]):
    if l[0]=='#': jobs.append([l[2:].strip(),[]])
    elif l[0]=='{': jobs[-1][1].append((json.loads(l)['g'],l))
    elif l.strip(): assert l.strip()==WANT,l
for l in open(sys.argv[2]):
    if l[0]=='#': c=l[2:].strip()
    elif l[0]=='{': kept[c,json.loads(l)['g']]=l
jobs=[j for j in jobs if not os.path.exists(f'out/{j[0]}.jsonl')]; run=[]; t0=time.time(); said=0; done=0
def bye(*_):
    for r in run: r[0].terminate()
    sys.exit('ended')
signal.signal(signal.SIGTERM,bye)
def held(): return sum(int(l.split()[0]) for l in subprocess.run(['ps','axo','rss=,command='],capture_output=True,text=True).stdout.split('\n') if 'setjobs/kit/solver' in l and 'python' not in l.lower())/1e6
def start(j,slow):
    n,L=j; d=f'{W}/frost/{n}'
    todo=[l for g,l in L if (n,g) not in kept]
    old={} if not os.path.exists(d+'.new') else {json.loads(l)['g']:l for l in open(d+'.new') if l.endswith('\n')}
    if os.path.exists(d+'.part'):
        for l in open(d+'.part'):
            if l.endswith('\n'): old[json.loads(l)['g']]=l
        os.remove(d+'.part')
    open(d+'.new','w').writelines(old.values())
    todo=[l for l in todo if json.loads(l)['g'] not in old]
    open(d+'.in','w').writelines(todo)
    a=WANT.replace('IN',d+'.in',1).replace('OUT',d+'.part').split(); a[0]=W+'/kit/solver'
    if slow: a[a.index('--budget')+1]=slots()[3]; a=['taskpolicy','-c','utility']+a
    return subprocess.Popen(a,stdout=open(d+'.log','w'),stderr=subprocess.STDOUT),j,time.time(),d,len(todo),slow
print(len(jobs),'jobs',sum(1 for n,L in jobs for g,_ in L if (n,g) not in kept),'positions to solve',flush=True)
while jobs or run:
    for r in run[:]:
        p,(n,L),t,d,m,slow=r
        if p.poll() is None and time.time()-t<m*(float(slots()[3]) if slow else 70)*1.25+300: continue
        run.remove(r); late=p.poll() is None
        if late: p.terminate(); p.wait()
        a={json.loads(l)['g']:l for f in (d+'.new',d+'.part') if os.path.exists(f) for l in open(f) if l.endswith('\n')}
        a.update({g:l for (k,g),l in kept.items() if k==n})
        miss=[g for g,_ in L if g not in a]
        if miss: print(f'{n} FAILED {p.returncode} late={late}: {len(miss)} without an answer {miss[:3]} {open(d+".log").read()[-200:]}',flush=True); continue
        open(f'out/{n}.jsonl.tmp','w').writelines(a[g] for g,_ in L); os.replace(f'out/{n}.jsonl.tmp',f'out/{n}.jsonl'); done+=1
        print(f'{n} {"slow" if slow else "fast"} done in {time.time()-t:.0f} s, {done} done, {len(jobs)} wait, {time.time()-t0:.0f} s',flush=True)
    h=held(); KF,KS,LIMIT,_=slots(); nf=sum(not r[5] for r in run); ns=len(run)-nf
    if run and h>LIMIT:
        r=run.pop(); r[0].terminate(); r[0].wait(); jobs.append(r[1]); print(f'MEMORY {h:.1f} GB held: {r[1][0]} goes back',flush=True); time.sleep(20); continue
    if jobs and h<LIMIT-1.7 and (nf<KF or ns<KS): run.append(start(jobs.pop(0),nf>=KF)); time.sleep(5); continue
    over=[r for r in run if r[5]] if ns>KS else [r for r in run if not r[5]] if nf>KF else []
    if over and os.path.exists('now'): r=over[-1]; run.remove(r); r[0].terminate(); r[0].wait(); jobs.insert(0,r[1]); print(f'{r[1][0]} goes back, fewer places',flush=True); continue
    if time.time()-said>300: said=time.time(); print(f'  {nf} fast, {ns} slow run, {h:.2f} GB held by all solvers',flush=True)
    time.sleep(2)
print(f'ALL {done} done in {time.time()-t0:.0f} s',flush=True)
