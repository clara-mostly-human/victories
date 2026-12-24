# spy-master's new lines a move by map, version and what shock-trooper was playing at the time; quiet-GPU test and offline-duel times left out
import json,statistics as st,time
B='/Volumes/Projects/victris/logs/'; D=__import__('time').strftime('%Y-%m-%d',__import__('time').gmtime())
def ivs(b,ver):
    r=[];s=None;v=None
    for l in open(f'{B}{b}/{b}-{D}.jsonl'):
        if '"t":"hello"' in l: d=json.loads(l); s=d['ts'];v=d['version']
        elif '"t":"match"' in l and s:
            if v==ver: r.append((s,json.loads(l)['ts']))
            s=None
    if s and v==ver: r.append((s,9e15))
    return r
a13=ivs('shock-trooper','v13'); a14=ivs('shock-trooper','v14')
inn=lambda t,iv:any(a+1500<=t<=b for a,b in iv)
out={};m=v=g=None
for l in open(f'{B}spy-master/spy-master-{D}.jsonl'):
    if '"t":"hello"' in l: d=json.loads(l);m=d['map'];v=d['version'];g=d['match']
    elif '"t":"tick"' in l and '"fresh"' in l and 'pv-gpu-flow' in l and v in('v11','v12'):
        d=json.loads(l)
        if d['ts']<1797966358000 or 1797972398000<=d['ts']<=1797973061000: continue
        k='v13' if inn(d['ts'],a13) else 'v14' if inn(d['ts'],a14) else 'alone'
        out.setdefault((m,v,k),{}).setdefault(g,[]).append(d['fresh'])
for k in sorted(out):
    x=out[k]; al=[f for q in x.values() for f in q]; print(k,'games',len(x),'moves',len(al),'mean',round(st.mean(al)))
