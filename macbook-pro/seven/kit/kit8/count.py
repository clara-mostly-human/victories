"""count.py: how many of the positions in the shared folder have a 7-tick answer."""
import collections, glob, json, os, sys
out = sys.argv[1] if len(sys.argv) > 1 else '/mnt/project-files/solver-race/costly/seven/cloud'
n = collections.Counter()
for f in glob.glob(out + '/*.jsonl'):
    m = os.path.basename(f).split('.')[0]
    for l in open(f):
        r = [r for r in json.loads(l).get('rows', []) if 'worth' in r]
        n[m, 'positions'] += 1
        n[m, 'to 7 ticks'] += bool(r) and r[-1]['d'] == 7
        n[m, 'to 6 ticks only'] += bool(r) and r[-1]['d'] == 6
for m in ('columns', 'pillars', 'arena'):
    print(m, *(f'{k} {n[m, k]}' for k in ('positions', 'to 7 ticks', 'to 6 ticks only')))
