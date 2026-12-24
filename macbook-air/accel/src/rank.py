"""rank.py AFTER NET...: does a network's score tell good turns from bad ones? (netbench after: solved positions, a tick after each turn)
In each solved position and side: how often a good turn's score stands above a bad one's (50% is a coin), how far they are apart, and how often
the turn with the best score is a bad one. Margins by game. NET may be A.json, or A.json+B*B.json: A's score with B parts of B's added."""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(4 << 30); IN, C, PAD = 643, 68, 128
R = np.memmap(sys.argv[1] + ".bin", dtype=[("i", "<u2", (2, 1)), ], mode="r") if 0 else np.fromfile(sys.argv[1] + ".bin", dtype=np.uint8).reshape(-1, 2, 512)
M = np.fromfile(sys.argv[1] + ".meta", dtype="<i4").reshape(-1, 8); T = [l.split() for l in open(sys.argv[1] + ".txt")]
gid = np.unique([t[0] for t in T], return_inverse=True)[1]; act = lambda z: z / (1 + mx.abs(z)); I = R[:, :, :256].copy().view("<u2").astype(np.int32); X = R[:, :, 256:].copy().view("<f2").astype(np.float32)
def logit(f):
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    V = []
    for a in range(0, len(I), 8192):
        n = len(I[a:a + 8192]); x = mx.zeros((2 * n, IN)).at[mx.arange(2 * n)[:, None], mx.array(I[a:a + 8192].reshape(2 * n, PAD))].add(mx.array(X[a:a + 8192].reshape(2 * n, PAD)))
        o = (act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[4] + P[5]).reshape(n, 2); V.append(np.array(o[:, 0] - o[:, 1]))
    return np.concatenate(V)
def grade(name, v):
    # v: chance to win, side's view, a record; -> a turn's: mean over the other side's mix
    key = M[:, 0].astype(np.int64) << 32 | M[:, 2]; u, k = np.unique(key, return_inverse=True); p = M[:, 4] / 1e6
    t = np.bincount(k, v * p) / np.bincount(k, p); good = np.zeros(len(u)); good[k] = M[:, 3]; pos = (u >> 32).astype(int); q = []
    for i in range(len(T)):
        a = pos == i if 0 else slice(*np.searchsorted(pos, [i, i + 1])); g, b = t[a][good[a] > 0], t[a][good[a] == 0]
        d = g[:, None] - b[None]; q.append(((d > 1e-7).mean() + 0.5 * (abs(d) <= 1e-7).mean(), g.mean() - b.mean(), g.max() < b.max(), max(0, b.max() - g.max())))
    q = np.array(q, float); se = lambda x: 1.96 * np.sqrt((np.bincount(gid, x - x.mean()) ** 2).sum()) / len(x)
    print(f"{name:34} good above bad {100*q[:,0].mean():.1f}% +- {100*se(q[:,0]):.1f}; apart {q[:,1].mean():.4f}; best is a bad one {100*q[:,2].mean():.1f}% +- {100*se(q[:,2]):.1f}", flush=True); return q
side = np.where(M[:, 1] == 0, 1, -1); print(f"{len(T)} sides, {len(set(t[0] for t in T))} games")
def fin(l): v = 1 / (1 + np.exp(-side * l)); return np.where(M[:, 7] == 9, v, (M[:, 7] + 1) / 2)
grade("hp difference a tick later", 0.5 + M[:, 6] / 400)
for f in sys.argv[2:]:
    l = 0
    for part in f.split("+"): c, g = part.split("*") if "*" in part else (1, part); l = l + float(c) * logit(g)
    grade("/".join(f.split("/")[-2:]) if "+" not in f else f[-34:], fin(l))
