"""offgood.py LAY NET...: over an exact layout's held-out and taught positions, the weight each network puts on kinds of turn the answer rules out"""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(3 << 30); IN, C, PAD = 643, 68, 128
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")]); act = lambda z: z / (1 + mx.abs(z))
for n in ("held", "teach"):
    r = np.fromfile(f"{sys.argv[1]}/{n}.bin", dtype=rec); legal = r["legal"].astype(bool); on = (r["pol"].astype(int).sum(-1) > 0) & (legal.sum(-1) >= 2); bad = legal & (r["pol"] == 0); base = None
    for f in sys.argv[2:]:
        j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
        for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
        o = []
        for a in range(0, len(r), 4096):
            q = r[a:a + 4096]; m = len(q); x = mx.zeros((2 * m, IN)).at[mx.arange(2 * m)[:, None], mx.array(q["v"]["i"].reshape(2 * m, PAD).astype(np.int32))].add(mx.array(q["v"]["x"].reshape(2 * m, PAD).astype(np.float32)))
            o.append(np.array(mx.softmax(mx.where(mx.array(legal[a:a + 4096]), (act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[6] + P[7]).reshape(m, 2, C), -1e9), axis=-1)))
        p = np.concatenate(o); b = (p * bad).sum(-1)[on]; top = np.take_along_axis(bad, p.argmax(-1)[..., None], -1)[..., 0][on]; g = b.reshape(-1); base = g if base is None else base; d = g - base
        print(f"{n:5} {'/'.join(f.split('/')[-2:]):34} {on.sum():6} sides: weight on ruled-out kinds {100*g.mean():5.1f}% ({100*d.mean():+.1f} +- {100*1.96*d.std()/max(1,(len(d)/4))**.5:.1f}), over half on {100*(g>.5).mean():.1f}%, first choice ruled out {100*top.mean():.1f}%")
