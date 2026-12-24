#!/usr/bin/env python3
"""What run.sh's searches got: a line a case and map, thousands of new lines a move for A, B and C.
   total.py OUT_FOLDER HAND_OVERS_AHEAD"""
import re, sys

out, armed = sys.argv[1], sys.argv[2]
LINE = re.compile(r"^(\S+), (\S+), \d+ moves of \d+ ms: (\d+) new lines a move \((\d+) at least\).*?; (\d+) batches of (\d+) positions.*?the core waits (\d+)%; over time by \S+ ms on average, (\S+) at most")
BUSY = re.compile(r"^(\S+), (\S+): the GPU at work (\d+)% of the move")
MAPS = ["arena-21", "columns-21", "pillars-21"]

def read(name):
    got, late = {m: [] for m in MAPS}, []
    for line in open(f"{out}/{name}-{armed}.txt", errors="replace"):
        if m := LINE.match(line):
            got[m[1]].append([m[2], int(m[3]), int(m[4]), int(m[5]), int(m[6]), int(m[7]), float(m[8]), 0])
        elif m := BUSY.match(line):
            got[m[1]][-1][7] = int(m[3])
        elif "after its time" in line or "no answer" in line or "panicked" in line or "on this processor" in line:
            late.append(f"  {name}: {line.strip()[:200]}")
    return got, late

def lists(name):
    """The ways of a search in their order, `-` where it sat out: from the script's own list."""
    return open(f"{out}/ways-{name}.txt").read().strip().split(",")

names = ["A", "B", "C"]
got, notes = {}, []
for n in names:
    got[n], late = read(n)
    notes += late
ways = {n: lists(n) for n in names}
alone = {}
print("thousand new lines a move (the fewest of a move), share of what the first case got alone; batches x positions; core waits; GPU at work on its batches; longest over time")
for m in MAPS:
    at = {n: iter(got[n][m]) for n in names}
    print(m)
    for i in range(len(ways["A"])):
        parts, total = [], 0
        for n in names:
            if ways[n][i] == "-":
                continue
            r = next(at[n], None)
            if r is None:
                parts.append(f"{n} {ways[n][i]}: nothing")
                continue
            alone.setdefault(m, r[1])
            total += r[1]
            parts.append(f"{n} {r[0]}: {r[1] / 1000:.0f} ({r[2] / 1000:.0f}) {100 * r[1] / alone[m]:.0f}%, {r[3]}x{r[4]}, waits {r[5]}%, GPU {r[7]}%, +{r[6]:.1f} ms")
        print(f"  all {total / 1000:.0f} = {100 * total / alone.get(m, 1):.0f}%   " + " | ".join(parts))
print("\n".join(notes))
