"""How a bot plays real turns of songbird's games in which one side has a setup, against what the real player did there.

    python3 real_turns.py real-turns.jsonl A REPLAYS-FOLDER..

real-turns.jsonl: a line a turn, `gives_up` for each of the 17 moves (stand, 8 steps, 8 dashes; None: not possible), by the exact look 4 ticks
ahead at the position without its shots, frost and pads; `fires`: the weapon the exact answer uses with 90% or more, if it has one.
The replays: the arena started from each turn (ARENA_SETUP=real-turns.az, ARENA_SETUP_NTH=1), one tick each, from both seats; A: the bot's name.
"""
import collections
import glob
import json
import os
import sys

WAYS = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
KEPT, THROWN = 1, 5  # gives up less than, at least


def place(turn):
    if turn.get("dash"):
        return 9 + WAYS.index(turn["dash"])
    return 1 + WAYS.index(turn["move"]) if turn.get("move") else 0


def gave_up(row, move):
    p = row["gives_up"][move]
    return row["gives_up"][0] if p is None else p  # a move it can't make: it stands


def only_dash(row):
    right = [i for i, p in enumerate(row["gives_up"]) if p is not None and p < KEPT]
    return bool(right) and min(right) > 8


def played(rows, name, folders):
    """(turn, what the bot's move gave up, what the real one did, whether each used the exact answer's weapon)"""
    at = collections.defaultdict(list)
    for row in rows:
        at[row["seed"], row["tick"], row["seat"]].append(row)
    for path in (p for folder in folders for p in glob.glob(os.path.join(folder, "*"))):
        lines = open(path).read().strip().split("\n")
        head, tick = json.loads(lines[0]), json.loads(lines[-2])
        seat = [b["name"] for b in head["bots"]].index(name)
        turn = tick["turns"].get(str(seat + 1)) or {}
        weapon = (turn.get("attack") or {}).get("name", "nothing")
        for row in at.get((head["seed"], tick["tick"], seat), ()):
            yield row, gave_up(row, place(turn)), gave_up(row, row["real_move"]), weapon == row["fires"], row["real_fires"] == row["fires"]


def show(name, found):
    n = len(found)
    if not n:
        return
    bot, real = [x[1] for x in found], [x[2] for x in found]
    gap = [a - b for a, b in zip(bot, real)]
    mean = sum(gap) / n
    error = 1.96 * (sum((x - mean) ** 2 for x in gap) / n / n) ** 0.5
    side = lambda q: f"{sum(q) / n:.2f} hp, plays it {100 * sum(x < KEPT for x in q) / n:.0f}%, throws 5+ away {100 * sum(x >= THROWN for x in q) / n:.0f}%"
    armed = [x for x in found if x[0]["fires"]]
    fires = "" if not armed else f" | the exact answer's weapon: bot {100 * sum(x[3] for x in armed) / len(armed):.0f}%, real {100 * sum(x[4] for x in armed) / len(armed):.0f}% of {len(armed)}"
    print(f"{name:38} {n:4} turns | bot gives up {side(bot)} | the real player {side(real)} | gap {mean:+.2f} ±{error:.2f}{fires}")


if __name__ == "__main__":
    rows = [json.loads(line) for line in open(sys.argv[1])]
    found = list(played(rows, sys.argv[2], sys.argv[3:]))
    for level in ("12+", "5-12"):
        for whose in ("songbird", "ours"):
            show(f"{level} setups of {whose}", [x for x in found if x[0]["level"] == level and x[0]["setup_of"] == whose])
        show(f"{level} where only a dash is right", [x for x in found if x[0]["level"] == level and only_dash(x[0])])
        show(f"{level} no shot in the air", [x for x in found if x[0]["level"] == level and not x[0]["shots"]])
