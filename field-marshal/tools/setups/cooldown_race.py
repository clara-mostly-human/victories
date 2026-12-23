"""What had the loser of a 12 hp setup spent, and how long before?

Counts, over songbird's games on one map, how often a turn in sight is a setup by what the other one has cooling, what it had used when a
setup began, and how often a dash, a shot or a push is followed by a setup before it is ready again.

    python3 cooldown_race.py TICKS KEYS[,KEYS..] ANSWERS..

TICKS are the games' ticks (load.py), KEYS the distinct positions (keys.py), ANSWERS their worth at 3 ticks: the solver's own lines or the
Air's ({"game","d","lo","hi"}).
"""
import collections
import json
import statistics
import sys

from load import load, sb
from mk import key

CAP = 5  # keys.py writes waits beyond this many ticks as one
SETUP = 11.9
FULL_WAIT = {"dash": 12, "gun": 6, "push": 12, "frost": 14}
WAIT_AT = {"dash": 6, "gun": 7, "push": 8, "frost": 9}  # places in a fighter's line of TICKS
STATE_AT, POWER_AT = 3, 10


def read_worths(key_files, answer_files):
    keys = {}
    for path in key_files:
        for line in open(path):
            v = json.loads(line)
            keys[v["id"]] = tuple(v["k"])
    worths = {}
    for path in answer_files:
        for line in open(path):
            try:
                v = json.loads(line)
            except json.JSONDecodeError:  # a solver that was stopped leaves half a line
                continue
            if "rows" in v:
                at3 = [r["worth"] for r in v["rows"] if r.get("d") == 3 and "worth" in r]
                if at3:
                    worths[keys[v["g"]]] = at3[0]
            elif v["d"] == 3 and v["hi"] - v["lo"] < 1:
                worths[keys[v["game"]]] = (v["lo"] + v["hi"]) / 2
    return worths


def worth_for(worths, fighters, seat):
    a, b = fighters
    ka, kb = key(a, b, CAP), key(b, a, CAP)
    w = worths.get(min(ka, kb))
    if w is None:
        return None
    return w if seat == (0 if ka <= kb else 1) else -w


def cooling(fighter, name):
    return fighter[WAIT_AT[name]] > 1


def used_ago(fighter, name):
    """Ticks since it was used, None when it is ready."""
    wait = fighter[WAIT_AT[name]]
    return max(1, FULL_WAIT[name] - wait) if wait > 0 else None


def percent(part, whole):
    return 100 * part / max(1, whole)


def count(ticks, ends, worths, songbird_wins):
    by_game = collections.defaultdict(list)
    for game, t in ticks:
        by_game[game].append(t)
    begun, others = [], []  # the loser when a setup began, and in turns without one
    table = collections.defaultdict(lambda: [0, 0])  # (dash, gun, push cooling) -> setups, turns; nobody powered
    used, followed = collections.Counter(), collections.defaultdict(list)
    for game, times in by_game.items():
        songbird = sb(ends[game])
        winner = songbird if songbird_wins else 1 - songbird
        on, last = set(), -9
        times.sort()
        for t in times:
            tick = ticks[(game, t)]
            w = worth_for(worths, tick["f"], winner) if tick["saw"] else None
            if w is None:
                continue
            me, other = tick["f"][winner], tick["f"][1 - winner]
            is_setup = w >= SETUP
            if is_setup:
                if t - last > 3:
                    begun.append(other)
                last = t
                on.add(t)
            else:
                others.append(other)
            if me[POWER_AT] == 0 and other[POWER_AT] == 0 and other[STATE_AT] == 0:
                cell = table[tuple(cooling(other, k) for k in ("dash", "gun", "push"))]
                cell[0] += is_setup
                cell[1] += 1
        for t, after in zip(times, times[1:]):
            if after != t + 1:
                continue
            was, now = ticks[(game, t)]["f"][1 - winner], ticks[(game, after)]["f"][1 - winner]
            for name in ("dash", "gun", "push"):
                if cooling(was, name) or now[WAIT_AT[name]] < FULL_WAIT[name] - 1:
                    continue
                used[name] += 1
                first = next((u for u in range(after, after + FULL_WAIT[name] - 1) if u in on), None)
                if first is not None and t not in on:
                    followed[name].append(first - t)
    return len(by_game), begun, others, table, used, followed


def show(title, games, begun, others, table, used, followed):
    print(f"\n{title}: {len(begun)} setups begun in {games} games, {len(others)} turns in sight without one")
    for name in FULL_WAIT:
        ago = [a for a in (used_ago(f, name) for f in begun) if a is not None]
        share, usual = percent(len(ago), len(begun)), percent(sum(used_ago(f, name) is not None for f in others), len(others))
        middle = statistics.median(ago) if ago else "-"
        print(f"  the loser had used its {name:5}: {share:3.0f}% ({usual:.0f}% of other turns), {middle} ticks before in the middle")
    print("  turns that are a setup, nobody powered, by what the other one has cooling:")
    for (dash, gun, push), (setups, turns) in sorted(table.items()):
        what = ", ".join(n for n, c in (("dash", dash), ("gun", gun), ("push", push)) if c) or "nothing"
        print(f"    {what:16} {percent(setups, turns):5.1f}% of {turns}")
    for name, n in used.items():
        after = followed[name]
        middle = statistics.median(after) if after else "-"
        print(f"  {name} used {n / games:.1f} times a game, a setup against it before it is back: {percent(len(after), n):.1f}%, after {middle} ticks")


def main():
    ticks_file, key_files, *answers = sys.argv[1:]
    ticks, _, ends = load(ticks_file)
    worths = read_worths(key_files.split(","), answers)
    for songbird_wins, title in ((True, "songbird over us"), (False, "we over songbird")):
        show(title, *count(ticks, ends, worths, songbird_wins))


if __name__ == "__main__":
    main()
