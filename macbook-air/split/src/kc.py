"""kc.py: what the switch costs a line on the core, by start and by move, from keptcost.sh"""
import sys,re,glob,statistics as st,collections
rows=collections.defaultdict(dict)
for f in glob.glob('out/kc/*-[%s].txt'%''.join(sys.argv[1:3] or '01')):
    m,s,c=re.match(r'out/kc/(\w+)-21-(\d+)-(\w)\.txt',f).groups(); t=open(f).read()
    by=[[(int(k),float(x),float(w)) for k,x,w in re.findall(r'\| (\d+)k kept: (\d+) cycles, ([\d.]+) waits',l)] for l in t.split('\n') if l.startswith('by move')]
    if not by: continue
    rows[(m,int(s))][c]=dict(cyc=[min(b[i][1] for b in by) for i in range(min(map(len,by)))],w=[b[2] for b in by[0]],kept=[b[0] for b in by[0]],ns=min(map(float,re.findall(r'(\d+) ns a line',t))),ins=min(map(float,re.findall(r'(\d+) instr',t))),bad='not in the tree' in t)
out=[]; mv=collections.defaultdict(list)
for k,v in sorted(rows.items()):
    if len(v)<2: continue
    a,b=(v[c] for c in (sys.argv[1:3] or '01')); n=min(len(a['cyc']),len(b['cyc'])); r=sum(b['cyc'][:n])/sum(a['cyc'][:n]); out.append((k[0],r,b['ns']/a['ns'],b['ins']/a['ins']))
    for i in range(n): mv[i].append(b['cyc'][i]/a['cyc'][i])
    print(k,f"cycles x{r:.2f}, time x{b['ns']/a['ns']:.2f}, instructions x{b['ins']/a['ins']:.2f}; waits a line off {st.mean(a['w']):.2f} on {st.mean(b['w']):.2f}; by move",' '.join(f"{b['cyc'][i]/a['cyc'][i]:.2f}" for i in range(n)),'; kept on',b['kept'],'NOT ALL MOVES' if a['bad'] or b['bad'] else '')
ci=lambda x:(st.mean(x),1.96*st.stdev(x)/len(x)**.5) if len(x)>1 else (x[0],0)
for name in sorted({o[0] for o in out})+['all']:
    o=[x for x in out if name in('all',x[0])]
    print(name,len(o),'starts: cycles x%.2f +-%.2f, time x%.2f +-%.2f, instructions x%.2f +-%.2f'%(*ci([x[1] for x in o]),*ci([x[2] for x in o]),*ci([x[3] for x in o])))
print('by move:',' '.join('%.2f+-%.2f'%ci(v) for i,v in sorted(mv.items())))
