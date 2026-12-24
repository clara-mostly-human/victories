# gcount.py ERR JSONL [TICKS] [CPU...]: positions made on the GPU for each one settled (all depths), its GPU time, and the CPU's counts on the same ones
import re,sys,json
D=int(sys.argv[3]) if len(sys.argv)>3 else 5
new=last=ms=sec=0; kept=0
for l in open(sys.argv[1],errors='replace'):
    m=re.match(r'(\d+) ticks: Went',l)
    if not m: continue
    a=re.search(r'told: Told \{ waves: \d+, nodes: (\d+), lasts: (\d+)',l); c=re.search(r'carried: \((\d+)',l)
    new+=int(a[1])-int(c[1]); last+=int(a[2]); ms+=float(re.search(r'gpu_ms: ([\d.]+)',l)[1]); sec+=float(re.search(r'secs: ([\d.]+)',l)[1]); kept+=int(c[1])
g={}
for l in open(sys.argv[2]):
    j=json.loads(l)
    if j['d']==D: g[str(j['g'])]=j['hi']-j['lo']
e=0.01*(1+0.8*(D-2))+2e-4; n=len(g); s=sum(v<=2*e for v in g.values())
print('GPU:',n,'positions,',s,'settled;',round(sec/n,2),'s each (GPU',round(ms/n/1e3,2),'), new positions each',round(new/n),'last ticks each',round(last/n))
for f in sys.argv[4:]:
    t=[0]*5; k=0
    for l in open(f):
        d=json.loads(l)
        if str(d['g']) not in g or not any(r.get('d')==D and 'worth' in r for r in d['rows']): continue
        k+=1
        for r in d['rows']:
            if 'worth' in r:
                for i,x in enumerate(('secs','nodes','pure_nodes','ones_new','ones')): t[i]+=r[x]
    if k: print('CPU',f,k,'of the same:',round(t[0]/k,2),'s of a thread each, nodes',round(t[1]/k),'pure',round(t[2]/k),'last ticks new',round(t[3]/k),'asked',round(t[4]/k))
