"""aztrain's training on the GPU from many files (netbench spread): mlx_big2.py DIR[,DIR...] MAP OUT.json H1 H2 EPOCHS SEED [NET.json...]
Same loss, Adam and batch as aztrain. The nets named at the end are only measured on the held-out games."""
import sys, json, time, glob, threading, queue
import numpy as np
import mlx.core as mx
mx.set_cache_limit(1 << 30); mx.set_memory_limit(6 << 30)
PAD, C, IN = 128, 68, 643
rec = np.dtype([("i", "<u2", (2, PAD)), ("legal", "u1", (2, C))]) # (only for size notes)
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
ds, mp, out = sys.argv[1:4]; ds = ds.split(","); d = ds[0]
h1, h2, epochs, seed = map(int, sys.argv[4:8])
batch, lr0, eps = 256, 0.001, 1e-4
# with several folders each piece holds every len(ds)-th position of one chunk from each, so it is as big as one chunk was
S = len(ds)
E = len(glob.glob(f"{d}/e*c0.bin")); K = len(glob.glob(f"{d}/e0c*.bin"))
def host(paths, h=0, s=1):
    r = np.concatenate([np.array(np.memmap(p, dtype=rec, mode="r")[h::s]) for p in paths])
    total = r["pol"].astype(np.float32).sum(-1, keepdims=True); legal = r["legal"].astype(bool)
    on = ((total[..., 0] > 0) & (legal.sum(-1) >= 2)).astype(np.float32)
    return [r["v"]["i"].copy(), r["v"]["x"].copy(), legal, on, (r["pol"] / np.maximum(total, 1)).astype(np.float16), r["t"].copy()]
def full(i, x):
    B = i.shape[0]
    z = mx.zeros((2 * B, IN), dtype=mx.float32)
    return z.at[mx.arange(2 * B)[:, None], i.reshape(2 * B, PAD).astype(mx.int32)].add(x.reshape(2 * B, PAD).astype(mx.float32))
act = lambda z: z / (1 + mx.abs(z))
def loss(P, x, legal, on, pi, t, parts=False):
    B = x.shape[0] // 2
    a2 = act(act(x[:, :P[0].shape[0]] @ P[0] + P[1]) @ P[2] + P[3])
    g = (a2 @ P[4] + P[5]).reshape(B, 2); lo = (a2 @ P[6] + P[7]).reshape(B, 2, C)
    dd = g[:, 0] - g[:, 1]
    value = mx.logaddexp(0, dd) - t * dd
    lp = mx.where(legal, lo, -1e9); lp = lp - mx.logsumexp(lp, axis=-1, keepdims=True)
    pol = -(pi * mx.where(legal, lp, 0)).sum(-1) * on
    if parts: return value.sum(), pol.sum(), on.sum(), ((dd > 0) == (t > 0.5)).sum()
    return (value + pol.sum(-1)).mean()
T = [mx.array(a) for a in host([f"{d}/test.bin"])]
def held(P):
    q = [0.0] * 4; n = T[5].shape[0]
    for a in range(0, n, 4096):
        e = [v[a:a + 4096] for v in T]
        q = [x + y.item() for x, y in zip(q, loss(P, full(e[0], e[1]), *e[2:], parts=True))]
    return q[0] / n, q[1] / q[2], 100 * q[3] / n
say = lambda n, h: print(f"  {n}: held-out games: value loss {h[0]:.4f}, moves loss {h[1]:.4f}, picks the winner {h[2]:.1f}%", flush=True)
for f in sys.argv[8:]:
    j = json.load(open(f)); a, b, n = j["h1"], j["h2"], j["in"]; w = np.array(j["w"], dtype=np.float32); at = 0; Q = []
    for s in [(n, a), (a,), (a, b), (b,), (b,), (1,), (b, C), (C,)]:
        k = int(np.prod(s)); Q.append(mx.array(w[at:at + k].reshape(s))); at += k
    assert at == len(w); say(f"{f} {a}x{b}", held(Q))
rng = np.random.default_rng(seed)
todo = [(ep, c) for ep in range(epochs) for c in rng.permutation(K * S)]
q = queue.Queue(maxsize=1)
def feed():
    for ep, c in todo: q.put((ep, c, host([f"{x}/e{ep % E}c{c // S}.bin" for x in ds], c % S, S)))
threading.Thread(target=feed, daemon=True).start()
t0 = time.perf_counter(); P = None; k = 0; seen = 0; last = -1; best = None
b1, b2 = 0.9, 0.999
grad = mx.value_and_grad(loss)
def end(ep):
    global best
    mx.eval(P, M, V); h = held(P); say(f"{h1}x{h2} epoch {ep+1} of {epochs}, {seen/1e6:.2f}M positions, {time.perf_counter()-t0:.0f} s", h)
    if best is None or h[0] + 2 * h[1] < best[0]: best = (h[0] + 2 * h[1], ep + 1, P)
for j in range(len(todo)):
    ep, c, h = q.get()
    if P is None:
        share = h[4].astype(np.float64).reshape(-1, C).sum(0) + 1e-4; share /= share.sum()
        u = lambda s, r: mx.array((rng.uniform(-1, 1, s) * r).astype(np.float32))
        P = [u((IN, h1), 0.1), mx.zeros((h1,)), u((h1, h2), 0.15 * (128 / h1) ** 0.5), mx.zeros((h2,)), mx.zeros((h2,)), mx.zeros((1,)), mx.zeros((h2, C)), mx.array(np.log(share).astype(np.float32))]
        M, V = [mx.zeros_like(p) for p in P], [mx.zeros_like(p) for p in P]
        def step(P, M, V, D, lr, c1, c2):
            l, G = grad(P, full(D[0], D[1]), *D[2:])
            M = [b1 * m + (1 - b1) * g for m, g in zip(M, G)]; V = [b2 * v + (1 - b2) * g * g for v, g in zip(V, G)]
            return l, [p - lr * (m / c1) / (mx.sqrt(v / c2) + eps) for p, m, v in zip(P, M, V)], M, V
        step = mx.compile(step)
    if ep != last and last >= 0: end(last)
    last = ep
    D = [mx.array(a) for a in h]; n = D[5].shape[0]; order = mx.array(rng.permutation(n).astype(np.int32))
    lr = lr0 * 0.3 if ep * 3 >= epochs * 2 else lr0
    for a in range(0, n - batch + 1, batch):
        k += 1; ids = order[a:a + batch]
        l, P, M, V = step(P, M, V, [v[ids] for v in D], mx.array(lr), mx.array(1 - b1 ** k), mx.array(1 - b2 ** k))
        if k % 16 == 0: mx.async_eval(P, M, V)
    seen += n
end(last)
print(f"  kept epoch {best[1]}; {time.perf_counter()-t0:.0f} s in all", flush=True)
json.dump({"kind": "pvnet", "map": mp, "h1": h1, "h2": h2, "in": IN, "classes": C, "note": {"positions": seen // epochs, "epochs": best[1], "seed": seed, "from": d}, "w": np.concatenate([np.array(p).reshape(-1) for p in best[2]]).astype(float).tolist()}, open(out, "w"))
