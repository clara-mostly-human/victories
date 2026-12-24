# both.py MAP LIST OUT THREADS "GPU env" "GPU args" [BUDGET]: the GPU streams through LIST; what it gives up on goes to THREADS CPU solvers, each one position at a time, at the same time
import json,subprocess,sys,os,time
M,F,O,TH,ENV,ARGS=sys.argv[1:7]; TH=int(TH); BUD=sys.argv[7] if len(sys.argv)>7 else '300'; D=5
B=os.environ.get('GPUBIN','grow3-wave84'); C='bin/fed/grow3-wave71'
os.makedirs(O,exist_ok=True); text={}
for l in open(F): text[str(json.loads(l)['game'])]=l
E=dict(os.environ,MAP=M,MOST='600',SIZE='40',WAVE_TELL='3',WAVE_THREADS='5',WAVE_WINDOW='0',NODES='1.1',LASTS='0.7',CELLS='30',PLANS='90',TURNS='40',STRIPS='1.0',WAVE_GUESSES='0.45')
E.update(p.split('=') for p in ENV.split())
T='bo_'+os.path.basename(O); near=2*(0.01*(1+0.8*(D-2))+2e-4); t0=time.time(); log=lambda *a: print('%6.1f'%(time.time()-t0),*a,flush=True)
gpu=None
if ARGS!='-':
    open('runs/al_%s.jsonl'%T,'w').close()
    gpu=subprocess.Popen(['./alike.sh',B,str(D),F,T]+ARGS.split(),env=E,stdout=open('runs/al_%s.txt'%T,'w'),stderr=subprocess.STDOUT)
done={}; queue=[] if gpu else list(text); had=set(queue); run={}; gone=None
def look():
    try: L=open('runs/al_%s.jsonl'%T).read().split('\n')[:-1]
    except FileNotFoundError: return
    for l in L:
        j=json.loads(l)
        if j['d']!=D: continue
        g=str(j['g'])
        if j['hi']-j['lo']<=near: done.setdefault(g,('gpu',j['lo'],j['hi']))
        elif g not in had: had.add(g); queue.append(g); log('to the CPU:',g,round(j['lo'],2),round(j['hi'],2),'| settled',len(done))
while True:
    if gpu:
        over=gpu.poll() is not None; look()
        if over: gone=time.time()-t0; log('GPU through, settled',len(done)); gpu=None
    for g,(p,s) in list(run.items()):
        if p.poll() is None: continue
        del run[g]; w=None
        for l in open('%s/%s.jsonl'%(O,g)):
            for r in json.loads(l)['rows']:
                if r.get('d')==D and 'worth' in r: w=r['worth']
        if w is not None: done[g]=('cpu',w,w)
        log('CPU:',g,'%.1f s'%(time.time()-s),'open' if w is None else round(w,2))
    while queue and len(run)<TH:
        g=queue.pop(0); open('%s/%s.in'%(O,g),'w').write(text[g])
        run[g]=(subprocess.Popen(['./cpurun.sh',M,'%s/%s.in'%(O,g),'%s/%s.jsonl'%(O,g),BUD,'1']),time.time())
    if not gpu and not run and not queue: break
    time.sleep(0.2)
with open(O+'/all.jsonl','w') as o:
    for g,(w,a,b) in done.items(): o.write(json.dumps({'g':g,'d':D,'lo':a,'hi':b,'by':w})+'\n')
log('both through:',len(done),'of',len(text),'settled, by the CPU',sum(v[0]=='cpu' for v in done.values()),'; GPU was through at',gone and round(gone,1))
