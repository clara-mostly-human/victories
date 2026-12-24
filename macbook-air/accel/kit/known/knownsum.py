"""knownsum.py FILE...: how often the search plays a turn the solver calls as good as the best (netbench known, OUT=FILE), against the
first network named in the file, paired by side; first choice: good, not good, not on the solver's list"""
import json, sys, collections
r = collections.OrderedDict()
for f in sys.argv[1:]:
    for l in open(f):
        try: d = json.loads(l)
        except ValueError: continue
        r[d["side"], d["lines"], d["net"]] = d
nets = list(collections.OrderedDict.fromkeys(k[2] for k in r)); lines = sorted({k[1] for k in r})
base = sys.argv and next((n for n in nets if "start" in n), nets[0])
def ms(v):
    m = sum(v) / max(len(v), 1); return m, 1.96 * (sum((x - m) ** 2 for x in v) / max(len(v) - 1, 1) / max(len(v), 1)) ** 0.5
for sight in (True, False, None):
    print({True: "in sight", False: "out of sight", None: "all"}[sight])
    for l in lines:
        sides = [k[0] for k in r if k[1] == l and k[2] == base and (sight is None or r[k]["sight"] == sight)]
        for n in nets:
            q = [(r[s, l, n], r[s, l, base]) for s in sides if (s, l, n) in r]
            if not q: continue
            c = collections.Counter(a["first"] for a, b in q); g = ms([a["good"] for a, b in q]); d = ms([a["good"] - b["good"] for a, b in q]); t = ms([(a["first"] == 0) - (b["first"] == 0) for a, b in q])
            print(f"  {l:>7} lines {n:24} {len(q)} sides: {100 * g[0]:.1f}% of lines on good turns, less {base} {100 * d[0]:+.1f} +- {100 * d[1]:.1f}; first choice good {c[1]}, not good {c[0]}, not listed {c[-1]}; not good less {base} {100 * t[0]:+.1f} +- {100 * t[1]:.1f}% of sides")
