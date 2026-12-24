# vs.py TAG: of a run of play.sh: the waves' seconds against the CPU solver's (one slow core, seven-air-1908) on the same positions, by depth
import json,re,sys
b='/Users/me/Projects/victris/race/'; T=sys.argv[1]
W={}
for l in open(b+'seven/seven-air-1908.jsonl'):
    j=json.loads(l); W[(j['g'],j['t'],j['x'])]={r['d']:(r['worth'],r['secs']) for r in j['rows'] if r.get('worth') is not None}
G={};R={};C={}
for l in open(b+'runs/pl_%s.jsonl'%T):
    j=json.loads(l); k=(j['g'],j['t'],j['x']); w=W.get(k,{}).get(j['d']); d=j['d']
    c=C.setdefault(d,[0,0,0.0,0.0,0]); c[0]+=1
    if j['hi']-j['lo']<=0.02*(1+.8*(d-2))+1e-4:
        c[1]+=1
        if w: c[2]+=w[1]; c[4]+=1
    if w: c[3]+=w[1]
for l in open(b+'runs/pl_%s.err'%T,errors='replace'):
    m=re.match(r'(\d+) ticks: Went.*gpu_ms: ([\d.]+), secs: ([\d.]+)',l)
    if m: g=G.setdefault(int(m[1]),[0.0,0.0]); g[0]+=float(m[2])/1e3; g[1]+=float(m[3])
for d in sorted(C): print('%d ticks: %d positions, solved %d; waves %.1f s in all (GPU %.1f s); the CPU, one slow core: %.1f s for those %d solved (all it solved %.1f s)'%(d,C[d][0],C[d][1],G[d][1],G[d][0],C[d][2],C[d][4],C[d][3]))
