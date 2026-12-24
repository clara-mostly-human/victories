import json, collections, statistics as S
G = json.load(open("combo.json"))
def sides(kind):
    for g in G:
        for s in (0, 1):
            if g["c"][s] + g["c"][1-s] == kind: yield g, s
pct = lambda a, b: "%2.0f%%" % (100*a/b) if b else " n/a"
print("where slams come from: distance between the two bots one tick before the slam, and whether the attacker dashed")
for kind, nm in (("UT", "slams on us by top bots"), ("TU", "slams on top bots by us"), ("TT", "top on top")):
    d = collections.Counter(); n = 0; dash = 0; buff = 0; hpv = []; tk = []
    for g, s in sides(kind):
        me = s+1
        for h in g["hits"]:
            if h[1] == me and h[3] == "slam":
                n += 1; d[min(h[5], 6)] += 1; buff += h[6]; tk.append(h[0])
                dash += any(e[1] == "dash" and e[2] == 3-me and h[0]-2 <= e[0] <= h[0] for e in g["ev2"])
    print("  %-26s %4d slams | distance before: %s | attacker dashed in the 2 ticks before: %s | attacker had the power buff: %s | by tick: <72 %s, 72-200 %s, 200+ %s" % (nm, n, " ".join("%d:%s" % (k, pct(d[k], n)) for k in sorted(d)), pct(dash, n), pct(buff, n), pct(sum(t < 72 for t in tk), n), pct(sum(72 <= t < 200 for t in tk), n), pct(sum(t >= 200 for t in tk), n)))
