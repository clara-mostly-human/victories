"""peak.py DIR NET...: how peaked networks' shares are on unseen lessons (entropy, biggest share, weight under 2%), and how sure their scores are; beside the lessons' own.
Last: the temperature on the network's shares that fits the lessons best (above 1: the network is too sure of itself)"""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(3 << 30); IN, C, PAD = 643, 68, 128; act = lambda z: z / (1 + mx.abs(z))
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
r = np.fromfile(sys.argv[1] + "/test.bin", dtype=rec); m = len(r); g = r["legal"].reshape(2 * m, C) > 0; s = r["pol"].reshape(2 * m, C).astype(float); t = s.sum(-1); ok = (t > 0) & (g.sum(-1) >= 2); s = s[ok] / t[ok, None]; g = g[ok]
def say(n, q, more=""): print(f"{n:28} entropy {-(q * np.log(np.maximum(q, 1e-12))).sum(-1).mean():.4f}, biggest {q.max(-1).mean():.4f}, weight under 2% {np.where(q < .02, q, 0).sum(-1).mean():.4f}{more}", flush=True)
say("the lessons", s)
i = mx.array(r["v"]["i"].reshape(2 * m, PAD).astype(np.int32)); v = mx.array(r["v"]["x"].reshape(2 * m, PAD).astype(np.float32))
for f in sys.argv[2:]:
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for q in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(q)); P.append(mx.array(w[at:at + k].reshape(q))); at += k
    Z, G = [], []
    for a in range(0, 2 * m, 8192):
        n = min(8192, 2 * m - a); x = mx.zeros((n, IN)).at[mx.arange(n)[:, None], i[a:a + n]].add(v[a:a + n]); h = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); Z.append(np.array(h @ P[6] + P[7])); G.append(np.array(h @ P[4] + P[5]))
    z = np.concatenate(Z)[ok].astype(float); z[~g] = -1e9; G = np.concatenate(G).reshape(m, 2); d = G[:, 0] - G[:, 1]
    def sm(T): y = z / T; y -= y.max(-1, keepdims=True); e = np.exp(y); return e / e.sum(-1, keepdims=True)
    L = [(-(s * np.log(np.maximum(sm(T), 1e-12))).sum(-1).mean(), T) for T in np.arange(.8, 1.31, .02)]
    say("/".join(f.split("/")[-2:]), sm(1.0), f"; score's size {np.sqrt((d ** 2).mean()):.3f}; best temperature {min(L)[1]:.2f}")
