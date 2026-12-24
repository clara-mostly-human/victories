# known.py NAME: a run's worths against known/
import json, sys
a = {}
for m in ('columns', 'arena', 'pillars'):
    for j in map(json.loads, open(f'known/{m}.jsonl')): a[(j['game'], j['tick'], j['us'])] = j['worths']
n = {}
for j in map(json.loads, open(f'runs/{sys.argv[1]}.jsonl')):
    k = a[(j['g'], j['t'], j['x'])]
    for r in j['rows']:
        c = n.setdefault(r['d'], [0, 0, 0, []])
        if 'worth' not in r: c[2] += 1
        elif str(r['d']) in k:
            c[0] += 1
            if abs(k[str(r['d'])] - r['worth']) > 0.0021: c[1] += 1; c[3].append((j['g'], j['t'], j['x'], k[str(r['d'])], r['worth']))
for d, c in sorted(n.items()): print(f'{d} ticks: {c[0]} compared, {c[1]} differ, {c[2]} not done', c[3][:5])
