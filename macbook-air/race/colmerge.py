# colmerge.py: every answer for the columns list at 4 and 5 ticks into one file; compares all that both the CPU and the GPU have
import json,glob
ids=[str(json.loads(l)['game']) for l in open('setups/in1/setups-columns-12hp-check5.jsonl')]
C={}; G={}
for f in ['runs/check5_cpu_a.jsonl','runs/check5_cpu_b.jsonl','runs/c40_cpu.jsonl']+glob.glob('runs/check5_cpu_c*.jsonl')+glob.glob('runs/chk5_cpu*.jsonl'):
    for l in open(f):
        try: d=json.loads(l)
        except Exception: continue
        for r in d['rows']:
            if 'worth' in r: C[(str(d['g']),r['d'])]=r['worth']
def put(k,lo,hi):
    a=G.setdefault(k,[]); a.append((lo,hi))
for f in glob.glob('setups/out1/rev.d5.*.jsonl')+glob.glob('setups/out1/r2.*.jsonl'):
    for l in open(f): d=json.loads(l); put((str(d['game']),d['d']),d['lo'],d['hi'])
for f in ('runs/al_l5.jsonl','runs/al_l6.jsonl','runs/al_l7.jsonl','runs/al_l4.jsonl'):
    try:
        for l in open(f): d=json.loads(l); put((str(d['g']),d['d']),d['lo'],d['hi'])
    except FileNotFoundError: pass
both=bad=self=0; out=open('setups-columns-12hp-check5.answers.jsonl','w'); S={}
for r in (4,5):
    e=0.01*(1+0.8*(r-2)); n=o=no=c=g=0
    for i in ids:
        k=(i,r); L=G.get(k,[])
        if len(L)>1 and max(x[0] for x in L)>min(x[1] for x in L)+0.003: self+=1; print('GPU against itself',k,L)
        if k in C and L:
            both+=1
            for lo,hi in L:
                if not lo-0.003<=C[k]<=hi+0.003: bad+=1; print('WRONG',k,(lo,hi),C[k])
        n+=1
        if k in C: c+=1; out.write(json.dumps({'game':i,'d':r,'lo':round(C[k],4),'hi':round(C[k],4)})+'\n')
        elif L:
            lo=max(x[0] for x in L); hi=min(x[1] for x in L); lo,hi=min(lo,hi),max(lo,hi)
            j={'game':i,'d':r,'lo':round(lo,4),'hi':round(hi,4)}
            if hi-lo>2*e+4e-4: j['open']=True; o+=1
            else: g+=1
            out.write(json.dumps(j)+'\n')
        else: no+=1
    print(r,'ticks:',n,'positions; by the CPU',c,', by the GPU',g,', open',o,', none',no)
print('both had',both,', wrong',bad,', GPU against itself',self)
