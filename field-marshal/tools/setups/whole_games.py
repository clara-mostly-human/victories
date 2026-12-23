"""How often each side of a set of games gets into a setup, how often it plays it, and the hp it leaves.

    ls GAMES/* | hitread > ticks.jsonl
    python3 whole_games.py keys ticks.jsonl ids.json      the positions in sight as situations for the solver, on stdout
    grow3 --situations .. --max 3 --values 0  ..          their worth; and --max 4 --values 12 for the price of every move
    python3 whole_games.py count ticks.jsonl ids.json NAME ANSWERS..      NAME: one bot of every game; the other side is "against it"

A setup is on from its first tick for 3 ticks. Taken: the hp of both sides' hits in those ticks. Played: the step, dash or stand of its first
turn gives up less than 1 hp by the exact look 4 ticks ahead (the weapon isn't priced). Errors by drawing the games again.
"""
import collections
import json
import os
import random
import subprocess
import sys

from load import load
from mk import fighters, key
from solved import mirrors, turn

WAITS = 5  # as the setups' keys: longer waits count as this
NEAR = 7
LEVELS = (("12+", 11.9, 1e9), ("5+", 5.0, 1e9), ("5-12", 5.0, 11.9))
STUNNED, DASH, POWER = 3, 6, 10  # places in a fighter's line


def both_ways(tick):
    """The position's one key, and which seat of the game is the key's first fighter."""
    a, b = tick["f"]
    ka, kb = key(a, b, WAITS), key(b, a, WAITS)
    return min(ka, kb), 0 if ka <= kb else 1


def answers(paths, ids):
    """Key -> worth to the first fighter 3 ticks ahead; key -> prices of the first and the second one's 17 moves."""
    worth, prices = {}, {}
    for path in paths:
        for line in open(path):
            try:
                v = json.loads(line)
            except json.JSONDecodeError:  # a solver that was stopped leaves half a line
                continue
            k = tuple(ids[v["g"]])
            for row in v["rows"]:
                if row.get("d") == 3 and "worth" in row:
                    worth[k] = row["worth"]
                if "values" in row:
                    prices[k] = (row["ours"], row["theirs"])
    return worth, prices


def price(prices, tick, seat):
    """What this seat's real step, dash or stand gives up, or None."""
    k, first = both_ways(tick)
    if k not in prices:
        return None
    f, moves = tick["f"], prices[k][0 if seat == first else 1]
    p = moves[turn(tick["u"][seat][0], mirrors(f[first], f[1 - first]))]
    if p is not None and len(p) == 1:  # it can't step: the same as standing
        p = moves[0]
    return None if p is None or len(p) == 1 or p[0] < 3 else p[1]


def setups(ticks, hits, worth, seat, least, most):
    """The setups of one side of one game: (first tick, worth, hp taken)."""
    out, free = [], -1
    for t, tick in ticks:
        if t < free or not tick["saw"]:
            continue
        k, first = both_ways(tick)
        w = worth.get(k)
        if w is None:
            continue
        w = w if seat == first else -w
        if least <= w < most:
            free = t + 3
            out.append((t, w, sum(h["hp"] * (1 if h["by"] - 1 == seat else -1) for h in hits if h["by"] and t <= h["at"] < t + 3)))
    return out


def count(ticks_file, ids, name, paths):
    T, H, E = load(ticks_file)
    worth, prices = answers(paths, ids)
    games = collections.defaultdict(list)
    for (g, t), tick in sorted(T.items()):
        games[g].append((t, tick))
    for level, least, most in LEVELS:
        for side in (name, "against " + name):
            each, moves, state = [], [], collections.Counter()
            for g, end in E.items():
                seat = end["bots"].index(name)
                seat = seat if side == name else 1 - seat
                found = setups(games[g], H[g], worth, seat, least, most)
                each.append((len(found), sum(x[1] for x in found), sum(x[2] for x in found)))
                for t, _, _ in found:
                    tick = T[g, t]
                    state["dash of the other spent"] += tick["f"][1 - seat][DASH] > 0
                    state["with a power-up"] += tick["f"][seat][POWER] > 0
                    if not tick["f"][seat][STUNNED]:
                        moves.append(price(prices, tick, seat))
            show(level, side, each, [p for p in moves if p is not None], state)


def show(level, side, each, moves, state):
    def of(games):
        n, worth, taken = (sum(x[i] for x in games) / len(games) for i in range(3))
        return n, worth, 100 * taken / max(worth, 1e-9), worth - taken

    random.seed(1)
    again = [of(random.choices(each, k=len(each))) for _ in range(400)]
    error = [1.96 * (sum((x[i] - sum(y[i] for y in again) / 400) ** 2 for x in again) / 400) ** 0.5 for i in range(4)]
    n, worth, share, left = of(each)
    played = f"played {100 * sum(p < 1 for p in moves) / len(moves):.0f}%, 5 hp or more thrown away {100 * sum(p >= 5 for p in moves) / len(moves):.0f}% of {len(moves)}" if moves else "moves not priced"
    print(
        f"{level:4} {side:24} {len(each)} games: {n:.1f} ±{error[0]:.1f} a game, worth {worth:.1f}, taken {share:.0f}% ±{error[2]:.0f}, "
        f"left {left:.1f} ±{error[3]:.1f} hp a game; {played}; " + ", ".join(f"{k} {v / len(each):.1f}" for k, v in state.items())
    )


def situations(ticks_file, ids_file):
    T, _, _ = load(ticks_file)
    keys = {}
    for tick in T.values():
        a, b = tick["f"]
        if tick["saw"] and max(abs(a[0] - b[0]), abs(a[1] - b[1])) <= NEAR:
            keys.setdefault(both_ways(tick)[0], f"w{len(keys)}")
    with open(ids_file, "w") as out:
        json.dump({name: k for k, name in keys.items()}, out)
    lines = "".join(json.dumps({"id": name, "f": fighters(k, WAITS)}) + "\n" for k, name in keys.items())
    sys.stdout.write(subprocess.run([os.environ["HITREAD"], "--clean"], input=lines, capture_output=True, text=True, check=True).stdout)


if __name__ == "__main__":
    if sys.argv[1] == "keys":
        situations(*sys.argv[2:4])
    else:
        count(sys.argv[2], json.load(open(sys.argv[3])), sys.argv[4], sys.argv[5:])
