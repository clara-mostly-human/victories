# score.py FOLDER: A's games won in an arena folder so far (starts by turns: A sits first on even places, second on odd ones), from the last line of each game
import glob, json, sys, re
w = d = l = 0; bad = 0; ticks = 0
for p in sorted(glob.glob(sys.argv[1] + '/*.jsonl')):
    L = open(p).read().strip().split('\n'); r = json.loads(L[-1]); h = json.loads(L[0])
    if r.get('type') != 'result': bad += 1; continue
    n = [b['name'] for b in h['bots']]; ticks += r['final_tick']
    a = [i for i, x in enumerate(n) if x.lower().startswith('a')] ; seat = a[0] if len(a) == 1 else None
    if seat is None: seat = int(re.search(r'-(\d+)-columns', p)[1]) % 2
    if r.get('winner') in (None, 0): d += 1
    elif r['winner'] - 1 == seat: w += 1
    else: l += 1
n = w + d + l
if n: s = (w + d / 2) / n; print('%d games: A won %d, drew %d, lost %d: %.1f%% +-%.1f (one standard error); %d ticks a game; %d under way or broken' % (n, w, d, l, 100 * s, 100 * (s * (1 - s) / n) ** .5, ticks / n, bad))
