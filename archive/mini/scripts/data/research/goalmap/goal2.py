import json, collections, statistics as S
G = json.load(open("goal.json"))
ch = lambda a, b: max(abs(a[0]-b[0]), abs(a[1]-b[1]))
def sides(kind):
    for g in G:
        for s in (0, 1):
            if g["c"][s] + g["c"][1-s] == kind: yield g, s
pct = lambda a, b: "%2.0f%%" % (100*a/b) if b else " n/a"
print("1. Leader's win rate by whether the trailer reached a health pad within 80 ticks (first 25 hp lead after tick 20)")
for kind, nm in (("UT", "us leading a top bot"), ("TU", "top bot leading us"), ("TT", "top leading top")):
    r = collections.defaultdict(list)
    for g, s in sides(kind):
        T = g["T"]; ev = next((i for i in range(20, len(T)) if abs(T[i][4] - T[i][5]) >= 25), None)
        if ev is None or T[ev][4+s] < T[ev][5-s]: continue
        heal = any(p[1] == 2-s and p[2] == 0 and ev < p[0] <= ev + 80 for p in g["picks"]); up = any(T[ev][9] >> i & 1 for i, p in enumerate(g["pads"]) if p[2] == 0)
        r[("healed" if heal else "no heal, pad was up" if up else "no heal, no pad up")].append(g["win"] == s+1)
    print("  %-22s" % nm, " | ".join("%s: %d games, leader wins %s" % (k, len(v), pct(sum(v), len(v))) for k, v in sorted(r.items())))
print("\n2. First-wave window where only THEY hold the buff: our distance 10-30 ticks in, and what it cost")
for kind, nm in (("UT", "us facing a buffed top bot"), ("TT", "top bot facing a buffed top bot"), ("TU", "top bot facing us buffed")):
    r = collections.defaultdict(lambda: [0, 0.0, 0.0, 0])
    for g, s in sides(kind):
        T = g["T"]
        for i in range(1, min(150, len(T))):
            if T[i][7-s] and not T[i-1][7-s] and not T[i][6+s]:
                W = [x for x in T[i+10:i+31]]
                if len(W) < 21: break
                d = S.mean(ch(x[0:2], x[2:4]) for x in W); j = min(len(T)-1, i+50)
                k = "kept 5+ tiles" if d >= 5 else "3.5 to 5" if d >= 3.5 else "inside 3.5"
                a = r[k]; a[0] += 1; a[1] += T[i][4+s] - T[j][4+s]; a[2] += T[i][5-s] - T[j][5-s]; a[3] += g["win"] == s+1
                break
    print("  %-30s" % nm, " | ".join("%s: %d windows, unbuffed side loses %.0f hp and deals %.0f, wins game %s" % (k, a[0], a[1]/a[0], a[2]/a[0], pct(a[3], a[0])) for k, a in sorted(r.items())))
print("\n3. Result by who took a first-wave power pad alone (the other side got none by tick 45)")
for kind, nm in (("UT", "us vs top"),):
    r = collections.defaultdict(list)
    for g, s in sides(kind):
        a = sum(1 for p in g["picks"] if p[1] == s+1 and p[2] == 1 and p[0] <= 45); b = sum(1 for p in g["picks"] if p[1] == 2-s and p[2] == 1 and p[0] <= 45)
        r[("we got none, they got some" if a == 0 and b > 0 else "one each" if a == 1 and b == 1 else "we got some, they none" if a > 0 and b == 0 else "other")].append(g["win"] == s+1)
    print("  ", " | ".join("%s: %d games, we win %s" % (k, len(v), pct(sum(v), len(v))) for k, v in sorted(r.items())))
print("\n4. How the 25 hp lead was built: share of the lead-building damage dealt while the leader alone held the buff (30 ticks before the event)")
for kind, nm in (("UT", "we take the lead"), ("TU", "top bot takes the lead vs us"), ("TT", "top vs top")):
    c = collections.Counter(); n = 0; st = 0
    for g, s in sides(kind):
        T = g["T"]; ev = next((i for i in range(20, len(T)) if abs(T[i][4] - T[i][5]) >= 25), None)
        if ev is None or T[ev][4+s] < T[ev][5-s]: continue
        n += 1; W = T[max(0, ev-30):ev+1]
        lb = S.mean(x[6+s] for x in W); tb = S.mean(x[7-s] for x in W); c["leader buffed"] += lb; c["trailer buffed"] += tb; st += any(x[11-s] for x in W)
    print("  %-30s %d events | leader held the buff %s of the 30 ticks before, trailer %s | trailer was stunned at some point in them: %s" % (nm, n, pct(c["leader buffed"], n), pct(c["trailer buffed"], n), pct(st, n)))
