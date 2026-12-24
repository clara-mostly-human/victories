import json, collections
G = json.load(open("phase2.part0.json"))
U = [g for g in G if not g["tt"]]; TT = [g for g in G if g["tt"]]
# r: [k, dist, sight, dealt, taken, hd, ht, sa, sb, da, db, hpA, hpB, dashA, dashB]
def phases(gs, name):
    print("\n", name)
    for lo, hi in ((0, 20), (20, 72), (72, 120), (120, 200), (200, 300), (300, 600)):
        n = d = t = 0
        for g in gs:
            for r in g["T"][lo:hi]: n += 1; d += r[3]; t += r[4]
        print("  ticks %3d-%3d: deal %5.1f take %5.1f per 100 ticks (net per game-phase %+.1f hp)" % (lo, hi, 100*d/n, 100*t/n, (d-t)/len(gs)))
phases(U, "us vs top"); phases(TT, "top vs top")
def wave(gs, name):
    print("\n", name)
    for wn, lo, hi in (("first wave (ticks 20-150)", 20, 150), ("later (150+)", 150, 600)):
        A = collections.defaultdict(lambda: [0.0]*8)
        for g in gs:
            for r in g["T"][lo:hi]:
                a = A[r[0]]; a[0] += 1; a[1] += r[3]; a[2] += r[4]; a[3] += r[5]; a[4] += r[6]; a[5] += r[1]; a[6] += r[2]
        for k, nm in ((1, "only they"), (2, "only we"), (3, "both")):
            a = A[k]; n = a[0]
            if n: print("  %-26s %-9s %5.1f ticks/game | deal %5.1f take %5.1f | hits %4.1f vs %4.1f | dist %.1f sight %2.0f%% | net %+.1f hp/game" % (wn, nm, n/len(gs), 100*a[1]/n, 100*a[2]/n, 100*a[3]/n, 100*a[4]/n, a[5]/n, 100*a[6]/n, (a[1]-a[2])/len(gs)))
wave(U, "us vs top"); wave(TT, "top vs top")
# conversion: first time a side is 20+ hp ahead before tick 300
def lead(gs, name, TH=20):
    w = [0, 0]; l = [0, 0]; tk = [[], []]
    for g in gs:
        for i, r in enumerate(g["T"]):
            dlt = r[11] - r[12]
            if dlt >= TH: w[0] += 1; w[1] += g["won"]; tk[0].append(i); break
            if dlt <= -TH: l[0] += 1; l[1] += 1 - g["won"]; tk[1].append(i); break
    print("\n%s: first to lead by %d hp: WE in %d games, then win %.0f%% (median tick %d) | THEY in %d games, then they win %.0f%% (median tick %d)" % (name, TH, w[0], 100*w[1]/max(1,w[0]), sorted(tk[0])[len(tk[0])//2], l[0], 100*l[1]/max(1,l[0]), sorted(tk[1])[len(tk[1])//2]))
for th in (15, 25, 40): lead(U, "us vs top", th)
lead(TT, "top vs top", 25)
# low-hp events: first time a side drops to <=45 hp
def low(gs, name, TH=45):
    for side, nm in ((0, "WE drop to <=%d" % TH), (1, "THEY drop to <=%d" % TH)):
        n = dead50 = dead100 = heal = surv = 0; oh = 0; hid = 0; dist = 0; cnt = 0; healhp = 0
        for g in gs:
            T = g["T"]; hi = 11 + side
            for i, r in enumerate(T):
                if r[hi] <= TH and r[hi] > 0:
                    n += 1; oh += r[11 + 1 - side]
                    lost = (g["won"] == 0) if side == 0 else (g["won"] == 1)
                    rem = len(T) - i
                    if lost and rem <= 50: dead50 += 1
                    if lost and rem <= 100: dead100 += 1
                    if not lost: surv += 1
                    if any(k == "health" and w == side and i < t <= i + 80 for t, w, k in g["picks"]): heal += 1
                    for rr in T[i:i+30]: cnt += 1; hid += 1 - rr[2]; dist += rr[1]
                    break
        print("  %-20s %s: %d games | other side then has %.0f hp | dead within 50 ticks %2.0f%%, within 100 %2.0f%% | takes a health pad within 80 ticks %2.0f%% | goes on to win the game %2.0f%% | next 30 ticks: dist %.1f, out of sight %2.0f%%" % (name, nm, n, oh/max(1,n), 100*dead50/max(1,n), 100*dead100/max(1,n), 100*heal/max(1,n), 100*surv/max(1,n), dist/max(1,cnt), 100*hid/max(1,cnt)))
print(); low(U, "us vs top"); low(TT, "top vs top")
# health pads per game and timing
for name, gs in (("us vs top", U), ("top vs top", TT)):
    a = sum(1 for g in gs for t, w, k in g["picks"] if k == "health" and w == 0); b = sum(1 for g in gs for t, w, k in g["picks"] if k == "health" and w == 1)
    a2 = sum(1 for g in gs for t, w, k in g["picks"] if k == "health" and w == 0 and t < 200); b2 = sum(1 for g in gs for t, w, k in g["picks"] if k == "health" and w == 1 and t < 200)
    # hp at pickup
    ha = [g["T"][min(t, len(g["T"])) - 1][11] for g in gs for t, w, k in g["picks"] if k == "health" and w == 0]; hb = [g["T"][min(t, len(g["T"])) - 1][12] for g in gs for t, w, k in g["picks"] if k == "health" and w == 1]
    print("\n%s: health pads per game us %.2f them %.2f (before tick 200: %.2f vs %.2f) | hp when taking it: us %.0f them %.0f | taken at full-ish hp (>=100): us %.0f%% them %.0f%%" % (name, a/len(gs), b/len(gs), a2/len(gs), b2/len(gs), sum(ha)/len(ha), sum(hb)/len(hb), 100*sum(h >= 100 for h in ha)/len(ha), 100*sum(h >= 100 for h in hb)/len(hb)))
