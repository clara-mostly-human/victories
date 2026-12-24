import json, collections, statistics as S
G = json.load(open("combo.json"))
def sides(kind):
    for g in G:
        for s in (0, 1):
            if g["c"][s] + g["c"][1-s] == kind: yield g, s
pct = lambda a, b: "%2.0f%%" % (100*a/b) if b else " n/a"
print("damage RECEIVED by the named side, per game")
for kind, nm in (("UT", "us (from top bots)"), ("TU", "top bots (from us)"), ("TT", "top bot (from top bot)")):
    n = 0; k = collections.Counter(); stn = 0; combo = 0; tot = 0; stuns = 0; ticks = 0; cd = []; killstun = 0; kills = 0; kcombo = 0; ktot = 0; bykind_n = collections.Counter(); far = 0; slam_b = 0; slams = 0; early = 0
    for g, s in sides(kind):
        n += 1; ticks += g["end"]; me = s + 1
        st = [e[0] for e in g["ev2"] if e[1] == "stunned" and e[2] == me]; stuns += len(st); early += sum(1 for t in st if t <= 72)
        for t in st: cd.append(sum(h[2] for h in g["hits"] if h[1] == me and t <= h[0] <= t + 5))
        for h in g["hits"]:
            if h[1] != me: continue
            tot += h[2]; k[h[3]] += h[2]; bykind_n[h[3]] += 1; stn += h[2] * h[4]
            if any(t <= h[0] <= t + 5 for t in st): combo += h[2]
            if h[3] == "slam": slams += 1; slam_b += h[6]
        died = g["win"] != 0 and g["win"] != me and g["end"] < 600
        if died:
            kills += 1; e = g["end"]; killstun += any(e - 30 <= t <= e for t in st)
            for h in g["hits"]:
                if h[1] == me and h[0] >= e - 30: ktot += h[2]; kcombo += h[2] * any(t <= h[0] <= t + 5 for t in st)
    print("  %-24s %3d games | %.0f hp per game: ranged %.0f, frostburst %.0f, repulsor %.0f, wall slam %.0f | stunned %.2f times per game (%.2f by tick 72), i.e. %.2f per 100 ticks | each stun costs %.0f hp within 5 ticks | damage taken in stun windows: %s of all | hits by count: %s | when killed (%d games): stunned in the last 30 ticks %s, stun-window damage is %s of the last 30 ticks' damage" % (nm, n, tot/n, k["ranged"]/n, k["frostburst"]/n, k["repulsor"]/n, k["slam"]/n, stuns/n, early/n, 100*stuns/ticks, S.mean(cd) if cd else 0, pct(combo, tot), dict((a, round(b/n, 1)) for a, b in bykind_n.items()), kills, pct(killstun, kills), pct(kcombo, ktot)))
# does the stun decide games? first stun
print("\nwho is stunned first, and the result")
for kind, nm in (("UT", "us vs top"), ("TT", "top vs top")):
    r = collections.defaultdict(list)
    for g, s in sides(kind):
        st = [(e[0], e[2]) for e in g["ev2"] if e[1] == "stunned"]
        if not st: r["no stun all game"].append(g["win"] == s+1); continue
        r["we are stunned first" if st[0][1] == s+1 else "they are stunned first"].append(g["win"] == s+1)
    print("  %-10s" % nm, " | ".join("%s: %d games, we win %s" % (a, len(v), pct(sum(v), len(v))) for a, v in sorted(r.items())))
print("\nresult by stun count difference (stuns we land minus stuns we suffer), us vs top")
r = collections.defaultdict(list)
for g, s in sides("UT"):
    a = sum(1 for e in g["ev2"] if e[1] == "stunned" and e[2] == 2-s); b = sum(1 for e in g["ev2"] if e[1] == "stunned" and e[2] == s+1); r[max(-2, min(2, a-b))].append(g["win"] == s+1)
print("  ", " | ".join("%+d: %d games, we win %s" % (a, len(v), pct(sum(v), len(v))) for a, v in sorted(r.items())))
r = collections.defaultdict(list)
for g, s in sides("TT"):
    a = sum(1 for e in g["ev2"] if e[1] == "stunned" and e[2] == 2-s); b = sum(1 for e in g["ev2"] if e[1] == "stunned" and e[2] == s+1); r[max(-2, min(2, a-b))].append(g["win"] == s+1)
print("  top vs top:", " | ".join("%+d: %d, win %s" % (a, len(v), pct(sum(v), len(v))) for a, v in sorted(r.items())))
# hp excluding stun windows
print("\nhp balance per game split into stun windows and everything else, us vs top")
a = b = c = d = 0; n = 0
for g, s in sides("UT"):
    n += 1; me = s+1; stm = [e[0] for e in g["ev2"] if e[1] == "stunned" and e[2] == me]; sto = [e[0] for e in g["ev2"] if e[1] == "stunned" and e[2] == 3-me]
    for h in g["hits"]:
        if h[1] == me:
            if any(t <= h[0] <= t+5 for t in stm): a += h[2]
            else: b += h[2]
        else:
            if any(t <= h[0] <= t+5 for t in sto): c += h[2]
            else: d += h[2]
print("  in stun windows: we take %.1f, deal %.1f per game | outside them: we take %.1f, deal %.1f per game" % (a/n, c/n, b/n, d/n))
