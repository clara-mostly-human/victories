# the mini's load over MIN minutes: cores by program, fast and slow cores' idle, GPU's busy share. No sudo.
import subprocess,time,re,sys,collections
MIN=float(sys.argv[1]) if len(sys.argv)>1 else 3
def run(*a): return subprocess.run(a,capture_output=True,text=True).stdout
def cpu():
    r={}
    for l in run('ps','-Ao','pid=,time=,command=').splitlines():
        p,t,c=l.split(None,2); s=0
        for x in t.replace('-',':').split(':'): s=s*60+float(x)
        m=re.search(r'marshal --bot ([\w-]+)',c)
        n=m.group(1) if m and 'caffeinate' not in c else re.sub(r'.*/','',c.split(' -')[0])[:28]
        r[p]=(n,s)
    return r
gpu=[];a=cpu();b=time.time()
while time.time()-b<MIN*60:
    m=re.search(r'"Device Utilization %"=(\d+)',run('ioreg','-r','-d','1','-c','IOAccelerator')); gpu.append(int(m.group(1)) if m else -1); time.sleep(1)
z=cpu();w=time.time()-b; d=collections.Counter()
for p,(n,s) in z.items():
    d[n]+=s-a[p][1] if p in a and a[p][0]==n else s if s<w else 0
tot=sum(d.values())/w
g=sorted(gpu); print('minutes %.1f; cores busy %.2f of 10; GPU busy mean %.0f%%, median %d%%, idle seconds %d of %d'%(w/60,tot,sum(g)/len(g),g[len(g)//2],sum(x<5 for x in g),len(g)))
print(', '.join('%s %.2f'%(n,s/w) for n,s in d.most_common(14)))
