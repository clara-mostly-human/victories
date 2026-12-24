# dashshots.py REPLAYDIR [SNIPELOG]: dash+ranged turns a game by bot name (from replay headers),
# and with the arena's ARENA_SNIPELOG stderr, dash-shot hits and hp a game by name.
import json, sys, glob, collections
turns = collections.Counter(); games = 0
for f in glob.glob(sys.argv[1] + '/*.jsonl'):
    names = None
    for line in open(f):
        r = json.loads(line)
        if r['type'] == 'header': names = [b['name'] for b in r['bots']]; games += 1
        elif r['type'] == 'tick':
            for k, t in r['turns'].items():
                if t.get('dash') and isinstance(t.get('attack'), dict) and t['attack'].get('name') == 'ranged':
                    turns[names[int(k) - 1]] += 1
print(f"{games} games; dash+ranged turns a game: " + ", ".join(f"{n} {turns[n]/games:.2f}" for n in sorted(turns)))
if len(sys.argv) > 2:
    hits = collections.Counter(); hp = collections.Counter()
    for line in open(sys.argv[2]):
        p = line.split()
        if p[:1] == ['snipe']: hits[p[6]] += 1; hp[p[6]] += int(p[8])
    print("dash-shot hits a game: " + ", ".join(f"{n} {hits[n]/games:.2f} ({hp[n]/games:.1f} hp)" for n in sorted(hits)))
