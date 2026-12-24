"""where.py OLD NET...: on 820 unseen columns games, by kind of position (in sight or not, near or far): how much worse a net foretells the result
than OLD, how far its score moved, and how much worse its shares fit the search's. d: change of log loss x 1000 (by game)."""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(4 << 30); IN, C, PAD = 643, 68, 128; D = "data/val/"
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
r = np.memmap(D + "col-m0/test.bin", dtype=rec, mode="r"); T = np.array(r["t"]); Q = np.array(np.memmap(D + "col-m1/test.bin", dtype=rec, mode="r")["t"]); act = lambda z: z / (1 + mx.abs(z))
K = np.fromfile(D + "col-kind.i32", dtype="<i4").reshape(-1, 4); n = np.array([int(l.split()[0]) for l in open(D + "col-games.txt")]); g = np.repeat(np.arange(len(n)), n); assert len(K) == len(T) == len(g)
near, see = K[:, 2] <= 6, K[:, 1] > 0; B = [("all", near | True), ("sight, 6 or nearer", see & near), ("sight, farther", see & ~near), ("hidden, 6 or nearer", ~see & near), ("hidden, farther", ~see & ~near)]
ll = lambda l: np.logaddexp(0, l) - T * l
def run(f):
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []; L, M = [], []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    for a in range(0, len(r), 8192):
        q = np.array(r[a:a + 8192]); m = len(q); x = mx.zeros((2 * m, IN)).at[mx.arange(2 * m)[:, None], mx.array(q["v"]["i"].reshape(2 * m, PAD).astype(np.int32))].add(mx.array(q["v"]["x"].reshape(2 * m, PAD).astype(np.float32)))
        h = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); o = (h @ P[4] + P[5]).reshape(m, 2); L.append(np.array(o[:, 0] - o[:, 1]))
        pi = q["pol"].reshape(2 * m, C).astype(np.float32); s = pi.sum(-1, keepdims=True); pi = mx.array(pi / np.maximum(s, 1)); z = mx.where(mx.array(q["legal"].reshape(2 * m, C) > 0), h @ P[6] + P[7], -1e9); z = z - mx.logsumexp(z, -1, keepdims=True)
        M.append(np.array(-(pi * z).sum(-1)).reshape(m, 2).sum(-1))
    return np.concatenate(L), np.concatenate(M)
def pm(d, b): m = d[b].mean(); c = np.bincount(g[b], d[b] - m, len(n)); return f"{1000 * m:+6.1f} +- {1960 * np.sqrt((c ** 2).sum()) / b.sum():.1f}"
l0, m0 = run(sys.argv[1]); p0 = 1 / (1 + np.exp(-l0)); lead = np.sign(K[:, 3])
for k, b in B: print(f"{k:20} {100 * b.mean():5.1f}% of positions; log loss of the result {ll(l0)[b].mean():.4f}, shares' loss {m0[b].mean():.4f}; the side ahead in hp: scored {np.where(lead > 0, p0, 1 - p0)[b & (lead != 0)].mean():.4f}, search {np.where(lead > 0, Q, 1 - Q)[b & (lead != 0)].mean():.4f}, truth {np.where(lead > 0, T, 1 - T)[b & (lead != 0)].mean():.4f}")
for f in sys.argv[2:]:
    l, m = run(f); p = 1 / (1 + np.exp(-l)); print("/".join(f.split("/")[-2:]))
    for k, b in B:
        s = (l0[b] * l[b]).sum() / (l0[b] ** 2).sum(); u = b & (lead != 0)
        print(f"  {k:20} result d {pm(ll(l) - ll(l0), b)}; shares d {pm(m - m0, b)}; score: {s:.2f} times the old one plus {np.sqrt(((l - s * l0)[b] ** 2).mean()):.3f} of its own (old one's size {np.sqrt((l0[b] ** 2).mean()):.3f}); the side ahead {np.where(lead > 0, p, 1 - p)[u].mean():.4f}", flush=True)
