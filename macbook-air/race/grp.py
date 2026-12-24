# grp.py RUN...: what a run with groups came to, one line each
import sys,json
for f in sys.argv[1:]:
    e=open(f'runs/{f}.err').read(); j=None
    for l in e.splitlines():
        if l.startswith('{"mill"'): j=json.loads(l)['mill']
    if not j: print(f,'not done'); continue
    d=j['deep']; print(f"{f}: {j['wall']:.1f} s, gpu {j['gpu_busy']*100:.0f}% thread {j['threads_busy']*100:.0f}% feeder {d.get('feeder_s',0):.1f} s helpers {d.get('listers_s',0):.1f} s, lines {j['lines_ms']/1e3:.1f} s, positions met {d['kids']/1e3:.0f} k, wants {d['wants']}, duos {j['duos']/1e3:.0f} k {j['duos_hard']}, ones {j['ones']/1e6:.1f} M, cells {j['cells']/1e6:.0f} M played {j['played']/1e6:.0f} M, led {j['led'][2:6]}, by hand {j['by_hand']}, grouped {d.get('grouped')}, passes {d['passes']}")
