#!/bin/zsh
# alike.sh BIN TICKS FILE TAG [args]: near-alike positions on columns-21 all in one solve, WAVE_WINDOW at a time (GOAL: worth that at least?)
unsetopt bgnice; export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
cd /Users/me/Projects/victris/race; B=$1; D=$2; F=$3; T=$4; shift 4; [ -n "$GOAL" ] && export WAVE_GOAL=$GOAL
/usr/bin/time -l bin/fed/$B --list /dev/null --ticks /dev/null --positions ${MAP:-columns-21}=$F --maxdist 99 --max $D --wave ${SIZE:-100000} --one-bits 20 --threads 1 --out runs/al_$T.jsonl --wave-check 0 --wave-nodes ${NODES:-1.7} --wave-lasts ${LASTS:-1} --wave-plans ${PLANS:-150} --wave-strips ${STRIPS:-1.2} --wave-asked 0.3 --wave-cells ${CELLS:-24} --wave-misses 2 --wave-turns ${TURNS:-40} --wave-todo 4 --wave-from 2 --wave-most ${MOST:-200} --wave-tries 2 --wave-eps 0.01 $@ > runs/al_$T.err 2>&1
python3 - runs/al_$T $GOAL <<'P'
import json,sys,re
g=float(sys.argv[2]) if len(sys.argv)>2 else None; n={}
for l in open(sys.argv[1]+'.jsonl'):
    j=json.loads(l); d=j['d']; e=0.01*(1+0.8*(d-2))+1e-4; c=n.setdefault(d,[0,0,0]); c[0]+=1
    if g is None: c[1]+=j['hi']-j['lo']<=2*e
    else: c[1]+=j['lo']>=g-e; c[2]+=j['hi']<=g+e and j['lo']<g-e
t={}
for l in open(sys.argv[1]+'.err',errors='replace'):
    m=re.match(r'(\d+) ticks: Went',l)
    if m: k=lambda x:float(re.search(r'\b'+x+r': ([\d.]+)',l)[1]); ms=[round(float(x)) for x in re.search(r' ms: \[([^\]]*)\]',l)[1].split(',')]; t[int(m[1])]='%.1f s, GPU %.1f, %d waves, %d lists; ms: start %d, waiting %d, lists %d; %d positions'%(k('secs'),k('gpu_ms')/1e3,k('waves'),k('made'),ms[0],ms[1],ms[4],re.search(r'nodes: (\d+), lasts',l) and int(re.search(r'nodes: (\d+), lasts',l)[1]))
    if l.startswith('no room'): print(l[:200])
for d in sorted(n): print(d,'ticks:',n[d][0],'positions,', ('solved %d'%n[d][1]) if g is None else 'at least %g: %d, at most: %d, open %d'%(g,n[d][1],n[d][2],n[d][0]-n[d][1]-n[d][2]),'|',t.get(d))
print(open(sys.argv[1]+'.err',errors='replace').read().split('\n')[-2])
P
