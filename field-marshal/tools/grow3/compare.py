import json,sys,statistics as st,collections
def load(f): return {(j['g'],j['t']):j for j in map(json.loads,open(f))}
base=load(sys.argv[1])
def deep(j):
    d=[r['d'] for r in j['rows'] if not r.get('stopped')]; return d[-1] if d else 0
print('base', len(base), sorted(collections.Counter(deep(j) for j in base.values()).items()))
for f in sys.argv[2:]:
    o=load(f); bad=0; n=0; ratio=[]; grow=[]; cut=tested=plain=nodes=0; dd=[]
    for k,j in o.items():
        b={r['d']:r for r in base[k]['rows'] if not r.get('stopped')}
        done=[r for r in j['rows'] if not r.get('stopped')]
        dd.append((deep(j)-deep(base[k]), 'close' if j['dist']<=4 else 'far'))
        for r in done:
            if r['d'] in b:
                n+=1
                if abs(b[r['d']]['worth']-r['worth'])>0.002: bad+=1; print('MISMATCH',f,k,r['d'],r['worth'],b[r['d']]['worth'])
                if b[r['d']]['secs']>0.5: ratio.append(b[r['d']]['secs']/max(r['secs'],1e-3))
            cut+=r['cut']; tested+=r['tested']; plain+=r['plain']; nodes+=r['nodes']
        for a,c in zip(done,done[1:]):
            if a['secs']>=0.05: grow.append(c['secs']/a['secs'])
    print(f, len(o), 'deepest', sorted(collections.Counter(deep(j) for j in o.values()).items()), 'compared', n, 'mismatches', bad)
    print('   speed-up on the same depth: median', round(st.median(ratio),1) if ratio else None, 'n', len(ratio), '| time growth a tick median', round(st.median(grow),1) if grow else None, '| extra ticks v base', sorted(collections.Counter(d for d,_ in dd).items()), 'close', sorted(collections.Counter(d for d,w in dd if w=='close').items()))
    print('   cut', cut, 'tested', tested, 'plain', plain, 'game nodes', nodes)
