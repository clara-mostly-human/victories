import os,re,hashlib,glob,subprocess,collections,json
P='/Users/me/.claude/projects/-Users-mike-Projects-victris/22f62700-fbcd-4f3d-86d2-4b455a47b44c/tool-results/'
want={}; src={}
for f in os.listdir(P):
    p=P+f
    if os.path.getsize(p)<200000:
        t=open(p,errors='replace').read()
        for m in re.finditer(r'\b([0-9a-f]{64})\s+\*?(\S+\.(?:az|tar))',t): want[m[2].split('/')[-1]]=m[1]
for r,_,fs in os.walk('az'):
    for f in fs:
        p=r+'/'+f
        if f.endswith(('.txt','.sha256')):
            for m in re.finditer(r'\b([0-9a-f]{64})\s+\*?(\S+\.(?:az|tar))',open(p,errors='replace').read()): want[m[2].split('/')[-1]]=m[1]
have={}
for d in (P,'az'):
    for r,_,fs in os.walk(d):
        for f in fs:
            p=r+'/'+f
            if os.path.getsize(p)>50000: have[hashlib.sha256(open(p,'rb').read()).hexdigest()]=p
g=collections.defaultdict(lambda:[0,0])
for n,h in want.items():
    k=re.sub(r'\d+.*','#',n) ; g[k][0]+=1; g[k][1]+= h in have
print({k:tuple(v) for k,v in g.items()}, 'files hashed',len(have))
json.dump({n:have[h] for n,h in want.items() if h in have},open('out/az_here.json','w'))
print([n for n,h in want.items() if h not in have][:5])
