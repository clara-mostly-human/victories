# both2.py MAP LIST OUT THREADS "GPU env" "GPU args" [BUDGET] [DEPTH]: GPU and CPU on one list. The GPU takes from the front, THREADS CPU solvers from the back, and first of all what the GPU has given up
import json,subprocess,sys,os,time
M,F,O,TH,ENV,ARGS=sys.argv[1:7]; TH=int(TH); BUD=sys.argv[7] if len(sys.argv)>7 else '600'; D=int(sys.argv[8]) if len(sys.argv)>8 else 5
B=os.environ.get('GPUBIN','grow3-wave86')
os.makedirs(O,exist_ok=True); text={}
for l in open(F): text[str(json.loads(l)['game'])]=l
E=dict(os.environ,MAP=M,MOST='600',SIZE='150',WAVE_TELL='3',WAVE_THREADS='3',WAVE_WINDOW='0',NODES='2.2',LASTS='1.2',CELLS='60',PLANS='250',TURNS='40',STRIPS='1.6',WAVE_GUESSES='0.45')
E.update(p.split('=') for p in ENV.split())
T='bo_'+os.path.basename(O); near=2*(0.01*(1+0.8*(D-2))+2e-4); t0=time.time(); log=lambda *a: print('%6.1f'%(time.time()-t0),*a,flush=True)
sh=os.path.abspath(O+'/taken'); open(sh,'w').close(); open(sh+'.gpu','w').close(); open('runs/al_%s.jsonl'%T,'w').close()
gpu=subprocess.Popen(['./alike.sh',B,str(D),F,T]+ARGS.split()+['--wave-shared',sh],env=E,stdout=open('runs/al_%s.txt'%T,'w'),stderr=subprocess.STDOUT)
done={}; hard=[]; mine=set(); back=list(text); run={}; gone=None; busy=0.0; n=0; secs=[]
pos=0
def look():
    global pos
    with open('runs/al_%s.jsonl'%T) as f:
        f.seek(pos); s=f.read(); k=s.rfind('\n')+1; pos+=len(s[:k].encode())
    for l in s[:k].splitlines():
        j=json.loads(l)
        if j['d']!=D: continue
        g=str(j['g'])
        if j['hi']-j['lo']<=near: done.setdefault(g,('gpu',j['lo'],j['hi']))
        elif g not in mine: mine.add(g); hard.append(g)
def pick():
    if hard: return hard.pop(0)
    held=set(open(sh+'.gpu').read().split())
    while back:
        g=back.pop()
        if g in held or g in done or g in mine: continue
        open(sh,'a').write(g+'\n'); mine.add(g); return g
    return None
while True:
    if gpu:
        over=gpu.poll() is not None; look()
        if over: gone=time.time()-t0; log('GPU through, settled',len(done),'; the CPU has done',n); gpu=None
    for g,(p,s) in list(run.items()):
        if p.poll() is None: continue
        del run[g]; w=None; n+=1; busy+=time.time()-s; secs.append(time.time()-s)
        for l in open('%s/%s.jsonl'%(O,g)):
            for r in json.loads(l)['rows']:
                if r.get('d')==D and 'worth' in r: w=r['worth']
        if w is not None: done[g]=('cpu',w,w)
        else: log('CPU: open',g)
    while len(run)<TH:
        g=pick()
        if g is None: break
        open('%s/%s.in'%(O,g),'w').write(text[g])
        run[g]=(subprocess.Popen(['./cpurun.sh',M,'%s/%s.in'%(O,g),'%s/%s.jsonl'%(O,g),BUD,'1',str(D)]),time.time())
    if not gpu and not run: break
    time.sleep(0.05)
with open(O+'/all.jsonl','w') as o:
    for g,(w,a,b) in done.items(): o.write(json.dumps({'g':g,'d':D,'lo':a,'hi':b,'by':w})+'\n')
log('both through:',len(done),'of',len(text),'settled, by the CPU',sum(v[0]=='cpu' for v in done.values()),'(%.0f s of threads, %.2f s least)'%(busy,min(secs or [0])),'; GPU was through at',gone and round(gone,1))
