# share.py SECONDS: GPU time and CPU time by program over that time
import subprocess,re,sys,time,collections
def gpu():
    t=subprocess.run(['ioreg','-r','-c','IOAccelerator','-l','-w0'],capture_output=True,text=True).stdout
    o=collections.Counter()
    for b in re.split(r'\+-o ',t):
        c=re.search(r'"IOUserClientCreator" = "pid (\d+), ([^"]*)"',b)
        if c:
            for v in re.findall(r'"accumulatedGPUTime"=(\d+)',b): o[c[1],c[2]]+=int(v)
    return o
def cpu():
    o={}
    for l in subprocess.run(['ps','-Ao','pid,time,comm'],capture_output=True,text=True).stdout.splitlines()[1:]:
        p,t,n=l.split(None,2); q=re.split('[:]',t); s=0
        for x in q: s=s*60+float(x)
        o[p,n.rsplit('/',1)[-1]]=s
    return o
S=float(sys.argv[1]); a,b,t=gpu(),cpu(),time.time(); time.sleep(S); c,d=gpu(),cpu(); T=time.time()-t
for n,x,y,f in (('GPU',a,c,1e9),('cores',b,d,1)):
    D=collections.Counter()
    for k in y: D[k[1]]+= (y[k]-x.get(k,0))/f/T if k in x or n=='cores' else 0
    print(n+':',', '.join(f'{k} {100*v:.0f}%' for k,v in D.most_common(8) if v>0.02),'| sum',f'{100*sum(D.values()):.0f}%')
