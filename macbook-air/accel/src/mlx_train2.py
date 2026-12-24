"""The trainer (aztrain) on the GPU: same positions, same start, same loss, same Adam, same steps.
  mlx_train2.py TRAIN.bin TEST.bin OUT.json H1 H2 epochs seed images
TRAIN holds every position in each mirror image, image by image; each epoch draws one a position.
The loss is loss_grad's: cross-entropy of sigmoid(g0 - g1) against the target, plus each
fighter's turn shares over its legal turns against the search's visit shares."""
import sys, json, time
import numpy as np
import mlx.core as mx

PAD, C = 112, 68
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f4", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
path, test, out = sys.argv[1:4]
h1, h2, epochs, seed, images = map(int, sys.argv[4:9])
batch, dt, lr0, eps, IN = 256, mx.float32, 0.001, 1e-4, 643
def load(path):
    """inputs kept as lists on the GPU and laid out in full only for the batch at hand"""
    d = np.fromfile(path, dtype=rec, offset=4)
    total = d["pol"].astype(np.float32).sum(-1, keepdims=True)
    legal = d["legal"].astype(bool)
    on = ((total[..., 0] > 0) & (legal.sum(-1) >= 2)).astype(np.float32)
    pi = (d["pol"] / np.maximum(total, 1)).astype(np.float16)
    r = [mx.array(d["v"]["i"].astype(np.uint16)), mx.array(d["v"]["x"].astype(np.float16)), mx.array(legal), mx.array(on), mx.array(pi), mx.array(d["t"])]
    mx.eval(r); return r, pi, total[..., 0] > 0
t0 = time.perf_counter()
D, pi0, had = load(path); E, _, _ = load(test)
N = D[5].shape[0] // images
def full(i, x):
    B = i.shape[0]
    z = mx.zeros((2 * B, IN), dtype=mx.float32)
    return z.at[mx.arange(2 * B)[:, None], i.reshape(2 * B, PAD).astype(mx.int32)].add(x.reshape(2 * B, PAD).astype(mx.float32))
rng = np.random.default_rng(seed)
share = pi0[:N].astype(np.float64).reshape(-1, C).sum(0) + 1e-4; share /= share.sum()
u = lambda s, k: mx.array((rng.uniform(-1, 1, s) * k).astype(np.float32))
# spread as aztrain starts a net, kept level for wider layers
P = [u((IN, h1), 0.1), mx.zeros((h1,)), u((h1, h2), 0.15 * (128 / h1) ** 0.5), mx.zeros((h2,)), mx.zeros((h2,)), mx.zeros((1,)), mx.zeros((h2, C)), mx.array(np.log(share).astype(np.float32))]
print(f"net {h1}x{h2}, {N} positions x {images} images, {epochs} epochs, seed {seed}; ready in {time.perf_counter()-t0:.1f} s", flush=True)

act = lambda z: z / (1 + mx.abs(z))
def loss(P, x, legal, on, pi, t, parts=False):
    q = [p.astype(dt) for p in P]
    B = x.shape[0] // 2

    a2 = act(act(x @ q[0] + q[1]) @ q[2] + q[3])
    g = (a2 @ q[4] + q[5]).astype(mx.float32).reshape(B, 2)
    lo = (a2 @ q[6] + q[7]).astype(mx.float32).reshape(B, 2, C)
    dd = g[:, 0] - g[:, 1]
    value = mx.logaddexp(0, dd) - t * dd
    lp = mx.where(legal, lo, -1e9)
    lp = lp - mx.logsumexp(lp, axis=-1, keepdims=True)
    pol = -(pi * mx.where(legal, lp, 0)).sum(-1) * on
    if parts: return value.sum(), pol.sum(), on.sum(), ((dd > 0) == (t > 0.5)).sum()
    return (value + pol.sum(-1)).mean()
grad = mx.value_and_grad(loss)
b1, b2 = 0.9, 0.999
def step(P, M, V, ids, lr, c1, c2):
    l, G = grad(P, full(D[0][ids], D[1][ids]), *[a[ids] for a in D[2:]])
    M = [b1 * m + (1 - b1) * g for m, g in zip(M, G)]
    V = [b2 * v + (1 - b2) * g * g for v, g in zip(V, G)]
    P = [p - lr * (m / c1) / (mx.sqrt(v / c2) + eps) for p, m, v in zip(P, M, V)]
    return l, P, M, V
step = mx.compile(step)
M, V = [mx.zeros_like(p) for p in P], [mx.zeros_like(p) for p in P]
k, t0 = 0, time.perf_counter()
def held(P):
    q = [0.0] * 4; n = E[5].shape[0]
    for a in range(0, n, 4096):
        e = [v[a:a + 4096] for v in E]
        q = [x + y.item() for x, y in zip(q, loss(P, full(e[0], e[1]), *e[2:], parts=True))]
    return q[0] / n, q[1] / q[2], 100 * q[3] / n
best = None
for ep in range(epochs):
    ids = rng.permutation(N) + N * rng.integers(0, images, N)
    order = mx.array(ids.astype(np.int32))
    lr = lr0 * 0.3 if ep * 3 >= epochs * 2 else lr0
    for a in range(0, N - batch + 1, batch):
        k += 1
        l, P, M, V = step(P, M, V, order[a:a + batch], mx.array(lr), mx.array(1 - b1 ** k), mx.array(1 - b2 ** k))
        if k % 16 == 0: mx.async_eval(P, M, V)
    mx.eval(P, M, V)
    s = time.perf_counter() - t0; h = held(P)
    if ep % 2 == 1 or ep == epochs - 1: print(f"  {h1}x{h2} epoch {ep+1:2d} ({s:5.1f} s): games it never saw: value loss {h[0]:.4f}, moves loss {h[1]:.4f}, picks the winner {h[2]:.1f}%", flush=True)
    if best is None or h[0] + 2 * h[1] < best[0]: best = (h[0] + 2 * h[1], ep + 1, P)
print(f"  {h1}x{h2} kept epoch {best[1]}")
net = {"kind": "pvnet", "map": "arena-21", "in": IN, "h1": h1, "h2": h2, "classes": C, "w": np.concatenate([np.array(p).reshape(-1) for p in best[2]]).astype(float).tolist()}
json.dump(net, open(out, "w"))
