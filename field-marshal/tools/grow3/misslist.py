#!/usr/bin/env python3
"""misslist.py OUT.jsonl MISSES...: the positions the bot did not find in its store, for the solver.

MISSES are the files a bot wrote (playbook `store_misses`, store_miss "live"): a line for every tick
it decided, with the whole position (`state`) where the store had none. Those positions are put
together by their 7-tick fingerprint and written once each, the ones worth solving first at the top:
how often it came up times what the five ticks after it cost us (hp lead lost, and 1 more, so that
one that cost nothing still counts). Solve them with

  grow3 --situations OUT.jsonl --out ANSWERS.jsonl --max 7 --bound 1 --entries 4000000 --threads 1
        --budget 150 --growth 4 --one-bits 22 --near-bits 22 --pairs 0 --maxdist 99

and add them with `storeadd STORE ANSWERS.jsonl`. A bot that is playing takes the new store up
within seconds."""
import collections, json, sys

AHEAD = 5


def main():
    out, files = sys.argv[1], sys.argv[2:]
    if not files:
        sys.exit(__doc__)
    games = collections.defaultdict(list)
    for f in files:
        for text in open(f):
            try:
                v = json.loads(text)
            except ValueError:  # a line cut off by a crash
                continue
            if v.get("by"):
                games[(f, v["map"], v["g"], v["x"])].append(v)
    held = {}
    ticks = missed = 0
    for lines in games.values():
        lines.sort(key=lambda v: v["t"])
        lead = {v["t"]: v["hp"][0] - v["hp"][1] for v in lines}
        for v in lines:
            ticks += 1
            if "state" not in v:
                continue
            missed += 1
            later = [lead[t] for t in range(v["t"] + 1, v["t"] + AHEAD + 1) if t in lead]
            cost = max(0, lead[v["t"]] - later[-1]) if later else 0
            h = held.setdefault(v["key"], {"n": 0, "cost": 0, "v": v})
            h["n"] += 1
            h["cost"] += cost
    order = sorted(held.values(), key=lambda h: -(h["cost"] + h["n"]))
    with open(out, "w") as o:
        for h in order:
            v = h["v"]
            o.write(json.dumps({"map": v["map"], "g": f'{v["g"]}_{v["t"]}', "x": v["x"], "n": h["n"], "cost": h["cost"], "key": v["key"], "state": v["state"]}) + "\n")
    print(f"{ticks} ticks decided, {missed} positions not in the store, {len(order)} different ones -> {out}")


main()
