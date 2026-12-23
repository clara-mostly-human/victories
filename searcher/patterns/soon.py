"""soon.py ROWS SOON OUT: lessons for train.py from what a turn brought within 6 ticks (`patterns TABLES soon LIST SOON`), in the order of ROWS (`patterns TABLES games LIST ROWS`):
OUT6.npy the hp after 6 ticks, OUT-late.npy what came from then on (the mean of the hp after 12 and after 24 ticks less those). On 27,571 ladder games the spread is
10.3 after 3 ticks, 13.9 after 6, 18.5 for the lesson of train.py and 14.2 for the late part."""
import sys, numpy as np
a = np.memmap(sys.argv[1], dtype=np.float32, mode="r"); a = a[: len(a) // 90 * 90].reshape(-1, 90)
s = np.fromfile(sys.argv[2], dtype=np.float32).reshape(-1, 6)
g, t = np.asarray(a[:, 0]).astype(np.int64), np.asarray(a[:, 1]).astype(np.int64)
# (the two sides of a turn follow each other)
side = np.arange(len(g)) % 2
assert (g[::2] == g[1::2]).all() and (t[::2] == t[1::2]).all()
key, had = (g * 1000 + t) * 2 + side, (s[:, 0].astype(np.int64) * 1000 + s[:, 1].astype(np.int64)) * 2 + s[:, 2].astype(np.int64)
order = np.argsort(had); at = order[np.searchsorted(had[order], key)]
assert (had[at] == key).all()
six = s[at, 5]; y = (np.asarray(a[:, 2]) + np.asarray(a[:, 3])) / 2
np.save(sys.argv[3] + "6.npy", six), np.save(sys.argv[3] + "3.npy", s[at, 4]), np.save(sys.argv[3] + "-late.npy", y - six)
print(len(six), "rows; spread after 3, after 6, of the lesson, of the late part:", *(round(float(v.std()), 2) for v in (s[at, 4], six, y, y - six)))
