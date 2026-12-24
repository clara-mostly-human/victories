"""pairs.py PRICED.jsonl A B: A's loss less B's, on the same positions (A and B as net:lines)"""
import json, sys, collections
a, b = [(q.split(":")[0], int(q.split(":")[1])) for q in sys.argv[2:4]]
for sight in (None, True, False):
    by = collections.defaultdict(list)
    for l in open(sys.argv[1]):
        d = json.loads(l)
        for r in d["rows"]:
            if "nets" in r and (sight is None or r["sight"] == sight):
                q = {(n["net"], n["lines"]): n["top_loss"] for n in r["nets"]}
                if q.get(a) is not None and q.get(b) is not None: by[d["g"]].append(q[a] - q[b])
    x = [v for g in by.values() for v in g]
    if x:
        m = sum(x) / len(x); e = 1.96 * sum((sum(g) - m * len(g)) ** 2 for g in by.values()) ** 0.5 / len(x)
        print(f"{sys.argv[2]} less {sys.argv[3]}, {'all' if sight is None else 'in sight' if sight else 'out of sight'}: {m:+.2f} +- {e:.2f} hp a use ({len(x)} positions, more in {sum(v > .25 for v in x)}, less in {sum(v < -.25 for v in x)})")
