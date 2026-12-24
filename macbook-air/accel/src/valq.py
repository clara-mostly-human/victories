"""valq.py END.bin SEARCH.bin GAMES.txt NET...: how well networks foretell the result of games never taught (log loss against the end of
the game, margins by game), beside the 3,200-line search's own value; and how far their value is from the search's"""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(4 << 30); IN, C, PAD = 643, 68, 128
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
r = np.memmap(sys.argv[1], dtype=rec, mode="r"); T = np.array(r["t"]); Q = np.array(np.memmap(sys.argv[2], dtype=rec, mode="r")["t"]); act = lambda z: z / (1 + mx.abs(z))
n = np.array([int(l.split()[0]) for l in open(sys.argv[3])]); g = np.repeat(np.arange(len(n)), n); assert len(g) == len(T); left = np.concatenate([np.arange(k)[::-1] for k in n])
ll = lambda p: -(T * np.log(np.clip(p, 1e-4, 1)) + (1 - T) * np.log(np.clip(1 - p, 1e-4, 1)))
def pm(d): m = d.mean(); c = np.bincount(g, d - m); return f"{m:+.4f} +- {1.96 * np.sqrt((c ** 2).sum()) / len(d):.4f}"
base = None; print(f"{len(n)} games, {len(T)} positions; the search's own value: log loss {ll(Q).mean():.4f}")
for f in sys.argv[4:]:
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    V = []
    for a in range(0, len(r), 8192):
        q = np.array(r[a:a + 8192]); m = len(q); z = mx.zeros((2 * m, IN)); x = z.at[mx.arange(2 * m)[:, None], mx.array(q["v"]["i"].reshape(2 * m, PAD).astype(np.int32))].add(mx.array(q["v"]["x"].reshape(2 * m, PAD).astype(np.float32)))
        o = (act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[4] + P[5]).reshape(m, 2); V.append(np.array(mx.sigmoid(o[:, 0] - o[:, 1])))
    v = np.concatenate(V); l = ll(v); base = l if base is None else base
    print(f"{'/'.join(f.split('/')[-2:]):30} log loss {l.mean():.4f}, to the first {pm(l - base)}, to the search {pm(l - ll(Q))}; from the search's value: mean {abs(v - Q).mean():.4f}, root mean square {np.sqrt(((v - Q) ** 2).mean()):.4f}; bias {(v-Q).mean():+.4f}; stretched best at {min((ll(1/(1+np.exp(-k*np.log(np.clip(v,1e-5,1-1e-5)/np.clip(1-v,1e-5,1))))).mean(), k) for k in np.arange(0.7,1.5,0.05))[1]:.2f}", flush=True)
