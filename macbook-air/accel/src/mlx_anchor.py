"""Teach a trained network from exact answers without letting it forget the rest:
mlx_anchor.py START.json OUT.json ORDINARY[,DIR...] EXACT SHARE BATCHES LR SEED
Every batch of 256 holds SHARE of it from EXACT/teach.bin (netbench exact: moves only, no score) and the rest from
the ordinary lessons. SHARE 0 is the control: the same batches and rate, no exact answers.
Measured on ORDINARY's held-out games and on EXACT/held.bin (games never taught).Unlike mlx_tune: on ordinary positions the target is START's own shares and score, not the lessons', and START's own score on the
exact ones too, so the network can only move where an exact answer speaks.
"""
import sys, json, time, glob
import numpy as np, mlx.core as mx
mx.set_cache_limit(1 << 29); mx.set_memory_limit(4 << 30)
PAD, C, IN, B = 128, 68, 643, 256
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
start, out, ordn, exact = sys.argv[1:5]; share, steps, lr, seed = float(sys.argv[5]), int(sys.argv[6]), float(sys.argv[7]), int(sys.argv[8])
def host(r):
    tot = r["pol"].astype(np.float32).sum(-1, keepdims=True); legal = r["legal"].astype(bool)
    on = ((tot[..., 0] > 0) & (legal.sum(-1) >= 2)).astype(np.float32); t = r["t"].copy(); has = np.isfinite(t).astype(np.float32)
    return [r["v"]["i"].copy(), r["v"]["x"].copy(), legal, on, (r["pol"] / np.maximum(tot, 1)).astype(np.float32), np.nan_to_num(t), has]
def full(i, x):
    n = i.shape[0]; z = mx.zeros((2 * n, IN), dtype=mx.float32)
    return z.at[mx.arange(2 * n)[:, None], i.reshape(2 * n, PAD).astype(mx.int32)].add(x.reshape(2 * n, PAD).astype(mx.float32))
act = lambda z: z / (1 + mx.abs(z))
def loss(P, x, legal, on, pi, t, has, parts=False):
    n = x.shape[0] // 2; a = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); g = (a @ P[4] + P[5]).reshape(n, 2); lo = (a @ P[6] + P[7]).reshape(n, 2, C)
    dd = g[:, 0] - g[:, 1]; value = (mx.logaddexp(0, dd) - t * dd) * has
    lp = mx.where(legal, lo, -1e9); lp = lp - mx.logsumexp(lp, axis=-1, keepdims=True); pol = -(pi * mx.where(legal, lp, 0)).sum(-1) * on
    if parts: return value.sum(), pol.sum(), on.sum(), has.sum(), (((lp.argmax(-1) == pi.argmax(-1)) * on).sum())
    return (value + pol.sum(-1)).mean()
def anchored(P, P0, x, legal, on, pi, t, has, own):
    n = x.shape[0] // 2
    def out(P): a = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); g = (a @ P[4] + P[5]).reshape(n, 2); lo = mx.where(legal, (a @ P[6] + P[7]).reshape(n, 2, C), -1e9); return g[:, 0] - g[:, 1], lo - mx.logsumexp(lo, axis=-1, keepdims=True)
    d0, l0 = out(P0); d0, l0 = mx.stop_gradient(d0), mx.stop_gradient(l0); dd, lp = out(P); two = (legal.sum(-1) >= 2).astype(mx.float32)
    t = mx.sigmoid(d0); pi = mx.where(own[:, None, None], mx.exp(l0), pi); on = mx.where(own[:, None], two, on)
    return (mx.logaddexp(0, dd) - t * dd + (-(pi * mx.where(legal, lp, 0)).sum(-1) * on).sum(-1)).mean()
def held(P, D):
    q = np.zeros(5)
    for a in range(0, len(D[5]), 4096):
        e = [mx.array(v[a:a + 4096]) for v in D]; q += [v.item() for v in loss(P, full(e[0], e[1]), *e[2:], parts=True)]
    return q[0] / max(q[3], 1), q[1] / max(q[2], 1), 100 * q[4] / max(q[2], 1)
j = json.load(open(start)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]:
    k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
assert at == len(w)
ds = ordn.split(","); tests = [("ordinary lessons, held-out games", host(np.concatenate([np.array(np.memmap(f"{d}/test.bin", dtype=rec, mode="r")[:60000]) for d in ds])))]
for n in ("held", "teach"):
    r = np.fromfile(f"{exact}/{n}.bin", dtype=rec)
    if len(r): tests.append((f"exact answers, {'games never taught' if n == 'held' else 'the taught ones'} ({len(r) // 4} positions)", host(r)))
def say(what):
    print(what, flush=True)
    for n, D in tests: v, p, h = held(P, D); print(f"   {n}: " + (f"value loss {v:.4f}, " if D[6].sum() else "") + f"moves loss {p:.4f}, same first choice {h:.1f}%", flush=True)
say("before")
rng = np.random.default_rng(seed); T = np.fromfile(f"{exact}/teach.bin", dtype=rec); ne = round(share * B) if len(T) else 0
files = sorted(f for d in ds for f in glob.glob(f"{d}/e*c*.bin")); rng.shuffle(files)
M, V = [mx.zeros_like(p) for p in P], [mx.zeros_like(p) for p in P]; grad = mx.value_and_grad(anchored); P0 = [mx.array(p) for p in P]; own = mx.array(np.arange(B) < B - ne); mx.eval(P0, own); b1, b2 = 0.9, 0.999
def step(P, M, V, D, lr, c1, c2):
    l, G = grad(P, P0, full(D[0], D[1]), *D[2:], own); M = [b1 * m + (1 - b1) * g for m, g in zip(M, G)]; V = [b2 * v + (1 - b2) * g * g for v, g in zip(V, G)]
    return l, [p - lr * (m / c1) / (mx.sqrt(v / c2) + 1e-4) for p, m, v in zip(P, M, V)], M, V
step = mx.compile(step); k = 0; t0 = time.perf_counter(); f = 0
while k < steps:
    r = np.memmap(files[f % len(files)], dtype=rec, mode="r"); f += 1; r = np.array(r[:200000]); rng.shuffle(r); D0 = host(r)
    for a in range(0, len(r) - B, B - ne):
        if k == steps: break
        k += 1; D = [v[a:a + B - ne] for v in D0]
        if ne: E = host(T[rng.integers(0, len(T), ne)]); D = [np.concatenate([x, y]) for x, y in zip(D, E)]
        # (the first tenth warms up, the last third runs at a third of the rate)
        rate = lr * min(1, 10 * k / steps) * (0.3 if 3 * k > 2 * steps else 1)
        l, P, M, V = step(P, M, V, [mx.array(v) for v in D], mx.array(rate), mx.array(1 - b1 ** k), mx.array(1 - b2 ** k))
        if k % 16 == 0: mx.eval(P, M, V)
        if k % max(1, steps // 2) == 0: say(f"{k} batches, {time.perf_counter() - t0:.0f} s")
json.dump({"kind": "pvnet", "map": j["map"], "h1": h1, "h2": h2, "in": IN, "classes": C, "note": {"start": start, "ordinary": ordn, "exact": exact, "share": share, "batches": steps, "rate": lr, "seed": seed}, "w": np.concatenate([np.array(p).reshape(-1) for p in P]).astype(float).tolist()}, open(out, "w"))
