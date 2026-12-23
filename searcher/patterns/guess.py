"""guess.py OUT TODAY TODAY.list LADDER: what a side in sight does this very turn, learned from its turns in played games.

TODAY, LADDER: rows of 90 numbers (`patterns TABLES moves LIST ROWS`), from games of our three layers (named A) against today's bot and from the ladder; TODAY.list: the games of TODAY.
Of TODAY only the other side's turns are learned from. Every tenth game is held out and the model is checked on it. Writes OUT-weapon.txt (none, frost, gun, push), OUT-go.txt (the 17
moves, by the weapon) and OUT-aim.txt (by both: at the tile the other is on after that move of its, 17: at none of them); guesspack.py makes MAP.guess of them."""
import argparse, json, time
import lightgbm as lgb, numpy as np

ROW, LOOK = 90, slice(4, 85)
GAME, GO, ATTACK, HABIT_ODDS, HABIT_FIRST, WAYS, SIDE = 0, 2, 3, 85, 86, 88, 89
NONE = 17

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument("out"), p.add_argument("today"), p.add_argument("games"), p.add_argument("ladder")
p.add_argument("--rounds", type=int, default=60)
p.add_argument("--today-weight", type=float, default=3)
p.add_argument("--threads", type=int, default=4)
p.add_argument("--which", default="weapon,go,aim")
a = p.parse_args()


def rows(path):
    v = np.fromfile(path, dtype=np.float32)
    return v[: len(v) // ROW * ROW].reshape(-1, ROW)


today, ladder = rows(a.today), rows(a.ladder)
games = open(a.games).read().split("\n")
ours = {k: [b["name"] for b in json.loads(open(games[k]).readline())["bots"]].index("A") for k in np.unique(today[:, GAME].astype(int))}
today = today[np.array([ours[int(k)] for k in today[:, GAME]]) != today[:, SIDE]]
print(f"{len(today)} turns of today's bot, {len(ladder)} of the ladder", flush=True)

d = np.concatenate([today, ladder])
source = np.r_[np.zeros(len(today)), np.ones(len(ladder))]
weight, held = np.where(source == 0, a.today_weight, 1.0), d[:, GAME].astype(int) % 10 == 0
look, go, attack = d[:, LOOK], d[:, GO].astype(int), d[:, ATTACK].astype(int)
weapon, aim = np.where(attack < 0, 0, attack % 10 + 1), np.where(attack < 0, NONE, attack // 10)
began = time.time()


def fit(name, x, y, answers, of):
    how = dict(objective="multiclass", num_class=answers, learning_rate=0.1, num_leaves=31, min_data_in_leaf=80, feature_fraction=0.4, bagging_fraction=0.7, bagging_freq=1,
               num_threads=a.threads, verbosity=-1, max_bin=127, lambda_l2=5)
    m = lgb.train(how, lgb.Dataset(x[of & ~held], y[of & ~held], weight=weight[of & ~held]), a.rounds)
    m.save_model(f"{a.out}-{name}.txt")
    for k, whose in enumerate(("today", "ladder")):
        check = of & held & (source == k)
        if check.sum() < 50:
            continue
        odds, really = m.predict(x[check], num_threads=a.threads), y[check]
        shares = np.bincount(y[of & ~held & (source == k)], minlength=answers) + 1.0
        said = f"log loss {-np.log(np.maximum(odds[np.arange(len(really)), really], 1e-6)).mean():.3f}, by the shares alone {-np.log(shares / shares.sum())[really].mean():.3f}"
        habits = f"; habits {-np.log(np.maximum(d[check, HABIT_ODDS], 1e-4)).mean():.3f}, right in {100 * (d[check, HABIT_FIRST] == really).mean():.1f}%" if name == "go" else ""
        print(f"{name:6} {whose:6} {len(really):6} turns: {said}, right in {100 * (odds.argmax(1) == really).mean():.1f}%{habits}; {time.time() - began:.0f} s", flush=True)


wanted = a.which.split(",")
if "weapon" in wanted:
    fit("weapon", look, weapon, 4, np.ones(len(d), bool))
if "go" in wanted:
    fit("go", np.column_stack([look, weapon]).astype(np.float32), go, 17, d[:, WAYS] > 1)
if "aim" in wanted:
    fit("aim", np.column_stack([look, weapon, go]).astype(np.float32), aim, 18, (weapon == 1) | (weapon == 2))
