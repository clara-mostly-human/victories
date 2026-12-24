import json,sys,re,os,collections
P='/Users/me/.claude/projects/-Users-mike-Projects-victris/22f62700-fbcd-4f3d-86d2-4b455a47b44c'
F={}
for l in open(P+'.jsonl',errors='replace').readlines()[-400:]:
    for m in re.finditer(r'\{\\*"path\\*":\\*"([^"\\]+)\\*",\\*"size_bytes\\*":(\d+),\\*"created_at\\*":\\*"([^"\\]+)',l): F[m[1]]=(int(m[2]),m[3])
R=os.path.expanduser('~/Projects/victris')
here=collections.defaultdict(list); sizes=collections.Counter()
for d in (R+'/accel/data/cloud',R+'/accel/az',R+'/accel/kit',R+'/accel/data/les-col',P+'/tool-results'):
    for r,_,fs in os.walk(d):
        for f in fs:
            s=os.path.getsize(r+'/'+f); here[s].append(r+'/'+f)
G=collections.defaultdict(lambda:[0,0,0,0,[]])
for p,(s,c) in F.items():
    if p.startswith('lessons/'): k='/'.join(p.split('/')[:2])
    elif re.match(r'(columns|pillars)-21-(g|train)',p): k=re.sub(r'\d+(of\d+)?\.','#.',p)
    elif p.startswith('az-train/'): k='az-train/bundles' if 'bundle' in p else 'az-train/loose'
    elif p.startswith(('nets-','lessons-cpu')): k=p if p.startswith('less') else 'nets-*'
    else: continue
    g=G[k]; g[0]+=1; g[1]+=s
    if s in here: g[2]+=1; g[3]+=s
    else: g[4].append(p)
for k,g in sorted(G.items()): print(f"{k:34s} {g[0]:4d} files {g[1]/1e6:7.1f} MB | same size here {g[2]:4d} {g[3]/1e6:7.1f} | not here e.g. {g[4][:3]}")
