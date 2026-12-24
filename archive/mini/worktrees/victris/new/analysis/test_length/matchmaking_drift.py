# Usage: sqlite3 -readonly data/fleet.db -header -csv "select m.match_id,bot,version,release,opponent,opponent_version,map,seat,playbook,e.name exp,arm,started_ms,ended_ms,result,reason,final_tick,rating_change,opponent_rating,rating_before,rating_after,charge_p50_ms,lost_turns,source,remote from matches m left join experiments e on e.id=m.experiment_id order by started_ms" > /some/dir/matches.csv ; python3 matchmaking_drift.py /some/dir/
import csv, math, collections, datetime
import sys; S = sys.argv[1].rstrip('/') + '/'
rows = []
for r in csv.DictReader(open(S + 'matches.csv')):
    if r['result'] not in ('win', 'loss', 'draw'):
        continue
    r['s'] = {'win': 1.0, 'loss': 0.0, 'draw': 0.5}[r['result']]
    r['t'] = int(r['started_ms'] or 0)
    for a, b in (('orat', 'opponent_rating'), ('rb', 'rating_before'), ('ra', 'rating_after'), ('rc', 'rating_change')):
        r[a] = float(r[b]) if r[b] else None
    rows.append(r)
rows.sort(key=lambda r: r['t'])
def pct(xs): return 100.0 * sum(xs) / len(xs) if xs else float('nan')
def mean(xs):
    xs = [x for x in xs if x is not None]
    return sum(xs) / len(xs) if xs else float('nan')
def med(xs):
    xs = sorted(x for x in xs if x is not None)
    return xs[len(xs) // 2] if xs else float('nan')

labels = collections.OrderedDict()
for r in rows:
    labels.setdefault((r['bot'], r['version']), []).append(r)

print('== D1. a new label, by game number: rating, size of rating steps, opponents met, win% ==')
bins = [(0, 5), (5, 10), (10, 25), (25, 50), (50, 100), (100, 200), (200, 400), (400, 2000)]
for k in (('field-marshal', 'v7'), ('field-marshal', 'v8'), ('field-marshal', 'v10'), ('foot-soldier', 'v19'), ('foot-soldier', 'v28'), ('shock-trooper', 'v7'), ('spy-master', 'v7'), ('quarter-master', 'v7')):
    g = labels[k]
    print('%s %s  (%d games)' % (k[0], k[1], len(g)))
    print('   games      rating(ladder) rating(match) |step|med  opp mean  opp median  2400+ share  <2000 share   win%')
    for a, b in bins:
        h = g[a:b]
        if not h: continue
        o = [r['orat'] for r in h if r['orat']]
        print('   %4d-%-4d  %8.0f %12.0f %9.0f %10.0f %10.0f %10.0f%% %10.0f%% %8.1f  (n=%d)' % (a + 1, min(b, len(g)), mean([r['ra'] for r in h]), mean([r['rb'] for r in h]), med([abs(r['rc']) for r in h if r['rc'] is not None]), mean(o), med(o), pct([x >= 2400 for x in o]), pct([x < 2000 for x in o]), pct([r['s'] for r in h]), len(h)))

print()
print('== D2. first 50 games of every label with 80+ games: opponents and win% against the rest ==')
print('%-22s %5s | first 50: opp mean, 2400+ share, win%% | later: opp mean, 2400+ share, win%%' % ('label', 'n'))
for k, g in labels.items():
    if len(g) < 80: continue
    a, b = g[:50], g[50:]
    oa = [r['orat'] for r in a if r['orat']]; ob = [r['orat'] for r in b if r['orat']]
    print('%-22s %5d | %6.0f %5.0f%% %6.1f | %6.0f %5.0f%% %6.1f' % (k[0] + ' ' + k[1], len(g), mean(oa), pct([x >= 2400 for x in oa]), pct([r['s'] for r in a]), mean(ob), pct([x >= 2400 for x in ob]), pct([r['s'] for r in b])))

print()
print('== D3. does the ladder pair by rating? same hours, bots at different ratings (last 15 h, since 2026-11-18 23:00Z) ==')
t0 = datetime.datetime(2026, 11, 18, 23, 0, tzinfo=datetime.timezone.utc).timestamp() * 1000
for bot in ('field-marshal', 'foot-soldier', 'shock-trooper', 'spy-master', 'quarter-master'):
    h = [r for r in rows if r['bot'] == bot and r['t'] >= t0 and r['orat']]
    o = [r['orat'] for r in h]
    bands = [pct([lo <= x < hi for x in o]) for lo, hi in ((0, 2000), (2000, 2200), (2200, 2400), (2400, 2500), (2500, 9999))]
    print('%-15s own rating %.0f  n=%4d  opp mean %.0f  share <2000 %2.0f%%  2000-2199 %2.0f%%  2200-2399 %2.0f%%  2400-2499 %2.0f%%  2500+ %2.0f%%   win%% %.1f' % (bot, mean([r['ra'] for r in h]), len(h), mean(o), *bands, pct([r['s'] for r in h])))

print()
print('== D4. opponent pool by time of day (all five bots), 3-hour blocks UTC ==')
blk = collections.OrderedDict()
for r in rows:
    if r['t'] < datetime.datetime(2026, 11, 18, 3, 0, tzinfo=datetime.timezone.utc).timestamp() * 1000 or not r['orat']: continue
    d = datetime.datetime.fromtimestamp(r['t'] / 1000, datetime.timezone.utc)
    blk.setdefault(d.strftime('%m-%d ') + '%02d-%02d' % (d.hour // 3 * 3, d.hour // 3 * 3 + 3), []).append(r)
for k, h in blk.items():
    o = [r['orat'] for r in h]
    print('%s  n=%4d  opp mean %.0f  2400+ %4.0f%%  2500+ %4.0f%%  <2000 %4.0f%%  distinct opponents %3d' % (k, len(h), mean(o), pct([x >= 2400 for x in o]), pct([x >= 2500 for x in o]), pct([x < 2000 for x in o]), len(set(r['opponent'] for r in h))))

print()
print('== E. where the information is: baseline arms (tree-pads + tree-buffwin), win% by opponent band ==')
base = [r for r in rows if r['arm'] in ('tree-pads', 'tree-buffwin') and r['orat']]
tot = len(base); p = sum(r['s'] for r in base) / tot
within = 0
for lo, hi in ((0, 1800), (1800, 2000), (2000, 2200), (2200, 2300), (2300, 2400), (2400, 2500), (2500, 2600), (2600, 9999)):
    h = [r['s'] for r in base if lo <= r['orat'] < hi]
    if not h: continue
    pk = sum(h) / len(h)
    print('  opp %4d-%4d: %4d games (%4.1f%% of games)  win %5.1f%%' % (lo, hi, len(h), 100 * len(h) / tot, 100 * pk))
byopp = collections.defaultdict(list)
for r in base: byopp[r['opponent']].append(r['s'])
within = sum(len(h) / tot * (sum(h) / len(h)) * (1 - sum(h) / len(h)) for h in byopp.values())
print('  overall %.1f%%; coin-flip variance p(1-p) = %.3f; variance left once the opponent is known = %.3f (ratio %.2f)' % (100 * p, p * (1 - p), within, within / (p * (1 - p))))
print('  -> sd of a 50-game win%% : plain %.1f, with a fixed opponent mix %.1f' % (100 * math.sqrt(p * (1 - p) / 50), 100 * math.sqrt(within / 50)))
print('  opponents: %d; games against opponents we beat 90%%+ or lose to 90%%+: %.0f%%' % (len(byopp), 100 * sum(len(h) for h in byopp.values() if len(h) >= 5 and (sum(h) / len(h) >= .9 or sum(h) / len(h) <= .1)) / tot))
print('  per opponent (10+ games):')
for o, h in sorted(byopp.items(), key=lambda kv: -len(kv[1])):
    if len(h) >= 10:
        orat = mean([r['orat'] for r in base if r['opponent'] == o])
        print('     %-26s rating %4.0f  games %3d  win %5.1f%%' % (o, orat, len(h), pct(h)))
