"""ens.py TEST.bin[,TEST.bin] NET[+NET...]...: loss of the shares and the score on unseen lessons, for single networks and for several whose shares are averaged; on the processor"""
import sys, json, numpy as np, mlx.core as mx
if not __import__("os").environ.get("GPU"): mx.set_default_device(mx.cpu)
IN, C, PAD = 643, 68, 128; act = lambda z: z / (1 + mx.abs(z)); rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
r = np.concatenate([np.fromfile(f, dtype=rec) for f in sys.argv[1].split(",")]); n = len(r); memo = {}
pi = r["pol"].reshape(2 * n, C).astype(np.float64); s = pi.sum(-1); on = s > 0; pi = pi / np.maximum(s, 1)[:, None]; T = r["t"].astype(np.float64); H = -(pi * np.log(np.maximum(pi, 1e-12))).sum(-1)[on].sum() / n
def net(f):
    if f in memo: return memo[f]
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []; L, G = [], []
    for q in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(q)); P.append(mx.array(w[at:at + k].reshape(q))); at += k
    for a in range(0, n, 4096):
        q = r[a:a + 4096]; m = len(q); x = mx.zeros((2 * m, IN)).at[mx.arange(2 * m)[:, None], mx.array(q["v"]["i"].reshape(2 * m, PAD).astype(np.int32))].add(mx.array(q["v"]["x"].reshape(2 * m, PAD).astype(np.float32)))
        h = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); g = (h @ P[4] + P[5]).reshape(m, 2); G.append(np.array(g[:, 0] - g[:, 1])); L.append(np.array(mx.softmax(mx.where(mx.array(q["legal"].reshape(2 * m, C) > 0), h @ P[6] + P[7], -1e9), -1)))
    memo[f] = np.concatenate(L).astype(np.float64), np.concatenate(G).astype(np.float64); return memo[f]
print(f"{n} positions; the lessons' own spread (the least any network can reach) {H:.4f}")
for a in sys.argv[2:]:
    q = [net(f) for f in a.split("+")]; p = sum(x[0] for x in q) / len(q); g = sum(x[1] for x in q) / len(q)
    print(f"moves loss {-(pi * np.log(np.maximum(p, 1e-9))).sum(-1)[on].sum() / n:.4f}, score loss {(np.logaddexp(0, g) - T * g).mean():.4f}  {' + '.join('/'.join(f.split('/')[-2:]) for f in a.split('+'))}", flush=True)
