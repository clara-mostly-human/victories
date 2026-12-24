"""matchsum.py FILE.jsonl...: a match's games so far, over one or many files: won, drawn, lost for A, its score and the 95% margin
(from finished pairs: each start played twice, seats swapped)"""
import json, sys
g = {}
for f in sys.argv[1:]:
    for l in open(f):
        try: d = json.loads(l)
        except ValueError: continue
        g[d["id"]] = d
r = [d["a"] for d in g.values()]; p = [(g[k]["a"] + g[k + 1]["a"] + 2) / 4 for k in g if k % 2 == 0 and k + 1 in g]
m = sum(p) / max(len(p), 1); s = (sum((x - m) ** 2 for x in p) / max(len(p) - 1, 1) / max(len(p), 1)) ** 0.5
print(f"{len(r)} games: A won {sum(x > 0 for x in r)}, drew {sum(x == 0 for x in r)}, lost {sum(x < 0 for x in r)}; {len(p)} pairs: {100 * m:.1f}% +- {196 * s:.1f}; {sum(d['secs'] for d in g.values()) / max(len(g), 1):.0f} s and {sum(d['ticks'] for d in g.values()) / max(len(g), 1):.0f} ticks a game")
