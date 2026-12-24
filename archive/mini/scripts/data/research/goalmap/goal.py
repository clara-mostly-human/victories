import json, collections, statistics as S
G = json.load(open("goal.json"))
ch = lambda a, b: max(abs(a[0]-b[0]), abs(a[1]-b[1]))
P = lambda g, i, s: g["T"][min(i, len(g["T"])-1)][2*s:2*s+2]
HP = lambda g, i, s: g["T"][min(i, len(g["T"])-1)][4+s]
def sides(kind):
    # yields (game, actor side) ; kind: TU top actor vs us, UT us actor vs top, TT top vs top
    for g in G:
        for s in (0, 1):
            a, o = g["c"][s], g["c"][1-s]
            if a + o == kind: yield g, s
pct = lambda a, b: "%2.0f%%" % (100*a/b) if b else " n/a"
print("pads by map:", {m: next(g["pads"] for g in G if g["map"] == m) for m in sorted(set(g["map"] for g in G))})
print("starts by map:", {m: collections.Counter(tuple(P(g, 0, s)) for g in G if g["map"] == m for s in (0, 1)).most_common(4) for m in sorted(set(g["map"] for g in G))})
print("\nA. OPENING: which power pad, and how early it is knowable")
for kind, nm in (("TU", "top bot (vs us)"), ("TT", "top bot (vs top)"), ("UT", "us (vs top)")):
    n = 0; near21 = 0; picked = 0; acc = collections.Counter(); tie0 = 0; arr = []; same = 0; both = 0; first_pick_t = []
    for g, s in sides(kind):
        if len(g["T"]) < 46: continue
        n += 1; pw = [i for i, p in enumerate(g["pads"]) if p[2] == 1]
        d21 = min(ch(P(g, 21, s), g["pads"][i]) for i in pw); near21 += d21 <= 2
        fp = next((pk for pk in g["picks"] if pk[1] == s+1 and pk[2] == 1 and pk[0] <= 45), None)
        if not fp: continue
        picked += 1; first_pick_t.append(fp[0])
        for k in (0, 4, 8, 12, 16):
            ds = sorted((ch(P(g, k, s), g["pads"][i]), i) for i in pw)
            if ds[0][0] == ds[1][0]: acc[k] += 0.5; tie0 += (k == 0)
            else: acc[k] += ds[0][1] == fp[3]
        op = next((pk for pk in g["picks"] if pk[1] == 2-s and pk[2] == 1 and pk[0] <= 45), None)
        if op: both += 1; same += 0  # different pads necessarily (pad gone); count kept for reference
    print("  %-18s %4d game-sides | within 2 tiles of a power pad at tick 21: %s | takes one by tick 45: %s (median tick %d) | pad known from position at tick 0: %s (tied %s), tick 4: %s, tick 8: %s, tick 12: %s, tick 16: %s | both sides got one: %s" % (nm, n, pct(near21, n), pct(picked, n), S.median(first_pick_t), pct(acc[0], picked), pct(tie0, picked), pct(acc[4], picked), pct(acc[8], picked), pct(acc[12], picked), pct(acc[16], picked), pct(both, picked)))
print("\nB. BEHIND BY 25+: where the trailing side goes (first time behind by 25 after tick 20)")
for kind, nm in (("TU", "top bot trailing us"), ("TT", "top bot trailing top"), ("UT", "us trailing top")):
    n = 0; heal = 0; nearer = 0; avail_any = 0; tt = []; dead = 0; lead_near = 0; dmg = []; head5 = 0; head10 = 0; powr = 0; hp_at = []; farther_from_opp = 0
    for g, s in sides(kind):
        T = g["T"]
        ev = next((i for i in range(20, len(T)) if T[i][5-s] - T[i][4+s] >= 25), None)
        if ev is None: continue
        hp_ = [i for i, p in enumerate(g["pads"]) if p[2] == 0]; n += 1; hp_at.append(T[ev][4+s])
        av = [i for i in hp_ if T[ev][9] >> i & 1]; avail_any += bool(av)
        pk = next((p for p in g["picks"] if p[1] == s+1 and p[2] == 0 and ev < p[0] <= ev + 80), None)
        if len(T) - ev <= 80 and g["win"] != s+1 and not pk: dead += 1
        if next((p for p in g["picks"] if p[1] == s+1 and p[2] == 1 and ev < p[0] <= ev + 80), None): powr += 1
        if not pk: continue
        heal += 1; tt.append(pk[0] - ev); me = P(g, ev, s); opp = P(g, ev, 1-s)
        cand = av if av else hp_
        ds = sorted((ch(me, g["pads"][i]), i) for i in cand)
        nearer += ds[0][1] == pk[3] if (len(ds) == 1 or ds[0][0] != ds[1][0]) else 0.5
        do = sorted((-ch(opp, g["pads"][i]), i) for i in cand); farther_from_opp += do[0][1] == pk[3] if (len(do) == 1 or do[0][0] != do[1][0]) else 0.5
        for k, name in ((5, "h5"), (10, "h10")):
            ds2 = sorted((ch(P(g, ev + k, s), g["pads"][i]), i) for i in cand); ok = ds2[0][1] == pk[3] if (len(ds2) == 1 or ds2[0][0] != ds2[1][0]) else 0.5
            if k == 5: head5 += ok
            else: head10 += ok
        lead_near += ch(P(g, pk[0]-1, 1-s), g["pads"][pk[3]]) <= 3
        dmg.append(T[ev][4+s] - T[pk[0]-1][4+s])
    print("  %-20s %3d events (trailer hp %.0f) | a health pad is up at that moment: %s | trailer takes a health pad within 80 ticks: %s (median %d ticks later, losing %.0f hp on the way) | it is the pad nearest to it: %s; nearest after 5 more ticks: %s; after 10: %s; the pad farther from the leader: %s | leader within 3 tiles of that pad at pickup: %s | trailer also takes a power pad: %s | trailer dead within 80 without healing: %s" % (nm, n, S.mean(hp_at), pct(avail_any, n), pct(heal, n), S.median(tt), S.mean(dmg), pct(nearer, heal), pct(head5, heal), pct(head10, heal), pct(farther_from_opp, heal), pct(lead_near, heal), pct(powr, n), pct(dead, n)))
print("\nC. ALONE WITH THE POWER BUFF: distance to the opponent from the moment the buff starts")
for kind, nm in (("TU", "top bot buffed, vs us"), ("TT", "top bot buffed, vs top"), ("UT", "us buffed, vs top")):
    for lo, hi, w in ((0, 150, "first wave"), (150, 600, "later")):
        cur = collections.defaultdict(list); sg = collections.defaultdict(list); n = 0
        for g, s in sides(kind):
            T = g["T"]
            for i in range(max(1, lo), min(hi, len(T))):
                if T[i][6+s] and not T[i-1][6+s] and not T[i][7-s]:
                    n += 1
                    for k in (0, 10, 20, 30, 40):
                        j = i + k
                        if j < len(T) and T[j][6+s] and not T[j][7-s]: cur[k].append(ch(T[j][0:2], T[j][2:4])); sg[k].append(T[j][8])
        if n >= 30: print("  %-24s %-10s %3d windows | distance at +0/+10/+20/+30/+40 ticks: %s | in sight: %s" % (nm, w, n, " ".join("%.1f" % S.mean(cur[k]) for k in (0, 10, 20, 30, 40) if cur[k]), " ".join("%2.0f%%" % (100*S.mean(sg[k])) for k in (0, 10, 20, 30, 40) if sg[k])))
print("\nD. LOW (<=45 hp) AND 20+ BEHIND: what the low side does in the next 50 ticks")
for kind, nm in (("TU", "top bot low, vs us"), ("TT", "top bot low, vs top"), ("UT", "us low, vs top")):
    n = 0; c = collections.Counter(); head = 0; padup = 0; dpad = []; stun = 0; d0 = []
    for g, s in sides(kind):
        T = g["T"]
        ev = next((i for i in range(len(T)) if 0 < T[i][4+s] <= 45 and T[i][5-s] >= T[i][4+s] + 20), None)
        if ev is None: continue
        n += 1; W = T[ev:ev+50]; died = len(T) - ev <= 50 and g["win"] != s+1
        heal = any(p[1] == s+1 and p[2] == 0 and ev < p[0] <= ev + 50 for p in g["picks"])
        hid = sum(1 - r[8] for r in W) / len(W)
        c["healed"] += heal; c["dead"] += died; c["hid"] += (not died and not heal and hid >= 0.5); c["fought"] += (not died and not heal and hid < 0.5)
        hpads = [i for i, p in enumerate(g["pads"]) if p[2] == 0 and T[ev][9] >> i & 1]; padup += bool(hpads); stun += T[ev][10+s]; d0.append(ch(T[ev][0:2], T[ev][2:4]))
        if hpads:
            a = min(ch(P(g, ev, s), g["pads"][i]) for i in hpads); b = min(ch(P(g, ev+12, s), g["pads"][i]) for i in hpads); dpad.append(a); head += (b <= a - 2) or b <= 1
    print("  %-22s %3d events | opponent is %.1f tiles away, low side stunned %s | health pad up: %s, nearest %.1f tiles | moves 2+ tiles toward it within 12 ticks: %s (of those with a pad up) | outcome in 50 ticks: healed %s (dead anyway counted too), dead %s, got out of sight %s, stayed and fought %s" % (nm, n, S.mean(d0), pct(stun, n), pct(padup, n), S.mean(dpad), pct(head, len(dpad)), pct(c["healed"], n), pct(c["dead"], n), pct(c["hid"], n), pct(c["fought"], n)))
print("\nE. AHEAD BY 25+: what the leader does in the next 60 ticks")
for kind, nm in (("TU", "top bot leading us"), ("TT", "top bot leading top"), ("UT", "us leading top")):
    n = 0; hl = 0; pw = 0; mind = []; closer = 0; guard = 0; cnt = 0; d_ev = []; d30 = []
    for g, s in sides(kind):
        T = g["T"]
        ev = next((i for i in range(20, len(T)) if abs(T[i][4] - T[i][5]) >= 25), None)
        if ev is None or T[ev][4+s] < T[ev][5-s]: continue
        n += 1; W = T[ev:ev+60]
        hl += any(p[1] == s+1 and p[2] == 0 and ev < p[0] <= ev + 60 for p in g["picks"]); pw += any(p[1] == s+1 and p[2] == 1 and ev < p[0] <= ev + 60 for p in g["picks"])
        d_ev.append(ch(T[ev][0:2], T[ev][2:4]));
        if len(T) > ev + 30: d30.append(ch(T[ev+30][0:2], T[ev+30][2:4]))
        hpads = [i for i, p in enumerate(g["pads"]) if p[2] == 0]
        for r in W:
            cnt += 1; tr = r[2*(1-s):2*(1-s)+2]; ld = r[2*s:2*s+2]
            up = [i for i in hpads if r[9] >> i & 1]
            if up:
                tp = min(up, key=lambda i: ch(tr, g["pads"][i])); guard += ch(ld, g["pads"][tp]) <= ch(tr, g["pads"][tp])
            else: guard += 0
    print("  %-20s %3d events | distance at that moment %.1f, 30 ticks later %.1f | leader takes a health pad itself within 60 ticks: %s, a power pad: %s | share of ticks the leader is at least as close as the trailer to the trailer's nearest live health pad: %s" % (nm, n, S.mean(d_ev), S.mean(d30), pct(hl, n), pct(pw, n), pct(guard, cnt)))
