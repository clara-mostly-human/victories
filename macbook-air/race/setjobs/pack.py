#!/usr/bin/env python3
# pack.py: the finished jobs not yet packed, as air-queue-HHMM.jsonl ("# NAME", then its lines), at most 18 MB each; `sent` keeps their names
import glob,os,time
W=os.path.dirname(os.path.abspath(__file__)); os.chdir(W); os.makedirs('send',exist_ok=True)
sent=set(open('sent').read().split()) if os.path.exists('sent') else set()
new=sorted((f for f in glob.glob('out/*.jsonl') if os.path.basename(f)[:-6] not in sent),key=os.path.getmtime)
want={}
for q in glob.glob('in/q*.q')+['in/frost.txt']:
    cur=None
    for l in open(q):
        if l[0]=='#': cur=l[2:].strip(); want[cur]=0
        elif l[0]=='{': want[cur]+=1
parts=[[]]; size=0
for f in new:
    t=open(f).read(); n=os.path.basename(f)[:-6]
    assert t.count('\n')==want[n],(n,t.count('\n'),want[n])
    if size+len(t)>18e6: parts.append([]); size=0
    parts[-1].append((n,t)); size+=len(t)
for i,p in enumerate(parts):
    if not p: continue
    name=time.strftime('send/air-queue-%H%M')+('' if i==0 else 'bcdefgh'[i-1])+'.jsonl'
    open(name,'w').write(''.join(f'# {n}\n{t}' for n,t in p)); open('sent','a').write('\n'.join(n for n,_ in p)+'\n'); print(W+'/'+name,len(p),'jobs',sum(len(t) for _,t in p))
