# cmp7.py RUN: a run of s7.sh against the fill's answers (seven/seven-air-*.jsonl)
import json,sys,glob
def load(ps):
    o={}
    for p in ps:
        for l in open(p):
            try: j=json.loads(l)
            except: continue
            o[(j['g'],j['t'],j['x'])]=j
    return o
c=load(sorted(glob.glob('seven/seven-air-*.jsonl'))); a=load([f'runs/{sys.argv[1]}.jsonl'])
bad=n=0; got={}; cs=0; at=[]
for k,j in a.items():
    r={x['d']:x for x in c[k]['rows'] if not x.get('stopped') and x.get('worth') is not None}
    for x in j['rows']:
        if x.get('stopped') or x.get('worth') is None or x['d'] not in r: continue
        n+=1; got[x['d']]=got.get(x['d'],0)+1
        if abs(x['worth']-r[x['d']]['worth'])>0.002: bad+=1; print('DIFFERS',k,x['d'],x['worth'],r[x['d']]['worth'])
    cs+=sum(x.get('secs',0) for x in c[k]['rows']); at.append(round(j['at']))
print(len(a),'positions, compared',n,got,'differ',bad,'| done at s',at,'| CPU core seconds (slow core) for the same',round(cs,1))
