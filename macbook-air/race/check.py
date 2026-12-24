# check.py RUN.jsonl [...]: every worth against ref-24games.txt (tolerance 0.002) and against runs/cpu10.jsonl
import sys,json,os
D='/Users/me/Projects/victris/race/'
ref={}
for l in open(D+'ref-24games.txt'):
    p=l.split()
    if len(p)>=6: ref[(p[0],int(p[1]))]=[float(v) for v in p[3:6]]
def load(paths):
    o={}
    for p in paths:
        for l in open(p):
            j=json.loads(l)
            o[(j['g'],j['t'])]={r['d']:r.get('worth') for r in j['rows'] if 'd' in r}
    return o
base=load([D+'runs/cpu10.jsonl'])
a=load(sys.argv[1:])
bad=n=0; miss=0; stopped=0
for k,w in ref.items():
    if k not in a: miss+=1; continue
    for d in (1,2,3):
        v=a[k].get(d)
        if v is None: stopped+=1; continue
        n+=1
        if abs(v-w[d-1])>0.002: bad+=1
b2=n2=0
for k,r in a.items():
    for d,v in r.items():
        u=base.get(k,{}).get(d)
        if v is None or u is None: continue
        n2+=1
        if abs(u-v)>0.002: b2+=1
print(f"{len(a)} positions; against the mini's answers: {n} worths, {bad} differ, {miss} positions not in this run, {stopped} unfinished; against cpu10: {n2} worths, {b2} differ")
