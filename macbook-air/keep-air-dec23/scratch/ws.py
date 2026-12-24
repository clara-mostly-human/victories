import re,sys
b=sys.argv[1]; tot=0; cur=[]; N=W=0
for l in open(f'/Users/me/Projects/victris/race/runs/al_{b}.err',errors='replace'):
    m=re.match(r'(\d+) ticks: Went \{ waves: (\d+), gpu_ms: ([\d.]+), secs: ([\d.]+)',l)
    if m:
        w=re.search(r'worked: \[([^\]]*)',l)[1].split(', '); n=re.search(r' nodes: \[([^\]]*)',l)[1].split(', ')
        cur.append((int(m[1]),int(m[2]),round(float(m[4]),1),sum(map(int,n)),sum(map(int,w)))); tot+=float(m[4]); N+=cur[-1][3]; W+=cur[-1][4]
    elif 'go again' in l or 'set aside' in l or 'short: Some' in l:
        print(cur[-1:],l.strip()[:80]); cur=[]
print(cur,round(tot,1),'nodes',N,'worked',W)
