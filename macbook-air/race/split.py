# split.py BIN MAP FILE DIR BUDGET THREADS: the CPU goes through the list and gives each position BUDGET seconds, the GPU takes those it leaves open.
# DIR/cpu.jsonl: the CPU's; DIR/gNNN.jsonl: the GPU's. What is there already is not done again. PER: how many the GPU waits for (48).
import json,subprocess,sys,os,time,glob
B,M,F,O,BUD,TH=sys.argv[1:7]; PER=int(os.environ.get('PER',48)); D=5
L=[(str(json.loads(l)['game']),l) for l in open(F)]; text=dict(L)
def cpu():
    done={}
    for f in glob.glob(O+'/cpu*.jsonl'):
        for l in open(f):
            if not l.endswith('\n'): break
            try: d=json.loads(l)
            except Exception: continue
            w=[r['d'] for r in d['rows'] if 'worth' in r]; g=str(d['g']); done[g]=max(done.get(g,0),max(w) if w else 0)
    return done
def gpu():
    n={}
    for f in glob.glob(O+'/g[0-9]*.jsonl'):
        for l in open(f): j=json.loads(l); n[str(j['g'])]=1
    return n
had=cpu(); rest=[t for g,t in L if g not in had]
# (ADOPT=1: a run of the CPU's over this list is on its way already)
class Adopted:
    def poll(self): return None if subprocess.run(['pgrep','-f',O+'/cpu'],capture_output=True).stdout else 0
if os.environ.get('ADOPT'): rest=[]
k=len(glob.glob(O+'/cpu*.jsonl')); rest and open(O+'/todo%d.txt'%k,'w').writelines(rest)
P=subprocess.Popen(['./cpurun.sh',M,O+'/todo%d.txt'%k,O+'/cpu%d.jsonl'%k,BUD,TH]) if rest else Adopted() if os.environ.get('ADOPT') else None
E=dict(os.environ,MAP=M,MOST='600',SIZE='12',WAVE_TELL='3',WAVE_THREADS='5',WAVE_WINDOW='0',NODES='1.1',LASTS='0.7',CELLS='30',PLANS='150',TURNS='40',STRIPS='1.0',WAVE_GUESSES='0.45')
while os.environ.get('WAITFOR') and subprocess.run(['pgrep','-f',os.environ['WAITFOR']],capture_output=True).stdout: time.sleep(1)
n=len(glob.glob(O+'/g[0-9]*.jsonl'))
while True:
    over=P is None or P.poll() is not None; c=cpu(); g=gpu(); todo=[i for i,d in c.items() if d<D and i not in g and i in text]
    print(time.strftime('%H:%M:%S'),'CPU through',len(c),'of',len(L),', left open',sum(d<D for d in c.values()),', of those the GPU has done',len(g),flush=True)
    if len(todo)<(1 if over else PER):
        if over: break
        time.sleep(5); continue
    T='sp_'+os.path.basename(O); open('runs/%s.in'%T,'w').writelines(text[i] for i in todo[:4*PER])
    subprocess.run(['./alike.sh',B,str(D),'runs/%s.in'%T,T,'--wave-stream','0.3','--wave-again','12'],env=E,stdout=open('runs/al_%s.txt'%T,'w'),stderr=subprocess.STDOUT)
    os.rename('runs/al_%s.jsonl'%T,O+'/g%03d.jsonl'%n); os.rename('runs/al_%s.err'%T,O+'/g%03d.err'%n); n+=1
print('done')
