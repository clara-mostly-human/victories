import sys, re, math
# the match of two networks: A's score with its error over pairs of games (the same start, seats swapped), hp, and what each side's moves had
G = [l.split() for l in open(sys.argv[1]) if l.startswith('GAME ')]
pairs, hp, W = {}, [], [0, 0, 0]
K = [{}, {}]
for l in G:
    seed, seat, z, d = int(l[1]), int(l[2]), float(l[3]), int(l[4])
    pairs.setdefault(seed, []).append((z, d)); hp.append(d); W[int(2 * z)] += 1
    text = ' '.join(l); parts = text.split(' | ')
    for i, p in enumerate(parts[1:3]):
        side = i ^ seat
        for n, k, a, ms, mx in re.findall(r'([\w-]+):(\d+)x(\d+)k,(\d+)ms,(\d+)', p):
            v = K[side].setdefault(n, [0, 0, 0, 0]); k = int(k)
            v[0] += k; v[1] += k * int(a); v[2] += k * int(ms); v[3] = max(v[3], int(mx))
n = len(G); full = [p for p in pairs.values() if len(p) == 2]
m = sum(W[i] * i / 2 for i in range(3)) / n
def err(x): a = sum(x) / len(x); return math.sqrt(sum((b - a) ** 2 for b in x) / (len(x) - 1) / len(x)) if len(x) > 1 else float('nan')
e, h = err([(p[0][0] + p[1][0]) / 2 for p in full]), err([(p[0][1] + p[1][1]) / 2 for p in full])
print(f"{n} games: A won {W[2]}, drew {W[1]}, lost {W[0]}: {100 * m:.1f}% +-{100 * e:.1f} (one standard error; 95%: +-{196 * e:.1f}); hp {sum(hp) / n:+.1f} +-{h:.1f} a game")
t = [int(re.search(r'ticks (\d+)', ' '.join(l)).group(1)) for l in G]; s = [int(re.search(r'seen (\d+)', ' '.join(l)).group(1)) for l in G]
mm = sum(int(re.search(r'mismatch (\d+)', ' '.join(l)).group(1)) for l in G)
print(f"ticks {sum(t) / n:.0f} a game, in sight {100 * sum(s) / sum(t):.0f}%, mismatches {mm}")
for i in range(2):
    print('AB'[i], '; '.join(f"{a}: {v[0]} moves, {v[1] / v[0]:.0f}k lines, {v[2] / v[0]:.0f} ms (at most {v[3]})" for a, v in sorted(K[i].items(), key=lambda q: -q[1][0])))
