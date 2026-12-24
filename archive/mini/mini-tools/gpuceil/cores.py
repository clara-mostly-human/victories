# cores.py TOTAL: v11's search and one processor search, timed while TOTAL cores in all are busy with searches.
# Processor bots that happen to be playing count toward TOTAL; the rest is made up with copies of the processor's search.
import subprocess,sys,time,re,os,signal
E='/Volumes/Projects/victris-waves/field-marshal/target/release/examples/'; W='/Volumes/Projects/victris/data/scout-nets/'
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
def busy(b):
    with open(L%(b,b),'rb') as f:
        f.seek(0,2); n=f.tell(); f.seek(max(0,n-400000)); ls=f.read().decode(errors='ignore').splitlines()
    for l in reversed(ls):
        if '"t":"match"' in l: return False
        if '"t":"hello"' in l or '"t":"tick"' in l: return True
    return False
def playing(): return [b for b in ('field-marshal','foot-soldier','quarter-master') if busy(b)]
total=int(sys.argv[1]); p0=playing(); k=max(0,total-2-len(p0)); ps=[]
def stop(*a):
    for p in ps:
        if p.poll() is None: p.kill()
    if a: sys.exit(1)
signal.signal(signal.SIGTERM,stop); os.nice(5)
cpu=lambda n,r: [E+'choices','columns-21',W+'wide/columns-21.json',str(n),r,'0','a:0:0:0:1:1:1:0']
D=subprocess.DEVNULL
if k: ps.append(subprocess.Popen(cpu(k,'100-9000'),stdout=D,stderr=D))
t0=time.time(); g=subprocess.Popen([E+'speed',W+'big-gpu-v11d','450','100','1200000','6','2w2048n512'],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True); ps.append(g)
c=subprocess.Popen(cpu(1,'0-15'),stdout=D,stderr=D); ps.append(c); c.wait(); tc=time.time()-t0
out=g.communicate()[0]; tg=time.time()-t0; p1=playing(); stop()
n=[int(x) for x in re.findall(r'(\d+) new lines a move',out)]; o=[float(x) for x in re.findall(r'average, ([-\d.]+) at most',out)]
print('TOTAL',total,'made-up copies',k,'playing',p0,'->',p1,'| v11 lines',n,'latest end ms',o,'| processor search s',round(tc,2),'| run s',round(tg,1),'load',os.getloadavg()[0])
