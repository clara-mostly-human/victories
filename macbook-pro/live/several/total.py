#!/usr/bin/env python3
"""What run.sh's searches got: a line a case and map, in thousands of lines, for A, B and C.   total.py OUT_FOLDER PART"""
import re, sys

out, part = sys.argv[1], sys.argv[2]
LINE = re.compile(r"^(\S+), (\S+), \d+ moves of \d+ ms: (\d+) new lines a move \((\d+) at least\) on top of (\d+) kept .*?, (\d+) more in \d+ ms of waiting; (\d+) batches of (\d+) positions.*?the core waits (\d+)%; over time by \S+ ms on average, (\S+) at most")
BUSY = re.compile(r"^(\S+), (\S+): the GPU at work (\d+)% of the move(?:; held back for others with (\d+)% of its batches)?")
MAPS = ["arena-21", "columns-21", "pillars-21"]
names = ["A", "B", "C"]

got, ways, notes = {}, {}, []
for n in names:
    ways[n] = open(f"{out}/{part}-{n}-ways.txt").read().strip().split(",")
    got[n] = {m: [] for m in MAPS}
    for line in open(f"{out}/{part}-{n}.txt", errors="replace"):
        if m := LINE.match(line):
            got[n][m[1]].append(dict(way=m[2], new=int(m[3]), least=int(m[4]), kept=int(m[5]), more=int(m[6]), batches=int(m[7]), size=int(m[8]), waits=int(m[9]), over=float(m[10]), gpu=0, held=0))
        elif m := BUSY.match(line):
            got[n][m[1]][-1].update(gpu=int(m[3]), held=int(m[4] or 0))
        elif "after its time" in line or "no answer" in line or "panicked" in line or "on this processor" in line:
            notes.append(f"  {n}: {line.strip()[:200]}")

print(f"== {part}: thousand new lines a move (the fewest of a move) and their share of what the first case got alone, + kept from before, + more while waiting for the next tick; batches x positions; how long the core waits; the GPU at work on its batches; longest over time; on how many of its batches on the clock it held back")
k = lambda v: f"{v / 1000:.0f}"
for m in MAPS:
    print(m)
    alone, at = None, {n: iter(got[n][m]) for n in names}
    for i in range(len(ways["A"])):
        here, total = [], 0
        for n in names:
            if ways[n][i] == "-":
                continue
            r = next(at[n], None)
            if r is None:
                here.append(f"{n} {ways[n][i]}: nothing")
                continue
            alone = alone or r["new"]
            total += r["new"]
            here.append(f"{n} {r['way']}: {k(r['new'])} ({k(r['least'])}) {100 * r['new'] / alone:.0f}% +{k(r['kept'])} +{k(r['more'])}, {r['batches']}x{r['size']}, waits {r['waits']}%, GPU {r['gpu']}%, {r['over']:+.1f} ms" + (f", held back {r['held']}%" if r['held'] else ""))
        print(f"  all {k(total)} = {100 * total / (alone or 1):.0f}%   " + " | ".join(here))
print("\n".join(notes))
