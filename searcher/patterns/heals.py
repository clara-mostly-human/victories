"""heals.py ROWS OUT [HP]: who gets the next heal, learned from the rows of `patterns TABLES heals`, as the table that `engine/src/heals.rs` reads (hp, ours less theirs, in quarters).
HP: for the power pads (`--power 1`), what the power-up is worth to who has it."""
import sys, numpy as np, lightgbm as lgb

CLOCKS = [*range(0, 41, 2), 50, 60]
MISSED = [0, 8, 16, 24, 32, 48, 64, 96]
FOOT = 31
AFTER = 40  # turns after the pad is there in which it counts

a = np.fromfile(sys.argv[1], dtype='f4')
a = a[:len(a) // 24 * 24].reshape(-1, 24)
a = a[a[:, 16] >= (2 if len(sys.argv) > 3 else 8)]  # (still in the zone when it is there)
b = a.copy()
b[:, 3:8], b[:, 8:13], b[:, 17] = a[:, 8:13], a[:, 3:8], -a[:, 17]
a = np.concatenate([a, b])
x = np.stack([np.minimum(a[:, 15], 60), np.minimum(a[:, 3], FOOT - 1), np.minimum(a[:, 8], FOOT - 1), np.minimum(130 - a[:, 5], 96), np.minimum(130 - a[:, 10], 96)], 1)
y = a[:, 17] * (float(sys.argv[3]) if len(sys.argv) > 3 else a[:, 19]) * (a[:, 18] <= a[:, 15] + AFTER)
kept = a[:, 0] % 5 == 0
how = dict(objective='l2', learning_rate=.05, num_leaves=31, min_data_in_leaf=8000, num_threads=4, verbose=-1, max_bin=127, monotone_constraints=[0, -1, 1, 0, 0], bagging_fraction=.5, bagging_freq=1, seed=1)
m = lgb.train(how, lgb.Dataset(x[~kept], y[~kept]), 200)
said = m.predict(x[kept])
print('r %.4f; 1 hp said = %.2f hp' % (np.corrcoef(said, y[kept])[0, 1], (said * y[kept]).sum() / (said ** 2).sum()))
g = np.stack(np.meshgrid(CLOCKS, MISSED, MISSED, range(FOOT), range(FOOT), indexing='ij'), -1).reshape(-1, 5)
t = m.predict(g[:, [0, 3, 4, 1, 2]].astype('f4')).reshape(len(CLOCKS), len(MISSED), len(MISSED), FOOT, FOOT)
t = (t - t.transpose(0, 2, 1, 4, 3)) / 2
np.clip(np.round(t * 4), -127, 127).astype('i1').tofile(sys.argv[2])
for c in (0, 8, 16, 24, 40):
    print('there in %2d, both miss 40, they 10 turns off, we 0 to 24:' % c, *('%+.1f' % t[CLOCKS.index(c), 5, 5, d, 10] for d in range(0, 25, 3)))
