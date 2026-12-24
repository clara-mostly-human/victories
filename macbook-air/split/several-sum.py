# several-sum.py FOLDER..: the kit's tables of several passes together: thousand new lines a move of all searches of a case, hand-overs 0 and 12.
# A case counts only in passes where every search has a line for it, with lines, with both hand-overs.
import re, sys, statistics as st
t = {}
for p, d in enumerate(sys.argv[1:]):
    ways = [open(f'{d}/ways-{s}.txt').read().strip().split(',') for s in 'ABC']
    for armed in (0, 12):
        for s in range(3):
            at = {}
            for l in open(f'{d}/{"ABC"[s]}-{armed}.txt', errors='replace'):
                q = re.match(r'^(\w+)-21, (\S+), \d+ moves of \d+ ms: (\d+) new lines a move \((\d+) at least\).*?; (\d+) batches of (\d+) positions.*?the core waits (\d+)%; over time by (\S+) ms on average, (\S+) at most', l)
                w = re.match(r'^(\w+)-21, (\S+): the GPU at work (\d+)%', l)
                if q:
                    m = q[1]; at.setdefault(m, []).append([q[2]] + [float(q[k]) for k in range(3, 10)] + [0])
                elif w: at[w[1]][-1][8] = float(w[3])
            for m, rows in at.items():
                cases = [i for i, w in enumerate(ways[s]) if w != '-']
                for i, r in zip(cases, rows): t.setdefault((i, m), {}).setdefault((p, armed), {})[s] = r
ways = [open(f'{sys.argv[1]}/ways-{s}.txt').read().strip().split(',') for s in 'ABC']
short = lambda w: w.replace('t8h128', '').replace('n512', '')
print('case | map | passes | thousand new lines a move, all searches: 0 | 12 | change | of what one gets alone: 0 | 12 | fewest of a move 0 | 12 | longest over, ms 0 | 12 | GPU at work, all: 0 | 12')
ok = {}
for (i, m), g in t.items():
    n = sum(w[i] != '-' for w in ways)
    ok[i, m] = [p for p in range(len(sys.argv) - 1) if all(len(g.get((p, a), {})) == n and all(r[1] > 0 for r in g[p, a].values()) for a in (0, 12))]
tot = {}
for i in range(len(ways[0])):
    for m in ('arena', 'columns', 'pillars'):
        g, ps = t[i, m], ok[i, m]
        if not ps: continue
        s = {a: [sum(r[1] for r in g[p, a].values()) for p in ps] for a in (0, 12)}
        al = {a: st.mean([(t[0, m][p, a][0][1] + (t[12, m][p, a][0][1] if p in ok[12, m] else t[0, m][p, a][0][1])) / 2 for p in ps]) for a in (0, 12)}
        c = [100 * (y / x - 1) for x, y in zip(s[0], s[12])]
        tot.setdefault(i, []).extend(c)
        f = lambda a, k, h: h([r[k] for p in ps for r in g[p, a].values()])
        gpu = {a: st.mean([sum(r[8] for r in g[p, a].values()) for p in ps]) for a in (0, 12)}
        print(' + '.join(short(w[i]) for w in ways if w[i] != '-'), '|', m, '|', len(ps), '| %.0f | %.0f | %+.0f%% | %.0f%% | %.0f%% | %.0f | %.0f | %.1f | %.1f | %.0f%% | %.0f%%' % (st.mean(s[0]) / 1e3, st.mean(s[12]) / 1e3, st.mean(c), 100 * st.mean(s[0]) / al[0], 100 * st.mean(s[12]) / al[12], f(0, 2, min) / 1e3, f(12, 2, min) / 1e3, f(0, 7, max), f(12, 7, max), gpu[0], gpu[12]))
print('change with 12, over maps and passes, ± two standard errors:')
for i, c in tot.items(): print(' + '.join(short(w[i]) for w in ways if w[i] != '-'), '%+.1f%% ± %.1f (%d)' % (st.mean(c), 2 * st.stdev(c) / len(c) ** .5, len(c)))
c = [v for x in tot.values() for v in x]; print('all %+.1f%% ± %.1f (%d pairs)' % (st.mean(c), 2 * st.stdev(c) / len(c) ** .5, len(c)))
