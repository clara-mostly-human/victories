#!/usr/bin/env python3
"""The night's fill of what the bot did not find in the store.

  misses.py MISSES.jsonl GAMES --out NAME [--unsolved]

MISSES.jsonl: the bot's `store_misses` file, a line a miss (match seed, map, tick, fingerprint).
GAMES: a folder with those games' replays (.jsonl). Writes NAME.list and NAME.ticks for

  grow3 --list NAME.list --ticks NAME.ticks --ticks-order 1 --max 3 --bound 1 --store STORE ...

each different position once, the ones met most often first. --unsolved: only those the bot
could not solve itself in its thinking time (the others are in its own store file already).
"""
import collections, json, os, sys

def main():
    args = sys.argv[1:]
    unsolved = "--unsolved" in args
    args = [a for a in args if a != "--unsolved"]
    i = args.index("--out")
    name = args[i + 1]
    del args[i:i + 2]
    misses, games = args
    where = {}
    for f in sorted(os.listdir(games)):
        if f.endswith(".jsonl"):
            path = os.path.join(games, f)
            with open(path) as g:
                h = json.loads(g.readline())
            where.setdefault((h["seed"], h["map_data"].get("name", "")), path)
    met, first, lost = collections.Counter(), {}, 0
    for l in open(misses):
        try:
            m = json.loads(l)
        except ValueError:
            continue  # a line still being written
        if unsolved and m.get("solved", 0) > 0:
            continue
        path = where.get((m["seed"], m["map"]))
        if path is None:
            lost += 1
            continue
        met[m["key"]] += 1
        first.setdefault(m["key"], (path, m["tick"]))
    with open(name + ".list", "w") as f:
        for p in sorted({p for p, _ in first.values()}):
            f.write(p + "\n")
    with open(name + ".ticks", "w") as f:
        for k, _ in met.most_common():
            path, tick = first[k]
            f.write(f"{os.path.splitext(os.path.basename(path))[0]} {tick}\n")
    print(f"{sum(met.values())} misses, {len(met)} different positions, met more than once {sum(v > 1 for v in met.values())}, without a replay {lost}")

main()
