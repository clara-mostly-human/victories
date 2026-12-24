# Checks the goal labels against "stays put": mean distance between forecast and true tile at +5 and +10 ticks.
# Usage: python3 labels_eval.py [labels.csv] [cls=T]
import csv, sys, math, collections
path = sys.argv[1] if len(sys.argv) > 1 else "labels.csv"; CLS = sys.argv[2] if len(sys.argv) > 2 else "T"
ch = lambda ax, ay, bx, by: max(abs(ax-bx), abs(ay-by)); eu = lambda ax, ay, bx, by: math.hypot(ax-bx, ay-by)
def toward(x, y, gx, gy, n, stop):
    for _ in range(n):
        if ch(x, y, gx, gy) <= stop: break
        x += (gx > x) - (gx < x); y += (gy > y) - (gy < y)
    return x, y
A = collections.defaultdict(lambda: collections.defaultdict(float))
for r in csv.DictReader(open(path)):
    if r["cls"] != CLS: continue
    x, y = int(r["x"]), int(r["y"]); t5 = (int(r["x5"]), int(r["y5"])); t10 = (int(r["x10"]), int(r["y10"])); s = r["situation"]
    for key in (s, "ALL"):
        a = A[key]; a["n"] += 1
        a["stay5c"] += ch(x, y, *t5); a["stay10c"] += ch(x, y, *t10); a["stay5e"] += eu(x, y, *t5); a["stay10e"] += eu(x, y, *t10)
        a["moved10"] += ch(x, y, *t10) >= 2
        if r["gx"] != "":
            gx, gy = int(r["gx"]), int(r["gy"]); a["g"] += 1; a["gd"] += ch(x, y, gx, gy)
            a["closer10"] += ch(*t10, gx, gy) < ch(x, y, gx, gy); a["farther10"] += ch(*t10, gx, gy) > ch(x, y, gx, gy)
            a["gstay10e"] += eu(x, y, *t10); a["gstay5e"] += eu(x, y, *t5)
            for stop in (0, 1, 2, 3, 4):
                for sp in (1, 2, 3):   # tiles per 5 ticks
                    f5 = toward(x, y, gx, gy, sp, stop); f10 = toward(x, y, gx, gy, 2*sp, stop)
                    a["f5_%d_%d" % (stop, sp)] += eu(*f5, *t5); a["f10_%d_%d" % (stop, sp)] += eu(*f10, *t10)
print("fighters of class", CLS, "| distances are straight-line tiles")
for s, a in sorted(A.items(), key=lambda kv: -kv[1]["n"]):
    n = a["n"]; line = "%-10s %6d rows | stays put is off by %.2f / %.2f tiles at 5 / 10 ticks (chebyshev %.2f / %.2f) | moved 2+ tiles by tick 10: %2.0f%%" % (s, n, a["stay5e"]/n, a["stay10e"]/n, a["stay5c"]/n, a["stay10c"]/n, 100*a["moved10"]/n)
    if a["g"] and s != "ALL":
        g = a["g"]; best = min(((a["f10_%d_%d" % (st, sp)]/g, st, sp) for st in range(5) for sp in (1, 2, 3)))
        line += " | goal is %.1f tiles away; 10 ticks on it is closer to the goal %2.0f%%, farther %2.0f%% | best goal forecast (stop %d tiles short, %d tiles per 5 ticks): %.2f / %.2f against stays-put %.2f / %.2f" % (a["gd"]/g, 100*a["closer10"]/g, 100*a["farther10"]/g, best[1], best[2], a["f5_%d_%d" % (best[1], best[2])]/g, best[0], a["gstay5e"]/g, a["gstay10e"]/g)
    print(line)

# Longer horizons: is the fighter nearer its goal 20 and 40 ticks on, and does "walk to the goal" beat "stays put" there?
print("\nlonger horizons (chebyshev tiles)")
B = collections.defaultdict(lambda: collections.defaultdict(float))
for r in csv.DictReader(open(path)):
    if r["cls"] != CLS or r["gx"] == "": continue
    x, y, gx, gy = int(r["x"]), int(r["y"]), int(r["gx"]), int(r["gy"]); s = r["situation"] + (" (spawning)" if r["situation"] == "pad_soon" and r["pad_spawning"] == "1" else " (already up)" if r["situation"] == "pad_soon" else "")
    for hz, sp in ((20, 8), (40, 14)):
        if r["x%d" % hz] == "": continue
        tx, ty = int(r["x%d" % hz]), int(r["y%d" % hz]); b = B[(s, hz)]; b["n"] += 1; b["stay"] += ch(x, y, tx, ty); b["d0"] += ch(x, y, gx, gy); b["d1"] += ch(tx, ty, gx, gy); b["within2"] += ch(tx, ty, gx, gy) <= 2; b["was2"] += ch(x, y, gx, gy) <= 2
        for stop in (0, 2, 3):
            f = toward(x, y, gx, gy, sp, stop); b["f%d" % stop] += ch(*f, tx, ty)
for (s, hz), b in sorted(B.items()):
    n = b["n"]; print("%-24s +%d ticks %6d rows | distance to goal %.1f now, %.1f then | within 2 tiles of the goal: %2.0f%% now, %2.0f%% then | forecast error: stays put %.2f, walks to goal %.2f, walks to 2 short %.2f, to 3 short %.2f" % (s, hz, n, b["d0"]/n, b["d1"]/n, 100*b["was2"]/n, 100*b["within2"]/n, b["stay"]/n, b["f0"]/n, b["f2"]/n, b["f3"]/n))
