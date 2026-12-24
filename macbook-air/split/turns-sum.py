"""turns-sum.py FILE..: means of turns.py's rounds, each version against {base} in the same round"""
import re, statistics as st, sys
d = {}
for f in sys.argv[1:]:
    for l in open(f):
        m = re.match(r"(v\w+) (\S+) (\d+) steps (\S+) walks (\S+) cycles (\d+) instructions (\d+) tree (\w+)", l)
        if m:
            s = float(m[4]); d.setdefault((m[2], m[1]), {})[(f, int(m[3]))] = (int(m[6]) / s, int(m[7]) / s, s, float(m[5]), int(m[6]), int(m[7]))
        elif l.startswith("--") or "load" in l: print(l.strip())
def pm(x): return f"{100 * st.mean(x):+.1f}% +- {196 * st.stdev(x) / len(x) ** .5:.1f}"
maps = list(dict.fromkeys(k[0] for k in d)); vs = list(dict.fromkeys(k[1] for k in sorted(d, key=lambda k: (len(k[1]), k[1])))); base = vs[0]
allof = {v: ([], []) for v in vs}
for m in maps:
    for v in vs:
        x, z = d[(m, v)], d[(m, base)]
        step = [x[r][0] / z[r][0] - 1 for r in x if r in z]; line = [x[r][4] / z[r][4] - 1 for r in x if r in z]
        allof[v][0].extend(step); allof[v][1].extend(line)
        a = [st.mean(q[i] for q in x.values()) for i in range(6)]
        print(f"{m:10} {v} {len(x)} rounds: {a[0]:.0f} cycles a step, {a[1]:.0f} instructions a step, {a[2]:.2f} steps, {a[3]:.2f} walks, {a[4]:.0f} cycles a line" + ("" if v == base else f"; against {base}: {pm(step)} a step, {pm(line)} a line"))
for v in vs[1:]: print(f"all maps {v}: {pm(allof[v][0])} cycles a step, {pm(allof[v][1])} a line ({len(allof[v][0])} pairs)")
