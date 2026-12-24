"""whole-sum.py FILE..: means of arm.sh's whole searches: way and hand-over (0 as it was, 12 ahead); each way against the first one of the same run"""
import re, statistics as st, sys
d = {}; run = -1; h = None
for f in sys.argv[1:]:
    for l in open(f):
        m = re.match(r"== (\d+) (\S+) load { (\S+)", l)
        if m: run += 1; h = int(m[1]); print("run", run, "ahead", h, m[2], "load", m[3]); continue
        if "panicked" in l: print("run", run, "broke off")
        m = re.match(r"(\S+), (\S+), \d+ moves.*?: (\d+) new lines a move on top of (\d+) .*?; (\d+) batches of (\d+) positions, .*?, ([\d.]+) walks a line, the core waits (\d+)%; over time by (\S+) ms on average, (\S+) at most", l)
        if m: way = m[2]; n = [float(m[i]) for i in (3, 5, 6, 7, 8, 10)]
        m = re.match(r"  (\S+): (\d+) cycles of the core .*?, (\d+) instructions with it; (\d+) cycles to hand a batch over, (\S+)% of the first; the worst move (\d+) new lines and (\S+) ms", l)
        if m: d[(run, h, m[1], way)] = [float(m[2]), float(m[4]), float(m[5]), float(m[6]), float(m[7])] + n
maps = list(dict.fromkeys(k[2] for k in d)); ways = list(dict.fromkeys(k[3] for k in d))
def pm(x): return f"{100 * st.mean(x):+.1f}%" + (f" +- {196 * st.stdev(x) / len(x) ** .5:.1f}" if len(x) > 1 else "") + f" ({len(x)})"
for h in sorted({k[1] for k in d}):
    print(f"--- ahead {h}")
    for w in ways:
        for m in maps:
            x = [v for k, v in d.items() if k[1:] == (h, m, w)]
            if x:
                a = [st.mean(q[i] for q in x) for i in range(11)]
                print(f"{w:22} {m:10} {len(x)} runs: {a[0]:.0f} cycles a new line; hand-over {a[1]:.0f} ({a[2]:.1f}%); {a[5]:.0f} new lines a move, the worst move {min(q[3] for q in x):.0f} lines, at most {max(q[4] for q in x):.1f} ms over; {a[6]:.0f} batches of {a[7]:.0f}, {a[8]:.2f} walks, waits {a[9]:.0f}%")
    for w in ways[1:]:
        p = [(v, d[(k[0], h, k[2], ways[0])]) for k, v in d.items() if k[1] == h and k[3] == w and (k[0], h, k[2], ways[0]) in d]
        if p: print(f"{w} against {ways[0]}: cycles a new line {pm([a[0] / b[0] - 1 for a, b in p])}, new lines a move {pm([a[5] / b[5] - 1 for a, b in p])}")
for w in ways:
    a, b = ([st.mean([v[0] for k, v in d.items() if k[1:] == (h, m, w)] or [float('nan')]) for m in maps] for h in (0, 12))
    print(f"{w}: ahead 12 against 0, by map: " + ", ".join(f"{m} {100 * (y / x - 1):+.1f}%" for m, x, y in zip(maps, a, b)))
