# goal.py TAG GOAL: of a play.sh run with WAVE_GOAL: how many are settled (worth GOAL at least, or at most), how many wrongly by the CPU's worth; and seconds
import json,sys,re
b='/Users/me/Projects/victris/race/'; T,g=sys.argv[1],float(sys.argv[2]); W={}; S={}
for l in open(b+'seven/seven-air-1908.jsonl'):
    j=json.loads(l); W[(j['g'],j['t'],j['x'])]={r['d']:r['worth'] for r in j['rows'] if r.get('worth') is not None}
n={}
for l in open(b+'runs/pl_%s.jsonl'%T):
    j=json.loads(l); d=j['d']; w=W.get((j['g'],j['t'],j['x']),{}).get(d); c=n.setdefault(d,[0,0,0,0,0]); e=0.01*(1+0.8*(d-2))+1e-4
    c[0]+=1; up=j['lo']>=g-e; down=j['hi']<=g+e; c[1]+=up; c[2]+=down and not up
    if w is None: continue
    c[3]+=1; c[4]+=(up and w<g-e-.003) or (down and w>g+e+.003)
t={}
for l in open(b+'runs/pl_%s.err'%T,errors='replace'):
    m=re.match(r'(\d+) ticks: Went',l)
    if m:
        x=t.setdefault(int(m[1]),[0,0]); x[0]+=float(re.search(r'secs: ([\d.]+)',l)[1]); x[1]+=float(re.search(r'gpu_ms: ([\d.]+)',l)[1])/1e3
for d in sorted(n): c=n[d]; print('%d ticks: %d positions; worth %g at least %d, at most %d, open %d; compared with the CPU %d, wrong %d | %.1f s (GPU %.1f)'%(d,c[0],g,c[1],c[2],c[0]-c[1]-c[2],c[3],c[4],*t.get(d,[0,0])))
