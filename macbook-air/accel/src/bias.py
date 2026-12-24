"""bias.py DIR NET...: whole unseen games (src/laygames.sh): the score's loss on the game's end by sight and distance, and beside it what the search's own value reaches; no comparison, so
sets of games can be laid side by side"""
import sys, json, glob, numpy as np, mlx.core as mx
mx.set_memory_limit(4 << 30); IN, C, PAD = 643, 68, 128; act = lambda z: z / (1 + mx.abs(z))
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
F = sorted(f[:-4] for f in glob.glob(sys.argv[1] + "/*.txt")); R = [np.memmap(f + ".z/test.bin", dtype=rec, mode="r") for f in F]; T = np.concatenate([np.array(r["t"]) for r in R])
Q = np.concatenate([np.array(np.memmap(f + ".q/test.bin", dtype=rec, mode="r")["t"]) for f in F]).clip(1e-4, 1 - 1e-4); K = np.concatenate([np.fromfile(f + ".i32", dtype="<i4").reshape(-1, 4) for f in F]); assert len(K) == len(T) == len(Q)
n = np.array([int(l.split()[0]) for f in F for l in open(f + ".txt")]); see, d = K[:, 1] > 0, K[:, 2]; ll = lambda l, t: np.logaddexp(0, l) - t * l; H = -(Q * np.log(Q) + (1 - Q) * np.log(1 - Q))
B = [("all", d >= 0), ("in sight", see), ("out of sight, up to 4", ~see & (d <= 4)), ("out of sight, 5 to 7", ~see & (d > 4) & (d <= 7)), ("out of sight, farther", ~see & (d > 7))]
print(f"{sys.argv[1]}: {len(n)} games, {len(T)} positions"); lq = np.log(Q / (1 - Q))
for f in sys.argv[2:]:
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []; L = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    for r in R:
        for a in range(0, len(r), 8192):
            q = np.array(r[a:a + 8192]["v"]); m = len(q); x = mx.zeros((2 * m, IN)).at[mx.arange(2 * m)[:, None], mx.array(q["i"].reshape(2 * m, PAD).astype(np.int32))].add(mx.array(q["x"].reshape(2 * m, PAD).astype(np.float32)))
            o = (act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[4] + P[5]).reshape(m, 2); L.append(np.array(o[:, 0] - o[:, 1]))
    l = np.concatenate(L); print("  " + "/".join(f.split("/")[-2:]))
    for k, b in B:
        if b.sum() > 100: print(f"    {k:24} {100 * b.mean():5.1f}%  end {ll(l, T)[b].mean():.4f} (search {ll(lq, T)[b].mean():.4f}); above the search's value {1000 * (ll(l, Q) - H)[b].mean():6.2f}; distance to it {np.sqrt(((l - lq)[b] ** 2).mean()):.3f}")
