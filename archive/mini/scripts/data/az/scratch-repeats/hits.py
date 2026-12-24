# how often a later game's situations were seen in earlier games (games are in time order in ticks.csv)
import csv, collections, sys
rows = list(csv.DictReader(open(sys.argv[1])))
games = list(dict.fromkeys(r['g'] for r in rows))
cut = set(games[:int(len(games) * 0.8)])
print(f"{len(games)} games, {len(rows)} in-sight ticks; store = first 80% of games ({len(cut)}), test = last 20%")
def grp(r):
    o = r['opp']
    return 'songbird' if o == 'songbirdx_com' else 'sb_easy' if o == 'sonbirdx_com_easy' else 'cozy' if o.startswith('cozy') else 'other'
for k in ('k1', 'k2', 'k3'):
    store = collections.Counter(r[k] for r in rows if r['g'] in cut)
    test = [r for r in rows if r['g'] not in cut]
    allc = collections.Counter(r[k] for r in rows)
    tot = len(rows); top = sorted(allc.values(), reverse=True); acc = 0; cover = {}
    for i, c in enumerate(top):
        acc += c
        for q in (0.5, 0.8, 0.9):
            if q not in cover and acc >= q * tot: cover[q] = i + 1
    hit = lambda R: 100 * sum(r[k] in store for r in R) / max(1, len(R))
    hit5 = lambda R: 100 * sum(store.get(r[k], 0) >= 5 for r in R) / max(1, len(R))
    print(f"\n{k}: {len(allc):,} distinct situations; half the ticks are in the top {cover[0.5]:,}, 80% in {cover[0.8]:,}, 90% in {cover[0.9]:,}")
    print(f"  test ticks found in the store: {hit(test):.1f}% (seen 5+ times: {hit5(test):.1f}%)")
    for m in ('arena-21', 'columns-21', 'pillars-21'):
        T = [r for r in test if r['map'] == m]
        print(f"    {m}: {hit(T):.1f}% ({len(T):,} ticks)")
    for gname in ('songbird', 'sb_easy', 'cozy', 'other'):
        T = [r for r in test if grp(r) == gname]
        print(f"    v {gname}: {hit(T):.1f}% ({len(T):,} ticks)")
    for lo, hi in ((1, 2), (3, 4), (5, 7)):
        T = [r for r in test if lo <= int(r['dist']) <= hi]
        print(f"    distance {lo}-{hi}: {hit(T):.1f}% ({len(T):,} ticks)")
