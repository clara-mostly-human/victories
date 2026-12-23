"""What playing our own setups right would have been worth, in real hp.

A side in a setup of its own gives up 5 hp or more by its step, dash or stand (exact, 4 ticks ahead): what came of it 5 to 30 ticks later,
against the turns where it chose right in a setup that asks for the same first move? Errors by drawing the games again.

    python3 cash_in.py        (reads what steps.py reads)
"""
import collections
import glob
import json
import random

from steps import E, H, K, N, T, key, price, sb

AFTER = (5, 10, 20, 30)
WRONG, RIGHT = 5, 1  # gave up at least, at most
ATTACK = {"ranged": "shot", "repulsor": "push", "frostburst": "frost", None: "nothing"}
STUNNED_AT, DASH_AT = 3, 6  # places in a fighter's line


def first_moves():
    """Position -> the likeliest first move of both sides' best mixes, for positions worth about 12 hp and up."""
    moves = {}
    for path in glob.glob("r4/a--00set*") + glob.glob("res/a--00set5h*"):
        for line in open(path):
            try:
                v = json.loads(line)
            except json.JSONDecodeError:  # a solver that was stopped leaves half a line
                continue
            solved = [r for r in v["rows"] if "worth" in r and "ours" in r]
            if solved and abs(solved[-1]["worth"]) >= 9:
                moves[K[v["g"]]] = tuple(likeliest(solved[-1][side]) for side in ("ours", "theirs"))
    return moves


def likeliest(mix):
    share = collections.Counter()
    for turn, weight in mix:
        walk = "dash" if "dash" in turn else "step" if "move" in turn else "stand"
        share[f"{walk}, {ATTACK[(turn.get('attack') or {}).get('name')]}"] += weight
    return share.most_common(1)[0][0]


def asked_for(moves, fighters, seat):
    a, b = fighters
    ka, kb = key(a, b, N), key(b, a, N)
    both = moves.get(min(ka, kb))
    return both and both[0 if seat == (0 if ka <= kb else 1) else 1]


def turns_in_setups(songbird, least, most, moves):
    """Game -> (kind, played wrong, played right, real hp after each of AFTER). A wrong turn soon after another isn't counted again."""
    out, last_wrong, tries, priced = collections.defaultdict(list), {}, 0, 0
    for (game, t), tick in sorted(T.items(), key=lambda x: x[0]):
        if not tick["saw"]:
            continue
        seat = sb(E[game]) if songbird else 1 - sb(E[game])
        me = tick["f"][seat]
        if me[STUNNED_AT]:
            continue
        tries += 1
        p = price(game, t, seat)
        if p is None:
            continue
        priced += 1
        gave_up, worth, _ = p
        if not least <= worth < most:
            continue
        wrong = gave_up >= WRONG
        if wrong:
            again = t - last_wrong.get(game, -99) <= 6
            last_wrong[game] = t
            if again:
                continue
        kind = (me[DASH_AT] == 0, asked_for(moves, tick["f"], seat) if worth >= 11.9 else None)
        hp = [sum(h["hp"] * (1 if h["by"] - 1 == seat else -1) for h in H[game] if h["by"] and t <= h["at"] < t + n) for n in AFTER]
        out[game].append((kind, wrong, gave_up < RIGHT, hp))
    return out, priced / tries


def worth_of_right(turns, games, priced):
    """Real hp a game that playing the wrong ones right would bring, kind by kind; and how many wrong ones a game."""
    wrong, right = collections.defaultdict(list), collections.defaultdict(list)
    for game in games:
        for kind, was_wrong, was_right, hp in turns.get(game, ()):
            if was_wrong:
                wrong[kind].append(hp)
            elif was_right:
                right[kind].append(hp)
    total, n = [0.0] * len(AFTER), 0
    for kind, w in wrong.items():
        r = right.get(kind, ())
        if len(r) < 5:
            continue
        n += len(w)
        for i in range(len(AFTER)):
            total[i] += len(w) * (sum(x[i] for x in r) / len(r) - sum(x[i] for x in w) / len(w))
    return [x / len(games) / priced for x in total] + [n / len(games) / priced]


def main():
    moves, games = first_moves(), list(E)
    for songbird in (True, False):
        for least, most, name in ((11.9, 99, "12+"), (4.9, 11.9, "5 to 12")):
            turns, priced = turns_in_setups(songbird, least, most, moves)
            found = worth_of_right(turns, games, priced)
            random.seed(3)
            again = [worth_of_right(turns, random.choices(games, k=len(games)), priced) for _ in range(300)]
            error = [1.96 * (sum((x[i] - sum(y[i] for y in again) / 300) ** 2 for x in again) / 300) ** 0.5 for i in range(len(AFTER))]
            after = ", ".join(f"{n}: {found[i]:.1f} ±{error[i]:.1f}" for i, n in enumerate(AFTER))
            print(f"{'songbird' if songbird else 'we':8} {name:8} played wrong {found[-1]:.2f} times a game; right would bring, hp a game after ticks {after}")


if __name__ == "__main__":
    main()
