# score.py FILE..: the games of joint-games.sh, for A (the joint search)
import re, sys, math
for fs in [[f] for f in sys.argv[1:]] + [sys.argv[1:]]:
    G = [l.split() for f in fs for l in open(f) if l.startswith('GAME ')]
    if not G: continue
    s = [float(g[2]) for g in G]; h = [float(g[3]) for g in G]; n = len(G)
    sd = lambda x: math.sqrt(sum((v - sum(x)/n)**2 for v in x) / max(n - 1, 1) / n)
    i = G[0].index('lines'); la = sum(float(g[i+1]) for g in G)/n; lb = sum(float(g[i+2]) for g in G)/n
    print(fs[0].split('/')[-1] if len(fs) == 1 else 'all', n, 'games:', sum(v == 1 for v in s), 'won', sum(v == 0 for v in s), 'lost', sum(v == .5 for v in s), 'drawn, %.1f%% +-%.1f, hp %+.1f +-%.1f, lines %.0f v %.0f' % (100*sum(s)/n, 100*sd(s), sum(h)/n, sd(h), la, lb))
