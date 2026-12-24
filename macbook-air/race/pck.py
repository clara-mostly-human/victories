import json,glob
W={}
for l in open('runs/pck_cpu.jsonl'):
    d=json.loads(l)
    for r in d['rows']:
        if r.get('d')==3 and 'worth' in r: W[d['g']]=r['worth']
n=b=0; worst=0
for f in sorted(glob.glob('setups/out2/setups-pillars-3ticks.answers.*.jsonl')):
    for l in open(f):
        j=json.loads(l); w=W.get(j['game'])
        if w is None: continue
        n+=1; off=max(j['lo']-w,w-j['hi']); worst=max(worst,off)
        if off>0.02: b+=1; print(j,w)
print(len(W),'on the CPU',n,'compared',b,'wrong, furthest off',round(worst,4))
