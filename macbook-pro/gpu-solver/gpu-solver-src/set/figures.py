import json, sys
n = sys.argv[1]
k = sum(1 for _ in open(f'runs/{n}.jsonl'))
for l in open(f'runs/{n}.err'):
    if l.startswith('{"mill"'):
        m = json.loads(l)['mill']
        w = m['wall'] - m['start_ms'] / 1e3
        g, c = m['gpu_busy'] * m['wall'], m['threads_busy'] * m['wall']
        print(f"{n}: {k} positions in {w:.1f} s = {k * 60 / w:.0f} a minute; GPU {g:.1f} s = {100 * g / w:.0f}% busy; feeding core working {c:.1f} s; {m['rounds']} rounds, {m['duos_there']} 2-tick games there on average, {m['played'] / 1e6 / max(g, 1e-9):.1f} million pairs played a second of GPU time (GPU programs made ready in {m['start_ms'] / 1e3:.1f} s, not counted)")
