"""kills.py ROWS WIN OUT.npy: what to learn in place of hp: how much nearer to winning a position brought us in 12 and in 24 ticks, in hp as they count there.
A kill is the win and dying the loss, and near them a hp counts more (Mike: "a kill counts as winning, penalize dying the same"). WIN: LightGBM's trees for the odds of winning by our hp,
theirs and the tick (made from ROWS if there are none yet). The hp there: the mean of what our next 12 and theirs change in the odds."""
import os, sys, lightgbm as lgb, numpy as np

W = 90
rows = np.memmap(sys.argv[1], dtype=np.float32, mode="r")
rows = rows[: len(rows) // W * W].reshape(-1, W)
get = lambda k: np.asarray(rows[:, k])
tick, us, them, us12, them12, us24, them24, won = (get(k) for k in (1, 4 + 31, 4 + 41, 85, 86, 87, 88, 89))
if not os.path.exists(sys.argv[2]):
    some = np.arange(len(rows)) % 5 == 0
    x = np.stack([us, them, tick], 1)[some]
    how = dict(objective="cross_entropy", learning_rate=0.1, num_leaves=31, min_data_in_leaf=2000, num_threads=4, verbose=-1, max_bin=255, monotone_constraints=[1, -1, 0])
    lgb.train(how, lgb.Dataset(x, (won[some] + 1) / 2), 150).save_model(sys.argv[2])
m = lgb.Booster(model_file=sys.argv[2])
hp = np.arange(131)
g = np.stack(np.meshgrid(hp, hp, np.arange(0, 601, 20), indexing="ij"), -1)
odds = m.predict(g.reshape(-1, 3).astype("f4"), num_threads=4).reshape(131, 131, 31)
odds = (odds + 1 - odds.transpose(1, 0, 2)) / 2
odds[0], odds[:, 0], odds[0, 0] = 0, 1, 0.5
i = lambda a: np.clip(np.nan_to_num(a), 0, 130).astype(int)
t = np.clip(tick / 20, 0, 30).astype(int)
now, u, v = odds[i(us), i(them), t], i(us), i(them)
unit = np.maximum((odds[u, np.maximum(v - 12, 0), t] - odds[np.maximum(u - 12, 0), v, t]) / 24, 0.0025)
y = np.clip((odds[i(us12), i(them12), t] / 2 + odds[i(us24), i(them24), t] / 2 - now) / unit, -80, 80)
plain = ((us12 - them12 + us24 - them24) / 2 - us + them)
print("spread %.1f, of plain hp %.1f, r %.3f; mean %.2f" % (y.std(), plain.std(), np.corrcoef(y, plain)[0, 1], y.mean()))
for a, b in ((100, 100), (60, 60), (24, 24), (12, 12), (60, 12), (12, 60)):
    print("we %3d they %3d: a hp is %.4f of the odds; a kill now %+.0f hp, dying %+.0f" % (a, b, (odds[a, max(b - 12, 0), 15] - odds[max(a - 12, 0), b, 15]) / 24, *((x - odds[a, b, 15]) / max((odds[a, max(b - 12, 0), 15] - odds[max(a - 12, 0), b, 15]) / 24, 0.0025) for x in (1, 0))))
np.save(sys.argv[3], y.astype(np.float32))
