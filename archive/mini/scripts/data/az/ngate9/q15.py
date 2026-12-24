# chunks.py REPLAYDIR BASESEED: A-B-draws by chunks of 25 pairs (seeds BASE..BASE+24, ...), from the replays
# (winner k is bots[k-1]'s seat name A or B; null a draw).
import json, sys, glob, collections
base = int(sys.argv[2]); c = collections.defaultdict(lambda: [0, 0, 0])
for f in glob.glob(sys.argv[1] + '/*.jsonl'):
    lines = open(f).read().splitlines()
    h = json.loads(lines[0]); r = json.loads(lines[-1])
    if r.get('type') != 'result': continue
    k = (h['seed'] - base) // 15
    w = r['winner']
    if w is None: c[k][2] += 1
    else: c[k][0 if h['bots'][w - 1]['name'] == 'A' else 1] += 1
tot = [0, 0, 0]
for k in sorted(c):
    a, b, d = c[k]; n = a + b + d; tot = [tot[0] + a, tot[1] + b, tot[2] + d]
    print(f"pairs {15*k}-{15*k+14} (seeds {base+15*k}-{base+15*k+14}): A {a} - B {b} - draws {d} of {n} = {100*(a+d/2)/n:.1f}%")
n = sum(tot); print(f"all: A {tot[0]} - B {tot[1]} - draws {tot[2]} of {n} = {100*(tot[0]+tot[2]/2)/max(n,1):.1f}%")
