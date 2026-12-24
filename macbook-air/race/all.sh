#!/bin/zsh
# all.sh BIN TICKS N TAG: all 59 test positions, N together (env as fix.sh): seconds and how many solved
cd /Users/me/Projects/victris/race
CHECK=${CHECK:-0} ./fix.sh $@ > /dev/null 2>&1
python3 - $2 $4 <<'P'
import json,re,sys
D=int(sys.argv[1]); T=sys.argv[2]
W={(j['g'],j['t'],j['x']):j for j in map(json.loads,open('fixed/fixed60.jsonl'))}
rows=[json.loads(l) for l in open('runs/fx_%s.jsonl'%T)]
for d in range(2,D+1):
    ok=wr=n=0
    for r in rows:
        if r.get('d')!=d: continue
        n+=1; t=W[(r['g'],r['t'],r['x'])]['worth'][str(d)]
        if r['lo'] is None or r['hi'] is None: wr+=1; continue
        wr+=max(r['lo']-t,t-r['hi'],0)>0.002; ok+=r['hi']-r['lo']<=.02*(1+.8*(d-2))+1e-4
    went=[l for l in open('runs/fx_%s.err'%T,errors='replace') if l.startswith('%d ticks: Went'%d)]
    g=lambda k:sum(float(re.search(k+r': ([\d.]+)',l).group(1)) for l in went)
    s=lambda k:sum(sum(int(x) for x in re.search(k+r': \[([^\]]*)\]',l).group(1).split(',')) for l in went)
    print('%d ticks: solved %d of %d, %d wrong, %.2f s (gpu %.2f), waves %d, positions %d, plays %d'%(d,ok,n,wr,g('secs'),g('gpu_ms')/1e3,g('waves'),s('nodes'),s('cells')))
for l in open('runs/fx_%s.err'%T,errors='replace'):
    if l.startswith('no room') or l.startswith('wave:'): print(l.strip()[:260])
P
