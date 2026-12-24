"""kindbias.py NET DIR...: for each kind of turn: how often legal, its mean share where legal, and how far the network's own share lies from it (same network on every set).
A set made by a changed program would stand out on a few kinds; another teacher's habits are spread out."""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(4 << 30); IN, C, PAD = 643, 68, 128; act = lambda z: z / (1 + mx.abs(z))
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
j = json.load(open(sys.argv[1])); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
out = []
for d in sys.argv[2:]:
    r = np.memmap(d + "/test.bin", dtype=rec, mode="r"); A = np.zeros((4, C))
    for a in range(0, len(r), 8192):
        q = np.array(r[a:a + 8192]); m = len(q); x = mx.zeros((2 * m, IN)).at[mx.arange(2 * m)[:, None], mx.array(q["v"]["i"].reshape(2 * m, PAD).astype(np.int32))].add(mx.array(q["v"]["x"].reshape(2 * m, PAD).astype(np.float32)))
        g = q["legal"].reshape(2 * m, C) > 0; z = np.array(act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[6] + P[7]); z[~g] = -1e9; z -= z.max(-1, keepdims=True); e = np.exp(z); e /= e.sum(-1, keepdims=True)
        s = q["pol"].reshape(2 * m, C).astype(float); t = s.sum(-1, keepdims=True); s /= np.maximum(t, 1); ok = t[:, 0] > 0
        A += np.stack([g[ok].sum(0), s[ok].sum(0), e[ok].sum(0), np.full(C, ok.sum())])
    out.append((A[0] / A[3], A[1] / np.maximum(A[0], 1), A[2] / np.maximum(A[0], 1), A[1] / A[3], A[2] / A[3]))
print("kind | per set: legal in %, mean share where legal, network's; then share of all weight, network minus lesson (points)")
D = [o[4] - o[3] for o in out]; order = np.argsort(-np.abs(D[0] - D[-1]))
for c in order[:16]: print(f"{c:3} | " + " | ".join(f"{100 * o[0][c]:5.1f}% {o[1][c]:.4f} {o[2][c]:.4f}  {100 * o[3][c]:6.2f} {100 * (o[4][c] - o[3][c]):+.2f}" for o in out))
for d, x in zip(sys.argv[2:], D): print(f"{d}: summed distance over kinds {100 * np.abs(x).sum():.2f} points")
