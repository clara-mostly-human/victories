# one.py TAG [v]: a run of one.sh by depth and kind: solved, wrong, seconds and GPU time a solve (middle, mean), positions, plays
import json,sys,re,os
T=sys.argv[1]; b='/Users/me/Projects/victris/race/'
W={(j['g'],j['t'],j['x']):j for j in map(json.loads,open(b+'fixed/fixed60.jsonl'))}
rows=[json.loads(l) for l in open(b+'runs/on_%s.jsonl'%T)]; rows=[r for r in rows if 'lo' in r]
went=[]
for l in open(b+'runs/on_%s.err'%T,errors='replace'):
    m=re.match(r'(\d+) ticks: Went \{ waves: (\d+), gpu_ms: ([\d.]+), secs: ([\d.]+), (?:ms: \[([^]]*)\], )?nodes: \[([^]]*)\], cells: \[([^]]*)\]',l)
    if m: went.append((int(m[1]),int(m[2]),float(m[3]),float(m[4]),sum(int(x) for x in m[6].split(',')),sum(int(x) for x in m[7].split(',')),[float(x) for x in (m[5] or '0,0,0,0,0').split(',')]))
    elif l.startswith('wave:') or 'panicked' in l or 'WRONG' in l: print('  ',l.strip()[:200])
assert len(rows)==len(went),(len(rows),len(went))
eps=float(os.environ.get('EPS','0.01')); A={}
for r,w in zip(rows,went):
    j=W[(r['g'],r['t'],r['x'])]; assert r['d']==w[0]; d=r['d']
    tru=j['worth'][str(d)]; off=max(r['lo']-tru,tru-r['hi'],0); op=r['hi']-r['lo']>2*eps*(1+.8*(d-2))+1e-4
    A.setdefault((d,j['kind']),[]).append((op,off,w))
    if off>0.002: print('   WRONG',j['kind'],r['g'],r['t'],d,'true',tru,'got',r['lo'],r['hi'])
    if len(sys.argv)>2 and d==max(x['d'] for x in rows): print(j['kind'],r['g'],r['t'],'open' if op else 'ok','%.3f %.3f'%(r['lo'],r['hi']),'true',tru,'waves %d gpu %.0f ms %.2f s positions %d plays %d'%w[1:6],'open %.0f gpu wait %.0f in %d trips, last ticks %.0f, lists %.0f ms'%tuple(w[6]))
def mid(v): v=sorted(v); return v[len(v)//2] if v else 0
print('ticks kind    solved/of wrong | of the solved: s middle, mean | gpu ms middle, mean | positions middle, mean | plays middle, mean')
for (d,k),v in sorted(A.items()):
    s=[x[2] for x in v if not x[0]]; n=max(1,len(s)); f=lambda i,p: (p+' '+p)%(mid([x[i] for x in s]),sum(x[i] for x in s)/n)
    print(d,'%-6s'%k,len(s),'/',len(v),sum(x[1]>0.002 for x in v),'|',f(3,'%.3f'),'|',f(2,'%.0f'),'|',f(4,'%d'),'|',f(5,'%d'),'| ms open, wait, trips, last ticks, lists, mean:',*['%.0f'%(sum(x[6][i] for x in s)/n) for i in range(5)])
