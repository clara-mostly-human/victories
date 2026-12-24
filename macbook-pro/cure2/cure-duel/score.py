#!/usr/bin/env python3
"""The score of the bot with the mend, over whole pairs of games (each start twice, seats swapped). Prints: games, percent, what follows; then by map."""
import glob, json, re
LOOKS = {20: 77.4, 40: 69.4, 60: 65.8, 80: 63.7, 100: 62.2, 120: 61.2}  # set before the first game: together they are wrong 1 time in 20
pairs = {}
for f in sorted(glob.glob("run/games-*.jsonl")):
    for l in open(f):
        try: g = json.loads(l)
        except ValueError: continue  # (the last line of a program that was ended)
        pairs.setdefault(g["seed"], []).append(g)
done = [p for p in pairs.values() if len(p) == 2]
points = lambda ps: sum({"win": 1, "draw": .5, "loss": 0}[g["result"]] for p in ps for g in p)
n, say = 2 * len(done), "PLAYING"
q = 100 * points(done) / n if n else 0
look = n // 20 * 20
if look in LOOKS or look > 120:
    limit = LOOKS.get(look, 61.2)
    if q >= limit: say = "BETTER"
    elif q <= 100 - limit: say = "WORSE"
    elif look >= 120: say = "NO-WORSE" if q >= 47 else "OUT"
print(n, "%.1f" % q, say)
for m in ("columns-21", "pillars-21", "arena-21"):
    ps = [p for p in done if p[0]["map"] == m]
    if ps: print("  %s %.1f%% of %d" % (m, 50 * points(ps) / len(ps), 2 * len(ps)))
if done:
    g = [x for p in done for x in p]
    print("  turns too late: with the mend %d, without %d; longest turn %d and %d ms; %d ticks a game" % (sum(x["a_timeouts"] for x in g), sum(x["b_timeouts"] for x in g), max(x["a_ms"]["max"] for x in g), max(x["b_ms"]["max"] for x in g), sum(x["ticks"] for x in g) / len(g)))
