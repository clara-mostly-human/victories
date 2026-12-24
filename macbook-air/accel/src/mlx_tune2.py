"""Teach a trained network from exact answers without letting it forget the rest:
mlx_tune.py START.json OUT.json ORDINARY[,DIR...] EXACT SHARE BATCHES LR SEED
Every batch of 256 holds SHARE of it from EXACT/teach.bin (netbench exact: moves only, no score) and the rest from
the ordinary lessons. SHARE 0 is the control: the same batches and rate, no exact answers.
Measured on ORDINARY's held-out games and on EXACT/held.bin (games never taught)."""
import os, sys, json, time, glob
import numpy as np, mlx.core as mx
mx.set_cache_limit(1 << 29); mx.set_memory_limit(4 << 30)
PAD, C, IN, B = 128, 68, 643, int(os.environ.get("B", 256))
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")] if not float(os.environ.get("HPW", 0)) else [("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f2"), ("h", "<f2")])
start, out, ordn, exact = sys.argv[1:5]; share, steps, lr, seed = float(sys.argv[5]), int(sys.argv[6]), float(sys.argv[7]), int(sys.argv[8])
def host(r):
    tot = r["pol"].astype(np.float32).sum(-1, keepdims=True); legal = r["legal"].astype(bool)
    on = ((tot[..., 0] > 0) & (legal.sum(-1) >= 2)).astype(np.float32); t = r["t"].astype(np.float32); has = np.isfinite(t).astype(np.float32)
    return [r["v"]["i"].copy(), r["v"]["x"].copy(), legal, on, (r["pol"] / np.maximum(tot, 1)).astype(np.float32), np.nan_to_num(t), has] + ([np.nan_to_num(r["h"], nan=0.5).astype(np.float32), np.isfinite(r["h"]).astype(np.float32)] if HPW else [])
def full(i, x):
    n = i.shape[0]; z = mx.zeros((2 * n, IN), dtype=mx.float32)
    return z.at[mx.arange(2 * n)[:, None], i.reshape(2 * n, PAD).astype(mx.int32)].add(x.reshape(2 * n, PAD).astype(mx.float32))
act = lambda z: z / (1 + mx.abs(z))
def loss(P, x, legal, on, pi, t, has, h=None, hh=None, parts=False):
    n = x.shape[0] // 2; a = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); g = (a @ P[4] + P[5]).reshape(n, 2); lo = (a @ P[6] + P[7]).reshape(n, 2, C)
    dd = g[:, 0] - g[:, 1]; value = (mx.logaddexp(0, dd) - t * dd) * has; ch = 0
    if h is not None: gh = (a @ P[8] + P[9]).reshape(n, 2); de = gh[:, 0] - gh[:, 1]; ch = (mx.logaddexp(0, de) - h * de) * hh
    lp = mx.where(legal, lo, -1e9); lp = lp - mx.logsumexp(lp, axis=-1, keepdims=True); pol = -(pi * mx.where(legal, lp, 0)).sum(-1) * on
    if parts: return value.sum(), pol.sum(), on.sum(), has.sum(), (((lp.argmax(-1) == pi.argmax(-1)) * on).sum()), (ch.sum() if h is not None else mx.array(0.0))
    return (VW * value + pol.sum(-1) + HPW * ch).mean()
def held(P, D):
    q = np.zeros(6)
    for a in range(0, len(D[5]), 4096):
        e = [mx.array(v[a:a + 4096]) for v in D]; q += [v.item() for v in loss(P, full(e[0], e[1]), *e[2:], parts=True)]
    return q[0] / max(q[3], 1), q[1] / max(q[2], 1), 100 * q[4] / max(q[2], 1), q[5] / max(len(D[5]), 1)
env = lambda n, d: float(os.environ.get(n, d)); EPS, COS, AVG, VW = env("EPS", 1e-4), env("COS", 0), env("AVG", 0), env("VW", 1); HPW = env("HPW", 0)
if start.startswith("new:"): # new:MAP:H1xH2, from nothing
    _, mp, hs = start.split(":"); h1, h2 = map(int, hs.split("x")); j = {"map": mp}; r0 = np.random.default_rng(seed + 100)
    P = [mx.array((r0.normal(size=s) * g).astype(np.float32)) for s, g in [((IN, h1), 0.1), ((h1,), 0), ((h1, h2), h1 ** -0.5), ((h2,), 0), ((h2,), h2 ** -0.5), ((1,), 0), ((h2, C), h2 ** -0.5), ((C,), 0)]]; w = []; at = 0
else:
    j = json.load(open(start)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]:
        k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
assert at == len(w)
if HPW: P += [mx.zeros((h2,)), mx.zeros((1,))]
ds = ordn.split(","); tests = [("ordinary lessons, held-out games", host(np.concatenate([np.array(np.memmap(f"{d}/test.bin", dtype=rec, mode="r")[:60000]) for d in ds])))]
for n in ("held", "teach"):
    r = np.fromfile(f"{exact}/{n}.bin", dtype=rec)
    if len(r): tests.append((f"exact answers, {'games never taught' if n == 'held' else 'the taught ones'} ({len(r) // 4} positions)", host(r)))
def say(what):
    print(what, flush=True)
    for n, D in tests: v, p, h, c = held(P, D); print(f"   {n}: " + (f"value loss {v:.4f}, " if D[6].sum() else "") + f"moves loss {p:.4f}, same first choice {h:.1f}%" + (f", hp loss {c:.4f}" if HPW else ""), flush=True)
say("before")
rng = np.random.default_rng(seed); T = np.fromfile(f"{exact}/teach.bin", dtype=rec); ne = round(share * B) if len(T) else 0
files = sorted(f for d in ds for f in glob.glob(f"{d}/e*c*.bin")); rng.shuffle(files)
M, V = [mx.zeros_like(p) for p in P], [mx.zeros_like(p) for p in P]; grad = mx.value_and_grad(loss); b1, b2 = 0.9, 0.999
# FROM=NET[+NET]: a bigger network (or several, averaged) as teacher: the shares taught are KD parts of its own and the rest the lesson's, the score KDV
# parts of its own; where a lesson has no shares or no result, the teacher's alone
FROM, KD, KDV = os.environ.get("FROM"), env("KD", 0.5), env("KDV", env("KD", 0.5)); TE = []
for f in (FROM.split("+") if FROM else []):
    q = json.load(open(f)); a1, a2 = q["h1"], q["h2"]; u = np.array(q["w"], np.float32); at = 0; TE.append([])
    for s in [(IN, a1), (a1,), (a1, a2), (a2,), (a2,), (1,), (a2, C), (C,)]: k = int(np.prod(s)); TE[-1].append(mx.array(u[at:at + k].reshape(s))); at += k
    assert at == len(u)
def soft(X, D):
    legal, on, pi, t, has = D[:5]; n = X.shape[0] // 2; q = 0; d = 0
    for Q in TE:
        a = act(act(X @ Q[0] + Q[1]) @ Q[2] + Q[3]); g = (a @ Q[4] + Q[5]).reshape(n, 2); d = d + g[:, 0] - g[:, 1]
        q = q + mx.softmax(mx.where(legal, (a @ Q[6] + Q[7]).reshape(n, 2, C), -1e9), axis=-1)
    q = q / len(TE); v = mx.sigmoid(d / len(TE)); w = (KD * on + (1 - on))[..., None]
    return [legal, (legal.sum(-1) >= 2).astype(mx.float32), (1 - w) * pi + w * q, (1 - KDV * has - (1 - has)) * t + (KDV * has + (1 - has)) * v, mx.ones_like(has)] + list(D[5:])
def step(P, M, V, D, lr, c1, c2):
    X = full(D[0], D[1]); D = D[:2] + (soft(X, D[2:]) if TE else D[2:]); l, G = grad(P, X, *D[2:]); M = [b1 * m + (1 - b1) * g for m, g in zip(M, G)]; V = [b2 * v + (1 - b2) * g * g for v, g in zip(V, G)]
    return l, [p - lr * (m / c1) / (mx.sqrt(v / c2) + EPS) for p, m, v in zip(P, M, V)], M, V
# AFTER=FILE (netbench after, IMAGES=1), RW, PAIRS: solved positions, a tick after a good turn and after one that surely gives up over 2 hp, against
# the same reply: the score should stand higher after the good one. One game in five (netbench exact's own choice) is never taught.
AFTER, RW, NP, TAU = os.environ.get("AFTER"), env("RW", 0.5), int(env("PAIRS", 64)), env("TAU", 0.1); HINGE = env("HINGE", 0)
if AFTER:
    def fnv(g):
        h = 0xcbf29ce484222325
        for b in g.encode(): h = ((h ^ b) * 0x100000001b3) & 0xffffffffffffffff
        return (h >> 20 & 0xffff) % 5 == 0
    aT = [l.split() for l in open(AFTER + ".txt")]; aM = np.fromfile(AFTER + ".meta", dtype="<i4").reshape(-1, 8); aR = np.memmap(AFTER + ".bin", dtype=np.uint8, mode="r").reshape(-1, 2, 512)
    a0 = np.searchsorted(aM[:, 0], np.arange(len(aT) + 1)); keep = []
    for i in range(len(aT)):
        m = aM[a0[i]:a0[i + 1]]; nm = int((m[:, 2] == m[0, 2]).sum()); ng = int(m[:, 3].sum()) // nm; nb = len(m) // nm - ng
        if not fnv(aT[i][0]) and ng and nb and (m[:, 7] == 9).all(): keep.append((a0[i], nm, ng, nb, 1 if m[0, 1] == 0 else -1))
    keep = np.array(keep); aP = aM[:, 4] / 1e6; print(f"score taught on {len(keep)} of {len(aT)} sides (all images), {len(aM)} positions after", flush=True)
    def pairs():
        k = keep[rng.integers(0, len(keep), NP)]; u = rng.random((3, NP)); m = np.zeros(NP, int)
        for z in range(NP): m[z] = min(np.searchsorted(np.cumsum(aP[k[z, 0]:k[z, 0] + k[z, 1]]), u[2, z]), k[z, 1] - 1)
        g = k[:, 0] + (u[0] * k[:, 2]).astype(int) * k[:, 1] + m; b = k[:, 0] + (k[:, 2] + (u[1] * k[:, 3]).astype(int)) * k[:, 1] + m
        r = np.array(aR[np.concatenate([g, b])]); return r[:, :, :256].copy().view("<u2"), r[:, :, 256:].copy().view("<f2"), k[:, 4].astype(np.float32)
    def loss_after(P, i, x, side):
        a = act(act(full(i, x) @ P[0] + P[1]) @ P[2] + P[3]); g = (a @ P[4] + P[5]).reshape(2 * NP, 2); d = (g[:, 0] - g[:, 1]).reshape(2, NP); d = (d[0] - d[1]) * side
        # HINGE=M: only until the good one stands M (in the score's own units) above; else pushed on softly without end
        if HINGE: return mx.maximum(0, HINGE - d).mean() * RW * 10
        return TAU * mx.logaddexp(0, (TAU - d) / TAU).mean() * RW * 10
    grad = mx.value_and_grad(lambda P, x, *D: loss(P, x, *D[:-3]) + loss_after(P, *D[-3:]))
step = mx.compile(step); A = list(P); k = 0; t0 = time.perf_counter(); f = 0
while k < steps:
    r = np.memmap(files[f % len(files)], dtype=rec, mode="r"); f += 1; r = np.array(r[:200000]); rng.shuffle(r); D0 = host(r)
    for a in range(0, len(r) - B, B - ne):
        if k == steps: break
        k += 1; D = [v[a:a + B - ne] for v in D0]
        if ne: E = host(T[rng.integers(0, len(T), ne)]); D = [np.concatenate([x, y]) for x, y in zip(D, E)]
        if AFTER: D = D + list(pairs())
        # (the first tenth warms up, the last third runs at a third of the rate)
        rate = lr * min(1, 20 * k / steps) * (0.01 + 0.99 * 0.5 * (1 + np.cos(np.pi * k / steps))) if COS else lr * min(1, 10 * k / steps) * (0.3 if 3 * k > 2 * steps else 1)
        l, P, M, V = step(P, M, V, [mx.array(v) for v in D], mx.array(rate), mx.array(1 - b1 ** k), mx.array(1 - b2 ** k))
        if AVG and k % 16 == 0: A = [a + (1 - AVG) * (p - a) for a, p in zip(A, P)]; mx.eval(A)
        if k % 16 == 0: mx.eval(P, M, V)
        if k % max(1, steps // 2) == 0:
            say(f"{k} batches, {time.perf_counter() - t0:.0f} s")
            if AVG: Q, P = P, A; say("   the running average"); P = P if k == steps else Q
def save(P, out): json.dump({"kind": "pvnet", "map": j["map"], "h1": h1, "h2": h2, "in": IN, "classes": C, "note": {"start": start, "ordinary": ordn, "exact": exact, "share": share, "batches": steps, "rate": lr, "seed": seed, "eps": EPS, "cos": COS, "avg": AVG, "vw": VW, "hpw": HPW, "from": FROM, "kd": KD if FROM else 0, "kdv": KDV if FROM else 0}, "w": np.concatenate([np.array(p).reshape(-1) for p in P]).astype(float).tolist()}, open(out, "w"))
save(P[:8], out)
# (the second output as a network of its own: its score is the hp difference to come; adding B parts of its score's weights to the first's gives one score)
if HPW: save(P[:4] + P[8:10] + P[6:8], out.replace(".json", ".hp.json"))
