# Usage: sqlite3 -readonly data/fleet.db -header -csv "select m.match_id,bot,version,release,opponent,opponent_version,map,seat,playbook,e.name exp,arm,started_ms,ended_ms,result,reason,final_tick,rating_change,opponent_rating,rating_before,rating_after,charge_p50_ms,lost_turns,source,remote from matches m left join experiments e on e.id=m.experiment_id order by started_ms" > /some/dir/matches.csv ; python3 stopping_rules.py /some/dir/
import csv, math, collections, random
import sys; S = sys.argv[1].rstrip('/') + '/'
rows = []
for r in csv.DictReader(open(S + 'matches.csv')):
    if r['result'] not in ('win', 'loss', 'draw'):
        continue
    r['s'] = {'win': 1.0, 'loss': 0.0, 'draw': 0.5}[r['result']]
    r['t'] = int(r['started_ms'] or 0)
    r['orat'] = float(r['opponent_rating']) if r['opponent_rating'] else None
    r['lost'] = int(r['lost_turns']) if r['lost_turns'] else 0
    rows.append(r)
rows.sort(key=lambda r: r['t'])
def pct(xs): return 100.0 * sum(xs) / len(xs) if xs else float('nan')
arms = collections.OrderedDict()
for r in rows:
    if r['exp'] in ('tempo-on-off', 'round-2') and r['arm']:
        arms.setdefault((r['exp'], r['arm']), []).append(r)
print('games with 5+ turns lost to the connection, inside arms: %d of %d' % (sum(r['lost'] >= 5 for g in arms.values() for r in g), sum(len(g) for g in arms.values())))

T, R = 'tempo-on-off', 'round-2'
base = {(T, a): (T, 'control') for a in ('no-tempo', 'proactive', 'looser-shots', 'plan-8', 'calibrated-shots', 'frost-timing', 'frost-escape', 'frost-and-shots', 'pad-race')}
base.update({(R, a): (R, 'control') for a in ('frost-escape', 'no-tempo', 'plan-8', 'move-prior', 'learned', 'pad-fight', 'tree')})
base.update({(R, 'tree-fog'): (R, 'tree-dash-burst'), (R, 'tree-pads'): (R, 'tree-dash-burst')})
base.update({(R, a): (R, 'tree-pads') for a in ('tree-pads20', 'tree-pads-lead', 'tree-pads-even40', 'tree-row8', 'tree-net', 'tree-net-mix', 'tree-buffwin')})
base.update({(R, a): (R, 'tree-buffwin') for a in ('tree-long', 'tree-teach', 'tree-teach11', 'tree-toppri')})

D1 = 0.08   # H1 minus H0 in win fraction: -4 points against +4 points
BOUND = math.log(0.9 / 0.1)

def state(a, b):
    na, nb = len(a), len(b)
    if na == 0 or nb == 0: return None
    pa, pb = sum(a) / na, sum(b) / nb
    pp = (sum(a) + sum(b)) / (na + nb)
    se2 = max(pp * (1 - pp), 0.05) * (1 / na + 1 / nb)
    d = pa - pb
    return d, math.sqrt(se2), D1 * d / se2

def strat(ag, bg):
    # gap within the same opponents, weighted by the arm's games (direct standardisation)
    A = collections.defaultdict(list); B = collections.defaultdict(list)
    for r in ag: A[r['opponent']].append(r['s'])
    for r in bg: B[r['opponent']].append(r['s'])
    n = d = 0.0
    for o, h in A.items():
        if o in B:
            n += len(h); d += len(h) * (sum(h) / len(h) - sum(B[o]) / len(B[o]))
    return (d / n, n) if n else (float('nan'), 0)

print()
print('== F1. each arm against its baseline arm over the same hours: the gap at game 50, at game 100 and at the end ==')
print('%-24s %-16s | at 50: gap  z | at 100: gap  z | end: n_arm n_base gap  z  same-opp gap | lead-by-13 rule would stop at' % ('arm', 'baseline'))
res = []
for k, g in arms.items():
    if k not in base or len(g) < 60: continue
    bgall = arms[base[k]]
    t0 = g[0]['t']
    out = {}
    stop = None
    for n in range(1, len(g) + 1):
        tn = int(g[n - 1]['ended_ms'] or g[n - 1]['t'])
        bg = [r for r in bgall if t0 <= r['t'] <= tn]
        st = state([r['s'] for r in g[:n]], [r['s'] for r in bg])
        if st is None: continue
        if n in (50, 100) or n == len(g) or (n == 200):
            out[n] = (st, len(bg), strat(g[:n], bg))
        if stop is None and n >= 30 and abs(st[2]) >= BOUND:
            stop = (n, 'ahead' if st[2] > 0 else 'behind', 100 * st[0])
    end = out[200] if 200 in out else out[len(g)]
    nend = 200 if 200 in out else len(g)
    def gz(n):
        if n not in out or out[n][1] < 15: return '     -     -'
        return '%+6.1f %+5.1f' % (100 * out[n][0][0], out[n][0][0] / out[n][0][1])
    print('%-24s %-16s | %s | %s | %4d %4d %+6.1f %+5.1f   %+6.1f | %s' % (k[1], base[k][1], gz(50), gz(100), nend, end[1], 100 * end[0][0], end[0][0] / end[0][1], 100 * end[2][0], ('game %d, %s (%+.0f)' % stop) if stop else 'no decision yet'))
    if 50 in out and out[50][1] >= 15 and end[1] >= 40 and nend >= 100:
        res.append((k, 100 * out[50][0][0], 100 * out[100][0][0] if 100 in out else None, 100 * end[0][0], stop))
def corr(a, b):
    ma, mb = sum(a) / len(a), sum(b) / len(b)
    sa = math.sqrt(sum((x - ma) ** 2 for x in a)); sb = math.sqrt(sum((x - mb) ** 2 for x in b))
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / (sa * sb)
print('arms with 100+ games and a concurrent baseline: %d' % len(res))
print('gap at 50 vs gap at end: correlation %.2f; same sign in %d of %d; RMS move %.1f points; max %.1f' % (corr([x[1] for x in res], [x[3] for x in res]), sum((x[1] > 0) == (x[3] > 0) for x in res), len(res), math.sqrt(sum((x[1] - x[3]) ** 2 for x in res) / len(res)), max(abs(x[1] - x[3]) for x in res)))
r2 = [x for x in res if x[2] is not None]
print('gap at 100 vs gap at end: correlation %.2f; same sign in %d of %d; RMS move %.1f' % (corr([x[2] for x in r2], [x[3] for x in r2]), sum((x[2] > 0) == (x[3] > 0) for x in r2), len(r2), math.sqrt(sum((x[2] - x[3]) ** 2 for x in r2) / len(r2))))

# 2400+ at 50 vs end
print()
print('== F2. win%% against 2400+ at game 50 against the end (arms with 140+ games) ==')
mv = []
for k, g in arms.items():
    if len(g) < 140: continue
    e = g[:200]
    a = [r['s'] for r in g[:50] if r['orat'] and r['orat'] >= 2400]; b = [r['s'] for r in e if r['orat'] and r['orat'] >= 2400]
    mv.append((pct(a), pct(b), len(a), len(b)))
print('games against 2400+ inside the first 50: median %d (range %d to %d); inside 200: median %d' % (sorted(m[2] for m in mv)[len(mv) // 2], min(m[2] for m in mv), max(m[2] for m in mv), sorted(m[3] for m in mv)[len(mv) // 2]))
print('move from 50 to end: RMS %.1f points, max %.1f; correlation %.2f' % (math.sqrt(sum((m[0] - m[1]) ** 2 for m in mv) / len(mv)), max(abs(m[0] - m[1]) for m in mv), corr([m[0] for m in mv], [m[1] for m in mv])))
print('coin-flip sd of a 2400+ win%% (p=0.35): on 15 games %.1f, on 60 games %.1f' % (100 * math.sqrt(.35 * .65 / 15), 100 * math.sqrt(.35 * .65 / 60)))

# simulation
print()
print('== F3. simulated stopping rules. baseline wins 62.5%; challenger is baseline + delta; both play at the same pace ==')
random.seed(7)
P0 = 0.625
def sim(delta, rule, trials=4000):
    keep = 0; games = 0; by = collections.Counter()
    for _ in range(trials):
        wa = wb = 0; n = 0; dec = None
        while True:
            n += 1
            wa += random.random() < P0 + delta
            wb += random.random() < P0
            dec = rule(n, wa, wb)
            if dec is not None: break
        keep += dec; games += n
        for c in (50, 100, 200):
            by[c] += n <= c
    return 100 * keep / trials, games / trials, {c: 100 * by[c] / trials for c in by}
def fixed(N): return lambda n, wa, wb: (wa > wb or (wa == wb and random.random() < .5)) if n >= N else None
def lead(L, cap, nmin=30):
    def f(n, wa, wb):
        if n >= nmin and abs(wa - wb) >= L: return wa > wb
        if n >= cap: return wa > wb or (wa == wb and random.random() < .5)
        return None
    return f
def lead_strict(L, cap, nmin=30):
    # at the cap, with no decision, the baseline stays
    def f(n, wa, wb):
        if n >= nmin and abs(wa - wb) >= L: return wa > wb
        if n >= cap: return False
        return None
    return f
def autopilot_now(n, wa, wb):
    # today's rule: 3 se behind after 30, 2 se behind after 100, else read at 200
    pp = (wa + wb) / (2 * n); se = math.sqrt(max(pp * (1 - pp), .05) * 2 / n); z = (wa - wb) / n / se
    if n >= 30 and z <= -3: return False
    if n >= 100 and z <= -2: return False
    if n >= 200: return wa > wb
    return None
rules = [('stop at 50, keep if ahead', fixed(50)), ('stop at 100, keep if ahead', fixed(100)), ('stop at 200, keep if ahead', fixed(200)), ('today: 3se@30, 2se@100, read at 200', autopilot_now), ('first to lead by 13 wins, cap 400', lead(13, 400)), ('first to lead by 10 wins, cap 300', lead(10, 300)), ('lead by 13, cap 400, undecided = keep baseline', lead_strict(13, 400))]
deltas = (-0.15, -0.10, -0.05, 0.0, 0.05, 0.10)
print('%-48s | chance the challenger is kept, by true gap %s' % ('rule', '  '.join('%+3.0f' % (100 * d) for d in deltas)))
tab = {}
for name, rule in rules:
    tab[name] = [sim(d, rule) for d in deltas]
    print('%-48s | %s' % (name, '   '.join('%3.0f%%' % t[0] for t in tab[name])))
print()
print('%-48s | average games per arm until the decision, by true gap' % 'rule')
for name, rule in rules:
    print('%-48s | %s' % (name, '   '.join('%4.0f' % t[1] for t in tab[name])))
print()
print('%-48s | decided by game 50 / 100 / 200, by true gap' % 'rule')
for name in ('first to lead by 13 wins, cap 400', 'first to lead by 10 wins, cap 300'):
    print('%-48s | %s' % (name, '   '.join('%2.0f/%2.0f/%2.0f' % (t[2][50], t[2][100], t[2][200]) for t in tab[name])))
