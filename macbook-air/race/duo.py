# duo.py TAG TAG...: runs of one.sh side by side, deepest ticks: solved, wrong, and over those that all of them solved: sum of seconds, GPU ms, waves, positions, plays; and over all
import json,sys,re
b='/Users/me/Projects/victris/race/'
W={(j['g'],j['t'],j['x']):j for j in map(json.loads,open(b+'fixed/fixed60.jsonl'))}
R={}
for T in sys.argv[1:]:
    rows=[json.loads(l) for l in open(b+'runs/on_%s.jsonl'%T)]; rows=[r for r in rows if 'lo' in r]; went=[]
    for l in open(b+'runs/on_%s.err'%T,errors='replace'):
        m=re.match(r'(\d+) ticks: Went \{ waves: (\d+), gpu_ms: ([\d.]+), secs: ([\d.]+), (?:ms: \[([^]]*)\], )?nodes: \[([^]]*)\], cells: \[([^]]*)\]',l)
        if m: went.append((float(m[4]),float(m[3]),int(m[2]),sum(int(x) for x in m[6].split(',')),sum(int(x) for x in m[7].split(','))))
    D=max(r['d'] for r in rows); A=R[T]={}
    for r,w in zip(rows,went):
        if r['d']!=D: continue
        k=(r['g'],r['t'],r['x']); tru=W[k]['worth'][str(D)]; off=max(r['lo']-tru,tru-r['hi'],0)
        A[k]=(r['hi']-r['lo']<=2*.01*(1+.8*(D-2))+1e-4,off>0.002,w)
both=[k for k in R[sys.argv[1]] if all(k in A and A[k][0] for A in R.values())]
allk=[k for k in R[sys.argv[1]] if all(k in A for A in R.values())]
for T,A in R.items():
    f=lambda ks:' '.join(('%.1f s','%.0f ms','%d waves','%d positions','%d plays')[i]%sum(A[k][2][i] for k in ks) for i in range(5))
    g=sorted(a[2][0] for a in A.values() if a[0])
    print('         '+T+' solved within seconds: '+'  '.join('%g: %d'%(t,sum(x<=t for x in g)) for t in (.05,.1,.2,.3,.5,.75,1,1.5,2,3,5,8,99)))
    print('%-8s solved %d of %d, %d wrong | %d solved by all: %s | all %d: %s'%(T,sum(a[0] for a in A.values()),len(A),sum(a[1] for a in A.values()),len(both),f(both),len(allk),f(allk)))
