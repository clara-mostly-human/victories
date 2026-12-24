# lines a move of each game: lines.py FILE [FROM]: game, seat, won, A in sight, A guessing, B in sight, B guessing; then the mean from game FROM on
import re, sys
n = int(sys.argv[2]) if len(sys.argv) > 2 else 0
t = [[0, 0] for _ in range(4)]
for i, l in enumerate(x for x in open(sys.argv[1]) if x.startswith('GAME')):
    if i < n: continue
    w = l.split(); p = l.split(' | ')[1:3]; q = []
    for side in (0, 1):
        for k in ('pv-gpu-flow', 'pv-gpu-flow-guess'):
            m = re.search(r'(?:^| )' + k + r':(\d+)x(\d+)k', p[side ^ int(w[2])]); q.append(int(m[2]) if m else 0)
            if m: t[len(q) - 1][0] += int(m[1]); t[len(q) - 1][1] += int(m[1]) * int(m[2])
    print(*w[1:5], *q)
print('mean', [round(b / max(a, 1)) for a, b in t])
