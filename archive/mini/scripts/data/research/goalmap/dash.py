import json, collections
C = json.load(open("combo.json")); G = json.load(open("goal.json"))
assert len(C) == len(G) and all(a["n"] == b["n"] and a["end"] == b["end"] for a, b in zip(C, G))
ch = lambda a, b: max(abs(a[0]-b[0]), abs(a[1]-b[1]))
pct = lambda a, b: "%2.0f%%" % (100*a/b) if b else " n/a"
for kind, nm in (("UT", "us (vs top)"), ("TU", "top bots (vs us)"), ("TT", "top bot (vs top)")):
    n = 0; ticks = 0; c = collections.Counter()
    for cg, gg in zip(C, G):
        for s in (0, 1):
            if cg["c"][s] + cg["c"][1-s] != kind: continue
            n += 1; ticks += cg["end"]; T = gg["T"]; me = s+1
            for e in cg["ev2"]:
                if e[1] != "dash" or e[2] != me: continue
                t = e[0]
                if t < 1 or t >= len(T): continue
                c["dash"] += 1; d0 = ch(T[t-1][0:2], T[t-1][2:4]); d1 = ch(T[t][0:2], T[t][2:4])
                hit = any(h[1] == 3-me and h[3] in ("repulsor", "slam") and t <= h[0] <= t+1 for h in cg["hits"]); slam = any(h[1] == 3-me and h[3] == "slam" and t <= h[0] <= t+1 for h in cg["hits"])
                c["rep"] += hit; c["slam"] += slam
                if not hit:
                    c["toward"] += d1 < d0; c["away"] += d1 > d0; c["side"] += d1 == d0
                    c["far"] += d0 > 6
                    # was I hit in the 3 ticks after (failed dodge) ; pickup within 2 ticks
                    c["pad"] += any(p[1] == me and t <= p[0] <= t+2 for p in gg["picks"])
                c["t<72"] += t < 72
    print("%-18s %.1f dashes per game (%.2f per 100 ticks) | followed at once by a repulsor hit: %s, by a slam: %s | other dashes: toward the opponent %s, away %s, sideways %s of all dashes | onto a pad: %s" % (nm, c["dash"]/n, 100*c["dash"]/ticks, pct(c["rep"], c["dash"]), pct(c["slam"], c["dash"]), pct(c["toward"], c["dash"]), pct(c["away"], c["dash"]), pct(c["side"], c["dash"]), pct(c["pad"], c["dash"])))
