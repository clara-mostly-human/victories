# fix.py TAG: a run of fix.sh against the true worths: solved, wrong, positions and plays, seconds
import json,sys,re,os
T=sys.argv[1]; b='/Users/me/Projects/victris/race/'
W={(j['g'],j['t'],j['x']):j for j in map(json.loads,open(b+'fixed/fixed60.jsonl'))}
R={}
for l in open(b+'runs/fx_%s.jsonl'%T):
    j=json.loads(l)
    if 'lo' in j: R[(j['g'],j['t'],j['x'],j['d'])]=(j['lo'],j['hi'])
eps=float(os.environ.get('EPS','0.01'))
for d in sorted({k[3] for k in R}):
    r={k:v for k,v in R.items() if k[3]==d}; op=bad=0; far=0
    for (g,t,x,_),(lo,hi) in r.items():
        w=W[(g,t,x)]['worth'][str(d)]
        if hi-lo>2*eps*(1+.8*(d-2))+1e-4: op+=1
        off=max(lo-w,w-hi,0)
        if off>0.002: bad+=1; print('   WRONG',W[(g,t,x)]['kind'],g,t,x,d,'true',w,'got',lo,hi)
    print(d,'ticks: positions',len(r),'open',op,'wrong',bad)
for l in open(b+'runs/fx_%s.err'%T,errors='replace'):
    m=re.match(r'(\d+) ticks: Went \{ waves: (\d+), gpu_ms: ([\d.]+), secs: ([\d.]+), nodes: \[([^]]*)\], cells: \[([^]]*)\]',l)
    if m: print('  ',m[1],'ticks: waves',m[2],'gpu ms',round(float(m[3]),1),'s',round(float(m[4]),2),'positions',sum(int(x) for x in m[5].split(',')),'plays',sum(int(x) for x in m[6].split(',')),re.search(r'wrong: (\[[^]]*\])',l)[1])
    elif l.startswith('wave:') or 'panicked' in l or 'WRONG' in l or 'peak memory' in l: print('  ',l.strip()[:300])
