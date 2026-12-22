#!/usr/bin/env python3
"""Reads the output of a store fill (grow3 --all-ticks ... --store ...).

  fill_read.py OUT.jsonl [MORE.jsonl ...] [--depth D]

Several files are one fill that was stopped and started again (a new --out each time): a
position is counted once, from the file that has it first.

Per position grow3 writes the rows of its solve (one per tick of depth) and what it handed to
the store. Printed: positions done, how many finished DEPTH ticks (default: the deepest seen),
how many of those needed no solve at all because the store already had the position, the
time a position took, how many of the situations inside the solves came from the store, and
how fast the store grows.
"""
import json, sys

def main():
    args = sys.argv[1:]
    want = None
    if "--depth" in args:
        i = args.index("--depth")
        want = int(args[i + 1])
        del args[i:i + 2]
    lines, seen = [], set()
    for path in args:
        for l in open(path):
            try:
                p = json.loads(l)
            except ValueError:
                continue  # a line still being written
            if (p["g"], p["t"]) not in seen:
                seen.add((p["g"], p["t"]))
                lines.append(p)
    if not lines:
        print("no positions yet")
        return
    depth = want or max(r.get("d", 0) for p in lines for r in p["rows"])
    done = found = stopped = 0
    secs, offered, added, hits, nodes = [], 0, 0, 0, 0
    same = other = held_same = held_other = 0
    size = files = 0
    games = set()
    for p in lines:
        games.add(p["g"])
        t = 0.0
        for r in p["rows"]:
            if "store" in r:
                s = r["store"]
                offered += s["offered"]; added += s["added"]
                same += s["same_worth"]; other += s["other_worth"]
                held_same += s.get("held_same", 0); held_other += s.get("held_other", 0)
                size, files = max(size, s["size"]), s.get("files", 0)
                continue
            t += r.get("secs", 0.0)
            if r.get("stopped"):
                stopped += 1
                continue
            nodes += r.get("nodes", 0)
            if r["d"] == depth:
                done += 1
                hits += r.get("store_hits", 0)
                if r.get("nodes", 0) == 0:
                    found += 1
        secs.append(t)
    secs.sort()
    n = len(lines)
    print(f"positions {n} from {len(games)} games; finished {depth} ticks: {done}; cut short by the time or memory limit: {stopped}")
    print(f"of the finished, the store already had the position itself (nothing solved): {found} ({100.0 * found / max(done, 1):.1f}%)")
    print(f"seconds a position: mean {sum(secs) / n:.2f}, median {secs[n // 2]:.2f}, 9 in 10 under {secs[n * 9 // 10]:.2f}, longest {secs[-1]:.1f}")
    deep = offered // 2  # each solved situation is handed over once from each fighter's side
    print(f"situations 2 or more ticks deep: solved {deep}, taken from the store instead {hits} ({100.0 * hits / max(hits + deep, 1):.1f}%)")
    print(f"answers handed to the store {offered}: new {added} ({100.0 * added / max(offered, 1):.1f}%), already there {offered - added}")
    print(f"store now {size} records ({size * 36 / 1e6:.0f} MB) in {files} files; new records a position {added / n:.0f}")
    print(f"answers the store already had: same worth {held_same}, other worth {held_other}; inside one position, two situations with one fingerprint: same worth {same}, other worth {other}")

main()
