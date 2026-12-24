# err.py REF RUN...: how far a run's worths are from the reference's, by ticks, with its work
import json,sys
def load(f):
    o={}
    for l in open(f'runs/{f}.jsonl'):
        j=json.loads(l)
        for r in j['rows']:
            if 'd' in r and r.get('worth') is not None: o[(j['g'],j['t'],r['d'])]=(r['worth'],r.get('secs',0))
    return o
ref=load(sys.argv[1])
for f in sys.argv[2:]:
    a=load(f); w=''
    for l in open(f'runs/{f}.err'):
        if l.startswith('{"mill"'):
            m=json.loads(l)['mill']; w=f"duos {m['duos']/1e3:.0f} k, cells {m['cells']/1e6:.0f} M, met {m['deep']['kids']/1e3:.0f} k, gpu {m['lines_ms']/1e3:.1f} s, wall {m['wall']:.1f} s, feeder {m['deep'].get('feeder_s',0):.1f} s"
    print(f, w)
    for d in sorted({k[2] for k in a}):
        e=sorted(abs(a[k][0]-ref[k][0]) for k in a if k[2]==d and k in ref)
        if e: print(f'   {d} ticks: {len(e)} worths, mean off {sum(e)/len(e):.5f}, 90% under {e[int(.9*(len(e)-1))]:.5f}, most {e[-1]:.5f}')
