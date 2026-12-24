"""flat.py NET LIKE OUT DIR[,DIR]: NET with the last weights of its shares multiplied by one number, so that on the held-out lessons its shares are as flat (entropy) as those of LIKE.
LIKE may also be a number: that factor itself"""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(3 << 30); IN, C, PAD = 643, 68, 128; act = lambda z: z / (1 + mx.abs(z)); net, like, out, ds = sys.argv[1:5]
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
r = np.concatenate([np.fromfile(d + "/test.bin", dtype=rec) for d in ds.split(",")]); m = len(r); g = r["legal"].reshape(2 * m, C) > 0; ok = g.sum(-1) >= 2; g = g[ok]
i = mx.array(r["v"]["i"].reshape(2 * m, PAD).astype(np.int32)); v = mx.array(r["v"]["x"].reshape(2 * m, PAD).astype(np.float32))
def logits(f):
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []; Z = []
    for q in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(q)); P.append(mx.array(w[at:at + k].reshape(q))); at += k
    for a in range(0, 2 * m, 8192): n = min(8192, 2 * m - a); x = mx.zeros((n, IN)).at[mx.arange(n)[:, None], i[a:a + n]].add(v[a:a + n]); Z.append(np.array(act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[6] + P[7]))
    z = np.concatenate(Z)[ok].astype(float); z[~g] = -1e9; return j, z - z.max(-1, keepdims=True)
def H(z, f): e = np.exp(np.maximum(z * f, -700)) * g; q = e / e.sum(-1, keepdims=True); return -(q * np.log(np.maximum(q, 1e-300))).sum(-1).mean()
j, z = logits(net)
try: f = float(like); goal = None
except ValueError:
    goal = H(logits(like)[1], 1.0); lo, hi = 0.4, 2.0
    for _ in range(40): f = (lo + hi) / 2; lo, hi = (f, hi) if H(z, f) > goal else (lo, f)
k = (j["h2"] + 1) * C; w = np.array(j["w"]); w[-k:] *= f; j["w"] = [float(f"{x:.6g}") for x in w]; j["note"] = {"from": net, "shares' last weights times": f, "as flat as": like}; json.dump(j, open(out, "w"))
print(f"{out}: last {k} weights times {f:.4f}; entropy {H(z, 1.0):.4f} -> {H(z, f):.4f}" + (f", goal {goal:.4f}" if goal else ""))
