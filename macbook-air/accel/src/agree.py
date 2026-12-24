"""agree.py LESSONS.bin NET...: value and moves loss of networks on held-out lessons, against the first one, paired by position"""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(4 << 30); IN, C, PAD = 643, 68, 128
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
r = np.array(np.memmap(sys.argv[1], dtype=rec, mode="r")[:60000]); act = lambda z: z / (1 + mx.abs(z)); base = None
for f in sys.argv[2:]:
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    V, M = [], []
    for a in range(0, len(r), 4096):
        q = r[a:a + 4096]; n = len(q); z = mx.zeros((2 * n, IN)); x = z.at[mx.arange(2 * n)[:, None], mx.array(q["v"]["i"].reshape(2 * n, PAD).astype(np.int32))].add(mx.array(q["v"]["x"].reshape(2 * n, PAD).astype(np.float32)))
        h = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); g = (h @ P[4] + P[5]).reshape(n, 2); legal = mx.array(q["legal"].astype(bool)); lo = mx.where(legal, (h @ P[6] + P[7]).reshape(n, 2, C), -1e9)
        tot = q["pol"].astype(np.float32).sum(-1); on = (tot > 0) & (q["legal"].astype(bool).sum(-1) >= 2); pi = mx.array((q["pol"] / np.maximum(tot, 1)[..., None]).astype(np.float32))
        lp = lo - mx.logsumexp(lo, axis=-1, keepdims=True); m = np.array(-(pi * mx.where(legal, lp, 0)).sum(-1)); M.append(np.where(on, m, np.nan)); d = g[:, 0] - g[:, 1]; t = mx.array(np.nan_to_num(q["t"])); V.append(np.array(mx.logaddexp(0, d) - t * d))
    v, m = np.concatenate(V), np.nanmean(np.concatenate(M), axis=1)
    if base is None: base = v, m
    dv, dm = v - base[0], (m - base[1])[~np.isnan(m)]; se = lambda x: 1.96 * x.std() / len(x) ** 0.5
    print(f"{'/'.join(f.split('/')[-2:]):34} value loss {np.nanmean(v):.4f} ({dv.mean():+.4f} +- {se(dv):.4f}), moves loss {np.nanmean(m):.4f} ({dm.mean():+.4f} +- {se(dm):.4f})", flush=True)
