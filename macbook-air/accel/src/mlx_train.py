"""The trainer (aztrain) on the GPU: same positions, same start, same loss, same Adam, same steps.
  mlx_train.py TRAIN.bin INIT.json OUT.json [epochs] [batch] [dtype]
The loss is loss_grad's: cross-entropy of sigmoid(g0 - g1) against the target, plus each
fighter's turn shares over its legal turns against the search's visit shares."""
import sys, json, time
import numpy as np
import mlx.core as mx

PAD, C = 112, 68
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f4", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
path, init, out = sys.argv[1:4]
epochs = int(sys.argv[4]) if len(sys.argv) > 4 else 3
batch = int(sys.argv[5]) if len(sys.argv) > 5 else 256
dt = getattr(mx, sys.argv[6]) if len(sys.argv) > 6 else mx.float32
lr0, eps = 0.001, 1e-4
d = np.fromfile(path, dtype=rec, offset=4)
N = len(d)
net = json.load(open(init))
IN, h1, h2 = net["in"], net["h1"], net["h2"]
w = np.array(net["w"], dtype=np.float32)
shapes = [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]
P, at = [], 0
for s in shapes:
    n = int(np.prod(s)); P.append(mx.array(w[at:at + n].reshape(s))); at += n
assert at == len(w), (at, len(w))

t0 = time.perf_counter()
# the inputs as a table on the GPU: one byte a cell would lose the fractions, so half floats
X = np.zeros((N, 2, IN), dtype=np.float16)
r = np.arange(N)[:, None]
for f in (0, 1):
    i, x = d["v"]["i"][:, f].astype(np.int64), d["v"]["x"][:, f]
    keep = (x != 0) & (i < IN)
    rr = np.broadcast_to(r, i.shape)[keep]
    X[rr, f, i[keep]] = x[keep]
total = d["pol"].astype(np.float32).sum(-1, keepdims=True)
legal = d["legal"].astype(bool)
on = ((total[..., 0] > 0) & (legal.sum(-1) >= 2)).astype(np.float32)
pi = d["pol"] / np.maximum(total, 1)
X, legal, on, pi, T = mx.array(X), mx.array(legal), mx.array(on), mx.array(pi.astype(np.float32)), mx.array(d["t"])
mx.eval(X, legal, on, pi, T)
print(f"{N} positions, net {h1}x{h2} in {IN}, batch {batch}, {epochs} epochs, {sys.argv[6] if len(sys.argv) > 6 else 'float32'}; data ready in {time.perf_counter()-t0:.1f} s, {X.nbytes/1e9:.2f} GB")

act = lambda z: z / (1 + mx.abs(z))
def loss(P, x, legal, on, pi, t):
    q = [p.astype(dt) for p in P]
    B = x.shape[0]
    x = x.reshape(2 * B, IN).astype(dt)
    a2 = act(act(x @ q[0] + q[1]) @ q[2] + q[3])
    g = (a2 @ q[4] + q[5]).astype(mx.float32).reshape(B, 2)
    lo = (a2 @ q[6] + q[7]).astype(mx.float32).reshape(B, 2, C)
    dd = g[:, 0] - g[:, 1]
    value = mx.logaddexp(0, dd) - t * dd
    lp = mx.where(legal, lo, -1e9)
    lp = lp - mx.logsumexp(lp, axis=-1, keepdims=True)
    pol = -(pi * mx.where(legal, lp, 0)).sum(-1) * on
    return (value + pol.sum(-1)).mean()
grad = mx.value_and_grad(loss)
b1, b2 = 0.9, 0.999
def step(P, M, V, ids, lr, c1, c2):
    l, G = grad(P, X[ids], legal[ids], on[ids], pi[ids], T[ids])
    M = [b1 * m + (1 - b1) * g for m, g in zip(M, G)]
    V = [b2 * v + (1 - b2) * g * g for v, g in zip(V, G)]
    P = [p - lr * (m / c1) / (mx.sqrt(v / c2) + eps) for p, m, v in zip(P, M, V)]
    return l, P, M, V
step = mx.compile(step)
M, V = [mx.zeros_like(p) for p in P], [mx.zeros_like(p) for p in P]
k, t0 = 0, time.perf_counter()
rng = np.random.default_rng(1)
for ep in range(epochs):
    order = mx.array(rng.permutation(N).astype(np.int32))
    lr = lr0 * 0.3 if ep * 3 >= epochs * 2 else lr0
    seen = 0.0
    for a in range(0, N - batch + 1, batch):
        k += 1
        l, P, M, V = step(P, M, V, order[a:a + batch], mx.array(lr), mx.array(1 - b1 ** k), mx.array(1 - b2 ** k))
        seen = seen + l
        if k % 16 == 0:
            mx.async_eval(P, M, V, seen)
    mx.eval(P, M, V, seen)
    s = time.perf_counter() - t0
    print(f"  epoch {ep+1} ({s:.2f} s): loss {seen.item() / (N // batch):.4f}  {N*(ep+1)/s/1e6:.3f} M positions/s", flush=True)
net["w"] = np.concatenate([np.array(p).reshape(-1) for p in P]).astype(float).tolist()
json.dump(net, open(out, "w"))
