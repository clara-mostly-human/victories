"""train.py ROWS[,ROWS..] OUT [--rounds 800] [--leaves 255] [--rate .08] [--share .35] [--least 400] [--lesson NPY]: what a position brings, a mean of the hp (ours less theirs)
after 12 and after 24 ticks, learned from the turns in sight of played games (ROWS: `patterns TABLES games LIST ROWS`, or `own` for the blind self-play). A tenth of the games of
each file is kept for the check. --lesson: numbers to learn instead. OUT: LightGBM's trees; pack.py makes the bot's file of them."""
import argparse, time
import lightgbm as lgb, numpy as np

WIDE = 90
p = argparse.ArgumentParser()
p.add_argument("rows"), p.add_argument("out"), p.add_argument("--lesson")
for name, kind, usual in [("rounds", int, 800), ("leaves", int, 255), ("rate", float, 0.08), ("share", float, 0.35), ("least", int, 400), ("threads", int, 4)]:
    p.add_argument("--" + name, type=kind, default=usual)
a = p.parse_args()
files, Xs, ys, checks = a.rows.split(","), [], [], []
for f in files:
    rows = np.memmap(f, dtype=np.float32, mode="r")
    rows = rows[: len(rows) // WIDE * WIDE].reshape(-1, WIDE)
    game, y = np.asarray(rows[:, 0]).astype(int), (np.asarray(rows[:, 2]) + np.asarray(rows[:, 3])) / 2
    n = min(81, np.where(rows[::97, 4:].any(0))[0].max() + 1)  # (behind them what came of it)
    kept = game % 10 == 0
    lesson = np.load(a.lesson) if a.lesson else y
    Xs.append(np.asarray(rows[:, 4 : 4 + n])[~kept]), ys.append(lesson[~kept])
    some = np.where(kept)[0]
    checks.append((np.asarray(rows[:, 4 : 4 + n][some[:: max(1, len(some) // 150000)]]), lesson[some[:: max(1, len(some) // 150000)]]))
    X, y = checks[-1]
    tables = X[:, n - 8 : n - 4].sum(1) - X[:, n - 4 :].sum(1)
    print(f"{f}: {len(rows)} rows of {len(set(game))} games, {n} numbers, hp +-{y.std():.1f}; our tables r {np.corrcoef(tables, y)[0, 1]:.3f}", flush=True)
t0 = time.time()
how = dict(objective="l2", learning_rate=a.rate, num_leaves=a.leaves, min_data_in_leaf=a.least, feature_fraction=0.6, bagging_fraction=a.share, bagging_freq=1, max_bin=127, num_threads=a.threads, verbose=-1, lambda_l2=20)
data = lgb.Dataset(np.concatenate(Xs) if len(Xs) > 1 else Xs[0], np.concatenate(ys), params=how).construct()
Xs.clear()
rs = lambda m: ", ".join(f"{np.corrcoef(m.predict(X), y)[0, 1]:.4f}" for X, y in checks)
said = lambda env: (env.iteration + 1) % 200 == 0 and print(env.iteration + 1, f"trees, r {rs(env.model)}; {time.time() - t0:.0f} s", flush=True)
m = lgb.train(how, data, a.rounds, callbacks=[said])
m.save_model(a.out)
print(f"done, {time.time() - t0:.0f} s")
