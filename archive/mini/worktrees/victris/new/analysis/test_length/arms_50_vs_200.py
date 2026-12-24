# Usage: sqlite3 -readonly data/fleet.db -header -csv "select m.match_id,bot,version,release,opponent,opponent_version,map,seat,playbook,e.name exp,arm,started_ms,ended_ms,result,reason,final_tick,rating_change,opponent_rating,rating_before,rating_after,charge_p50_ms,lost_turns,source,remote from matches m left join experiments e on e.id=m.experiment_id order by started_ms" > /some/dir/matches.csv ; python3 arms_50_vs_200.py /some/dir/
import csv, math, sys, collections, random
import sys; S = sys.argv[1].rstrip('/') + '/'
rows = []
for r in csv.DictReader(open(S + 'matches.csv')):
    if r['result'] not in ('win', 'loss', 'draw'):
        continue
    r['s'] = {'win': 1.0, 'loss': 0.0, 'draw': 0.5}[r['result']]
    r['t'] = int(r['started_ms'] or 0)
    r['orat'] = float(r['opponent_rating']) if r['opponent_rating'] else None
    r['rb'] = float(r['rating_before']) if r['rating_before'] else None
    r['ra'] = float(r['rating_after']) if r['rating_after'] else None
    r['rc'] = float(r['rating_change']) if r['rating_change'] else None
    rows.append(r)
rows.sort(key=lambda r: r['t'])

def pct(xs):
    return 100.0 * sum(xs) / len(xs) if xs else float('nan')

def f(x, w=5):
    return ('%*.1f' % (w, x)) if x == x else ' ' * (w - 1) + '-'

arms = collections.OrderedDict()
for r in rows:
    if r['exp'] in ('tempo-on-off', 'round-2') and r['arm']:
        arms.setdefault((r['exp'], r['arm']), []).append(r)

print('== A. win%% by games played, per arm (all opponents) ==')
print('%-30s %4s | %5s %5s %5s %5s %5s %5s | d50-200 d100-200' % ('arm', 'n', '@25', '@50', '@100', '@150', '@200', 'final'))
pts = {}
for k, g in arms.items():
    s = [r['s'] for r in g]
    v = {n: (pct(s[:n]) if len(s) >= n else float('nan')) for n in (25, 50, 100, 150, 200)}
    fin = pct(s)
    pts[k] = (v, fin, len(s))
    d = v[50] - v[200] if len(s) >= 200 else float('nan')
    d2 = v[100] - v[200] if len(s) >= 200 else float('nan')
    print('%-30s %4d | %s %s %s %s %s %s | %s %s' % (k[0][:5] + '/' + k[1], len(s), f(v[25]), f(v[50]), f(v[100]), f(v[150]), f(v[200]), f(fin), f(d, 7), f(d2, 7)))

print()
print('== A2. same, against 2400+ opponents only (wins/games at that point) ==')
print('%-30s | %-10s %-10s %-10s %-10s | final' % ('arm', '@50', '@100', '@200', ''))
for k, g in arms.items():
    out = []
    for n in (50, 100, 200):
        if len(g) >= n:
            h = [r['s'] for r in g[:n] if r['orat'] and r['orat'] >= 2400]
            out.append('%4.1f/%-2d %3.0f%%' % (sum(h), len(h), pct(h)) if h else '-')
        else:
            out.append('-')
    h = [r['s'] for r in g if r['orat'] and r['orat'] >= 2400]
    print('%-30s | %-13s %-13s %-13s | %5.1f/%-3d %3.0f%%' % (k[0][:5] + '/' + k[1], out[0], out[1], out[2], sum(h), len(h), pct(h) if h else 0))

# end point: 200 if available else final when n>=140
print()
print('== B. ranking at 50 vs at the end (arms with >= 140 games; end = game 200 or last) ==')
sel = []
for k, (v, fin, n) in pts.items():
    if n >= 140:
        end = v[200] if n >= 200 else fin
        sel.append((k, v[25], v[50], v[100], end, min(n, 200)))
def ranks(xs):
    o = sorted(range(len(xs)), key=lambda i: -xs[i])
    rk = [0] * len(xs)
    i = 0
    while i < len(o):
        j = i
        while j + 1 < len(o) and xs[o[j + 1]] == xs[o[i]]:
            j += 1
        for m in range(i, j + 1):
            rk[o[m]] = (i + j) / 2 + 1
        i = j + 1
    return rk
def corr(a, b):
    ma, mb = sum(a) / len(a), sum(b) / len(b)
    sa = math.sqrt(sum((x - ma) ** 2 for x in a)); sb = math.sqrt(sum((x - mb) ** 2 for x in b))
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / (sa * sb)
r25 = ranks([x[1] for x in sel]); r50 = ranks([x[2] for x in sel]); r100 = ranks([x[3] for x in sel]); rend = ranks([x[4] for x in sel])
print('%-30s %5s %5s %5s %5s  rank@25 rank@50 rank@100 rank@end' % ('arm', '@25', '@50', '@100', 'end'))
for i, x in enumerate(sel):
    print('%-30s %s %s %s %s  %5.1f %7.1f %7.1f %7.1f  (end n=%d)' % (x[0][0][:5] + '/' + x[0][1], f(x[1]), f(x[2]), f(x[3]), f(x[4]), r25[i], r50[i], r100[i], rend[i], x[5]))
print('arms: %d' % len(sel))
print('Spearman rank@25 vs end: %.2f   rank@50 vs end: %.2f   rank@100 vs end: %.2f' % (corr(r25, rend), corr(r50, rend), corr(r100, rend)))
print('Pearson win%%@50 vs end: %.2f  @100 vs end: %.2f' % (corr([x[2] for x in sel], [x[4] for x in sel]), corr([x[3] for x in sel], [x[4] for x in sel])))
d50 = [x[2] - x[4] for x in sel]; d100 = [x[3] - x[4] for x in sel]; d25 = [x[1] - x[4] for x in sel]
rms = lambda d: math.sqrt(sum(x * x for x in d) / len(d))
print('move from game 25 to end: RMS %.1f, max |%.1f|' % (rms(d25), max(abs(x) for x in d25)))
print('move from game 50 to end: RMS %.1f, mean abs %.1f, max |%.1f|' % (rms(d50), sum(abs(x) for x in d50) / len(d50), max(abs(x) for x in d50)))
print('move from game 100 to end: RMS %.1f, mean abs %.1f, max |%.1f|' % (rms(d100), sum(abs(x) for x in d100) / len(d100), max(abs(x) for x in d100)))
print('theory (pure coin-flip noise, p=0.6): 50->200 sd %.1f ; 100->200 sd %.1f ; 25->200 sd %.1f' % (100 * math.sqrt(.24 * (1 / 50 - 1 / 200)), 100 * math.sqrt(.24 * (1 / 100 - 1 / 200)), 100 * math.sqrt(.24 * (1 / 25 - 1 / 200))))
print('spread of true arm strength: sd of end win%% across arms = %.1f (of which noise at 200 games ~3.5)' % (math.sqrt(sum((x[4] - sum(y[4] for y in sel) / len(sel)) ** 2 for x in sel) / (len(sel) - 1))))
# pairwise order agreement
agree = tot = 0; agree_big = tot_big = 0
for i in range(len(sel)):
    for j in range(i + 1, len(sel)):
        a50 = sel[i][2] - sel[j][2]; ae = sel[i][4] - sel[j][4]
        if a50 == 0 or ae == 0: continue
        tot += 1; agree += (a50 > 0) == (ae > 0)
        if abs(a50) >= 10:
            tot_big += 1; agree_big += (a50 > 0) == (ae > 0)
print('pairs of arms ordered the same at 50 and at end: %d of %d (%.0f%%); when the gap at 50 was 10+ points: %d of %d' % (agree, tot, 100 * agree / tot, agree_big, tot_big))

# C. windows inside long single-configuration runs
print()
print('== C. long runs of one configuration: first 50 vs all 200, every non-overlapping 200-game stretch ==')
runs = {}
for k in (('round-2', 'tree-pads'), ('round-2', 'tree-buffwin'), ('round-2', 'control'), ('tempo-on-off', 'control'), ('tempo-on-off', 'frost-timing'), ('round-2', 'tree-dash-burst')):
    runs['/'.join(k)] = [r for r in arms[k]]
for b, v in (('field-marshal', 'v10'), ('field-marshal', 'v7'), ('foot-soldier', 'v28'), ('field-marshal', 'v6')):
    runs[b + ' ' + v] = [r for r in rows if r['bot'] == b and r['version'] == v]
alld = []; chunks_all = []
for name, g in runs.items():
    s = [r['s'] for r in g]
    ds = []
    for i in range(0, len(s) - 199, 200):
        ds.append((pct(s[i:i + 50]), pct(s[i:i + 200])))
    ch = [pct(s[i:i + 50]) for i in range(0, len(s) - 49, 50)]
    p = sum(s) / len(s)
    sdch = math.sqrt(sum((c - sum(ch) / len(ch)) ** 2 for c in ch) / max(1, len(ch) - 1)) if len(ch) > 1 else float('nan')
    print('%-28s n=%4d overall %.1f | 50-game blocks: %s | sd %.1f (coin-flip expects %.1f)' % (name, len(s), 100 * p, ' '.join('%.0f' % c for c in ch), sdch, 100 * math.sqrt(p * (1 - p) / 50)))
    print('   first50 -> all200 per stretch: ' + '  '.join('%.0f->%.1f' % d for d in ds))
    alld += [a - b for a, b in ds]
    chunks_all += [(c - 100 * p, p) for c in ch]
print('stretches: %d, RMS of (first 50 - all 200): %.1f, max %.1f' % (len(alld), rms(alld), max(abs(x) for x in alld)))
z = [c / (100 * math.sqrt(p * (1 - p) / 50)) for c, p in chunks_all]
print('all 50-game blocks: %d, variance ratio against coin-flip (1.0 = pure chance): %.2f' % (len(z), sum(x * x for x in z) / (len(z) - len(runs))))
