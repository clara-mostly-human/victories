"""choice.py ROWS OUT [--rounds 500] [--leaves 127] [--rate .1] [--share .5] [--threads 4]: which of its turns the winner of a game chose (ROWS: `patterns TABLES turns LIST ROWS`), by the
position after each: the odds of a turn go with e to the power of what the trees say. A tenth of the turns is kept for the check."""
import argparse, time
import lightgbm as lgb, numpy as np

WIDE = 90
p = argparse.ArgumentParser()
p.add_argument("rows"), p.add_argument("out")
for name, kind, usual in [("rounds", int, 500), ("leaves", int, 127), ("rate", float, 0.1), ("share", float, 0.5), ("least", int, 200), ("threads", int, 4)]:
    p.add_argument("--" + name, type=kind, default=usual)
a = p.parse_args()
rows = np.memmap(a.rows, dtype=np.float32, mode="r")
rows = rows[: len(rows) // WIDE * WIDE].reshape(-1, WIDE)
at = np.append(np.where(np.asarray(rows[:, 1]) == 1)[0], len(rows))
size = np.diff(at)
group = np.repeat(np.arange(len(size)), size)
kept = group % 10 == 0
# the hp of the tick itself is a number of the position too: it goes in front of the zone's
X, chosen, hp = np.asarray(rows[:, 4:85]), np.asarray(rows[:, 1]), np.asarray(rows[:, 2])
print(f"{len(size)} turns, {size.mean():.1f} to choose from", flush=True)


def odds(s, start):
    m = np.maximum.reduceat(s, start)
    e = np.exp(s - np.repeat(m, np.diff(np.append(start, len(s)))))
    return e / np.repeat(np.add.reduceat(e, start), np.diff(np.append(start, len(s))))


tr, te = ~kept, kept
starts = {k: np.append(0, np.cumsum(size[np.arange(len(size)) % 10 != 0 if k == "tr" else np.arange(len(size)) % 10 == 0]))[:-1] for k in ("tr", "te")}
y = {"tr": chosen[tr], "te": chosen[te]}


def lesson(s, data):
    q = odds(s, starts["tr"])
    return q - y["tr"], np.maximum(q * (1 - q), 1e-3)


t0 = time.time()
how = dict(objective=lesson, learning_rate=a.rate, num_leaves=a.leaves, min_data_in_leaf=a.least, min_sum_hessian_in_leaf=5, feature_fraction=0.6, bagging_fraction=a.share, bagging_freq=1, max_bin=127, num_threads=a.threads, verbose=-1, lambda_l2=5)
data = lgb.Dataset(X[tr], y["tr"], params={k: v for k, v in how.items() if k != "objective"}, init_score=hp[tr] * 0.0).construct()
Xt = X[te]


def said(env):
    if (env.iteration + 1) % 100 == 0:
        q = odds(env.model.predict(Xt, raw_score=True), starts["te"])
        n = np.add.reduceat(q * y["te"], starts["te"])
        best = np.maximum.reduceat(q, starts["te"]) == n
        print(env.iteration + 1, f"trees: the turn it chose has {np.exp(np.log(n).mean()):.3f} (by chance {np.exp(-np.log(np.diff(np.append(starts['te'], len(q)))).mean()):.3f}), is the likeliest in {best.mean():.3f}; {time.time() - t0:.0f} s", flush=True)


m = lgb.train(how, data, a.rounds, callbacks=[said])
m.save_model(a.out)
