import json, collections
G = json.load(open("phase2.part0.json"))
U = [g for g in G if not g["tt"]]; TT = [g for g in G if g["tt"]]
# r: [k, dist, sight, dealt, taken, hd, ht, sa, sb, da, db, hpA, hpB, dashA, dashB]
def after_lead(gs, name, TH=25, W=60):
    print("\n%s: what happens in the %d ticks after one side first leads by %d hp" % (name, W, TH))
    for who in (0, 1):
        n = 0; won = 0; s = collections.Counter(); cnt = 0; heal = 0; hl = 0; ht_ = 0; end60 = 0; swing = 0; pw = 0
        for g in gs:
            T = g["T"]
            for i, r in enumerate(T):
                d = r[11] - r[12]
                if abs(d) >= TH:
                    lead = 0 if d > 0 else 1
                    if lead != who: break
                    n += 1; won += g["won"] if who == 0 else 1 - g["won"]; hl += r[11 + who]; ht_ += r[12 - who]
                    tr = 1 - who
                    if len(T) - i <= W: end60 += 1
                    if any(k == "health" and w == tr and i < t <= i + 80 for t, w, k in g["picks"]): heal += 1
                    for rr in T[i:i+W]:
                        cnt += 1; s["dist"] += rr[1]; s["sight"] += rr[2]
                        s["ld"] += rr[3] if who == 0 else rr[4]; s["tk"] += rr[4] if who == 0 else rr[3]
                        s["lcl"] += (rr[9] if who == 0 else rr[10]) < 0; s["law"] += (rr[9] if who == 0 else rr[10]) > 0
                        s["tcl"] += (rr[10] if who == 0 else rr[9]) < 0; s["taw"] += (rr[10] if who == 0 else rr[9]) > 0
                        s["lb"] += 1 if (rr[0] & (2 if who == 0 else 1)) else 0; s["tb"] += 1 if (rr[0] & (1 if who == 0 else 2)) else 0
                    j = min(len(T) - 1, i + W); e = T[j]; swing += ((e[11] - e[12]) if who == 0 else (e[12] - e[11])) - abs(d)
                    break
        c = cnt
        print("  %-5s lead first: %d games (leader %.0f hp, trailer %.0f) | leader wins %2.0f%% | game over within %d ticks %2.0f%% | leader deals %5.1f takes %5.1f per 100 | lead changes by %+.1f hp | dist %.1f, in sight %2.0f%% | leader steps closer %2.0f%% away %2.0f%% | trailer steps closer %2.0f%% away %2.0f%% | leader buffed %2.0f%% trailer buffed %2.0f%% | trailer gets health pad within 80 ticks %2.0f%%" % (("WE" if who == 0 else "THEY"), n, hl/n, ht_/n, 100*won/n, W, 100*end60/n, 100*s["ld"]/c, 100*s["tk"]/c, swing/n, s["dist"]/c, 100*s["sight"]/c, 100*s["lcl"]/c, 100*s["law"]/c, 100*s["tcl"]/c, 100*s["taw"]/c, 100*s["lb"]/c, 100*s["tb"]/c, 100*heal/n))
after_lead(U, "us vs top"); after_lead(TT, "top vs top")
after_lead([g for g in U if g["me"] == "field-marshal"], "field-marshal only vs top")
def low(gs, name, TH=45, GAP=20):
    print("\n%s: first time a side is at <=%d hp while the other has at least %d more" % (name, TH, GAP))
    for side in (0, 1):
        n = dead50 = dead100 = surv = heal = 0; s = collections.Counter(); cnt = 0; dash = 0
        for g in gs:
            T = g["T"]; hi = 11 + side; ho = 12 - side
            for i, r in enumerate(T):
                if 0 < r[hi] <= TH and r[ho] >= r[hi] + GAP:
                    n += 1; lost = (g["won"] == 0) if side == 0 else (g["won"] == 1); rem = len(T) - i
                    dead50 += lost and rem <= 50; dead100 += lost and rem <= 100; surv += not lost; dash += r[13 + side]
                    heal += any(k == "health" and w == side and i < t <= i + 80 for t, w, k in g["picks"])
                    for rr in T[i:i+30]:
                        cnt += 1; s["dist"] += rr[1]; s["hid"] += 1 - rr[2]
                        s["aw"] += (rr[9 + side]) > 0; s["cl"] += rr[9 + side] < 0; s["ocl"] += rr[10 - side] < 0
                        s["tk"] += rr[4] if side == 0 else rr[3]; s["dl"] += rr[3] if side == 0 else rr[4]
                    break
        c = cnt
        print("  %-4s low: %d games | dead within 50 ticks %2.0f%%, within 100 %2.0f%% | still wins %2.0f%% | health pad within 80 ticks %2.0f%% | dash ready at that moment %2.0f%% | next 30 ticks: dist %.1f, out of sight %2.0f%%, low side steps away %2.0f%% closer %2.0f%%, other steps closer %2.0f%%, low side takes %5.1f deals %5.1f per 100" % (("WE" if side == 0 else "THEY"), n, 100*dead50/n, 100*dead100/n, 100*surv/n, 100*heal/n, 100*dash/n, s["dist"]/c, 100*s["hid"]/c, 100*s["aw"]/c, 100*s["cl"]/c, 100*s["ocl"]/c, 100*s["tk"]/c, 100*s["dl"]/c))
low(U, "us vs top"); low(TT, "top vs top"); low([g for g in U if g["me"] == "field-marshal"], "field-marshal only vs top")
# by opponent family: conversion
fam = lambda n: "Shelbots" if n.startswith("Shelbot") else "Stuart+Lennon" if n in ("StuartSutcliffe", "JohnLennon") else "sirs" if n.startswith("sir-") else n
print()
for f in sorted(set(fam(g["op"]) for g in U)):
    gs = [g for g in U if fam(g["op"]) == f]; w = [0, 0]; l = [0, 0]
    for g in gs:
        for r in g["T"]:
            d = r[11] - r[12]
            if d >= 25: w[0] += 1; w[1] += g["won"]; break
            if d <= -25: l[0] += 1; l[1] += 1 - g["won"]; break
    print("  vs %-14s %3d games, won %2.0f%% | we lead by 25 first in %3d, convert %2.0f%% | they lead first in %3d, convert %2.0f%%" % (f, len(gs), 100*sum(g["won"] for g in gs)/len(gs), w[0], 100*w[1]/max(1,w[0]), l[0], 100*l[1]/max(1,l[0])))
