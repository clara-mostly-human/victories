"""matchdiff.py A.jsonl B.jsonl: two networks' scores against the same opponent on the starts both have played, paired by start"""
import json, sys
def read(f):
    g = {}
    for l in open(f):
        try: d = json.loads(l)
        except ValueError: continue
        g[d["id"]] = d["a"]
    return {k // 2: (g[k] + g[k + 1] + 2) / 4 for k in g if k % 2 == 0 and k + 1 in g}
a, b = map(read, sys.argv[1:3]); v = [a[k] - b[k] for k in a if k in b]; n = len(v); m = sum(v) / n; s = (sum((x - m) ** 2 for x in v) / (n - 1) / n) ** 0.5
print(f"{n} starts both played: {100 * sum(a[k] for k in a if k in b) / n:.1f}% and {100 * sum(b[k] for k in a if k in b) / n:.1f}%, difference {100 * m:+.1f} +- {196 * s:.1f}")
