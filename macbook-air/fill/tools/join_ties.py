# join_ties.py OUT.jsonl.gz ANSWERS.jsonl[.gz] ...: answers of grow3 run with --lists R --ties 1 (R = --max), one line a position
import json, gzip, sys
def turn(t):
    if isinstance(t, list): return (t[0], t[1], t[2], tuple(t[3]) if isinstance(t[3], list) else t[3])
    a = t.get('attack') or {}; g = a.get('target')
    return (t.get('move'), t.get('dash'), a.get('name'), tuple(g) if isinstance(g, list) else g)
n = whole = 0; seen = set()
with gzip.open(sys.argv[1], 'wt', compresslevel=6) as out:
    for f in sys.argv[2:]:
        for l in (gzip.open(f, 'rt') if f.endswith('.gz') else open(f)):
            try: q = json.loads(l)
            except ValueError: continue
            if (q['g'], q['t']) in seen or 'turns' not in q: continue
            lists = [[turn(x) for x in z] for z in q['turns']]
            at = [{x: k for k, x in enumerate(z)} for z in lists]
            answers = {}; ties = None
            for r in q['rows']:
                if 'ties' in r: ties = r; continue
                if 'worth' not in r or r.get('stopped') or r['d'] < 3: continue
                m = [[[at[z].get(turn(x), turn(x)), round(w, 6)] for x, w in r[k]] for z, k in enumerate(('ours', 'theirs'))]
                answers[r['d']] = dict(worth=round(r['worth'], 6), us=m[0], them=m[1])
            if not answers: continue
            if ties and ties['ties'] in answers:
                a = answers[ties['ties']]
                for z, (k, w) in enumerate((('ours', 'ties_us'), ('theirs', 'ties_them'))):
                    if ties[k] is not None:
                        a[w] = 'all' if len(ties[k]) == len(lists[z]) else ties[k]; whole += a[w] == 'all'
            seen.add((q['g'], q['t'])); n += 1
            out.write(json.dumps(dict(game=q['g'], tick=q['t'], us=q['x'], distance=q['dist'], sight=q['sight'], state=q['state'], real=turn(q['real_turn']), turns_us=lists[0], turns_them=lists[1], answers=answers), separators=(',', ':')) + '\n')
print(n, 'positions; sides where every turn is as good:', whole)
