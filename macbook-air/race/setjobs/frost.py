#!/usr/bin/env python3
# frost.py LIST KEPT TOGETHER: the frost jobs (sit9) of LIST with the CPU solver, TOGETHER at once, for the fast cores (each position has 70 s by
# the clock). Positions answered in KEPT are left out and their answers put back into out/NAME.jsonl in the job's order.
# Memory: all solvers of this folder together, setup jobs too, never more than LIMIT GB: over it the youngest frost job goes back.
import json,os,subprocess,sys,time,signal
W=os.path.dirname(os.path.abspath(__file__)); os.chdir(W); LIMIT=float(os.environ.get('LIMIT','11'))
WANT='sit9 --situations IN --max 7 --bound 1 --no-shots 1 --ties 0 --values 0 --budget 70 --threads 1 --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --out OUT'
jobs=[]; kept={}
for l in open(sys.argv[1]):
    if l[0]=='#': jobs.append([l[2:].strip(),[]])
    elif l[0]=='{': jobs[-1][1].append((json.loads(l)['g'],l))
    elif l.strip(): assert l.strip()==WANT,l
for l in open(sys.argv[2]):
    if l[0]=='#': c=l[2:].strip()
    elif l[0]=='{': kept[c,json.loads(l)['g']]=l
K=int(sys.argv[3]); jobs=[j for j in jobs if not os.path.exists(f'out/{j[0]}.jsonl')]; run=[]; t0=time.time(); said=0; done=0
def bye(*_):
    for r in run: r[0].terminate()
    sys.exit('ended')
signal.signal(signal.SIGTERM,bye)
def held(): return sum(int(l.split()[0]) for l in subprocess.run(['ps','axo','rss=,command='],capture_output=True,text=True).stdout.split('\n') if 'setjobs/kit/solver' in l and 'python' not in l.lower())/1e6
def start(j):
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
    return subprocess.Popen(a,stdout=open(d+'.log','w'),stderr=subprocess.STDOUT),j,time.time(),d,len(todo)
print(len(jobs),'jobs',sum(1 for n,L in jobs for g,_ in L if (n,g) not in kept),'positions to solve',flush=True)
while jobs or run:
    for r in run[:]:
        p,(n,L),t,d,m=r
        if p.poll() is None and time.time()-t<m*70*1.25+300: continue
        run.remove(r); late=p.poll() is None
        if late: p.terminate(); p.wait()
        a={json.loads(l)['g']:l for f in (d+'.new',d+'.part') if os.path.exists(f) for l in open(f) if l.endswith('\n')}
        a.update({g:l for (k,g),l in kept.items() if k==n})
        miss=[g for g,_ in L if g not in a]
        if miss: print(f'{n} FAILED {p.returncode} late={late}: {len(miss)} without an answer {miss[:3]} {open(d+".log").read()[-200:]}',flush=True); continue
        open(f'out/{n}.jsonl.tmp','w').writelines(a[g] for g,_ in L); os.replace(f'out/{n}.jsonl.tmp',f'out/{n}.jsonl'); done+=1
        print(f'{n} done in {time.time()-t:.0f} s, {done} done, {len(jobs)} wait, {time.time()-t0:.0f} s',flush=True)
    h=held()
    if run and h>LIMIT:
        r=run.pop(); r[0].terminate(); r[0].wait(); jobs.append(r[1]); print(f'MEMORY {h:.1f} GB held: {r[1][0]} goes back',flush=True); time.sleep(20); continue
    if len(run)<K and jobs and h<LIMIT-1.7: run.append(start(jobs.pop(0))); time.sleep(5); continue
    if time.time()-said>300: said=time.time(); print(f'  {len(run)} run, {h:.2f} GB held by all solvers',flush=True)
    time.sleep(2)
print(f'ALL {done} done in {time.time()-t0:.0f} s',flush=True)
