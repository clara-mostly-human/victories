"""score.py DIR NET...: how well networks foretell the game's end (z) and the 3,200-line search's own value (q), on whole games none of them was taught. DIR holds, for every
lesson file, NAME.z (score target: the game's end), NAME.q (the search's value) and NAME.txt (a line a game). Differences from the first network, x 1000, with errors by game."""
import sys, json, glob, numpy as np, mlx.core as mx
mx.set_memory_limit(5 << 30); mx.set_cache_limit(1 << 30); IN, C, PAD = 643, 68, 128; act = lambda z: z / (1 + mx.abs(z))
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
F = sorted(f[:-4] for f in glob.glob(sys.argv[1] + "/*.txt")); R = [np.memmap(f + ".z/test.bin", dtype=rec, mode="r") for f in F]; T = np.concatenate([np.array(r["t"]) for r in R])
Q = np.concatenate([np.array(np.memmap(f + ".q/test.bin", dtype=rec, mode="r")["t"]) for f in F]).clip(1e-4, 1 - 1e-4); n = np.array([int(l.split()[0]) for f in F for l in open(f + ".txt")]); g = np.repeat(np.arange(len(n)), n); assert len(g) == len(T) == len(Q)
left = np.concatenate([np.arange(k)[::-1] for k in n])
def net(f):
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    return P
N = [net(f) for f in sys.argv[2:]]; L = [[] for _ in N]
for r in R:
    for a in range(0, len(r), 8192):
        q = np.array(r[a:a + 8192]["v"]); m = len(q); x = mx.zeros((2 * m, IN)).at[mx.arange(2 * m)[:, None], mx.array(q["i"].reshape(2 * m, PAD).astype(np.int32))].add(mx.array(q["x"].reshape(2 * m, PAD).astype(np.float32)))
        for P, l in zip(N, L): o = (act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[4] + P[5]).reshape(m, 2); l.append(np.array(o[:, 0] - o[:, 1]))
L = [np.concatenate(l) for l in L]; ll = lambda l, t: np.logaddexp(0, l) - t * l; H = -(Q * np.log(Q) + (1 - Q) * np.log(1 - Q))
def pm(d, b): m = d[b].mean(); c = np.bincount(g[b], d[b] - m, len(n)); return f"{1000 * m:+6.2f} +- {1960 * np.sqrt((c ** 2).sum()) / b.sum():.2f}"
B = [("all", left >= 0), ("last 40 ticks", left < 40), ("40 to 120 before the end", (left >= 40) & (left < 120)), ("earlier", left >= 120)]
if all(__import__("os").path.exists(f + ".i32") for f in F): # tick, in sight, tiles apart, hp difference
    K = np.concatenate([np.fromfile(f + ".i32", dtype="<i4").reshape(-1, 4) for f in F]); assert len(K) == len(T); see, near = K[:, 1] > 0, K[:, 2] <= 7
    B += [("in sight", see), ("out of sight, 7 or nearer", ~see & near), ("out of sight, farther", ~see & ~near)]
print(f"{len(n)} games, {len(T)} positions; the search's own value foretells the end with a loss of {ll(np.log(Q / (1 - Q)), T).mean():.4f}")
for f, l in zip(sys.argv[2:], L):
    print(f"{'/'.join(f.split('/')[-2:])}: the end {ll(l, T).mean():.4f}, the search's value {(ll(l, Q) - H).mean():.4f} above the least" + ("" if l is L[0] else "; against the first:"))
    if l is not L[0]:
        for k, b in B: print(f"   {k:26} end {pm(ll(l, T) - ll(L[0], T), b)}; search's value {pm(ll(l, Q) - ll(L[0], Q), b)}", flush=True)
