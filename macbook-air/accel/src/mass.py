"""mass.py LAID_OUT_HELD.bin NET...: of the kinds of turn a network would choose on solved positions of games never taught: its weight on the good kinds
(those the exact answers name), and how often its first choice is one. Margins by position (every four images one)."""
import sys, json, numpy as np, mlx.core as mx
IN, C, PAD = 643, 68, 128; act = lambda z: z / (1 + mx.abs(z))
r = np.fromfile(sys.argv[1], dtype=np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])); n = len(r); on = r["pol"].sum(-1) > 0; good = r["pol"] > 0
for f in sys.argv[2:]:
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    x = mx.zeros((2 * n, IN)).at[mx.arange(2 * n)[:, None], mx.array(r["v"]["i"].reshape(2 * n, PAD).astype(np.int32))].add(mx.array(r["v"]["x"].reshape(2 * n, PAD).astype(np.float32)))
    l = act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[6] + P[7]; l = mx.where(mx.array(r["legal"].reshape(2 * n, C) > 0), l, -1e9); p = np.array(mx.softmax(l, -1)).reshape(n, 2, C)
    m = (p * good).sum(-1); t = np.take_along_axis(good, p.argmax(-1)[..., None], -1)[..., 0]; s = lambda q: f"{100 * q[on].mean():.1f}% +- {196 * q[on].std() / np.sqrt(on.sum() / 4):.1f}"
    print(f"{'/'.join(f.split('/')[-2:]):26} weight on good kinds {s(m)}; first choice good {s(t.astype(float))}; good kinds under 10%: {100 * (m[on] < 0.1).mean():.1f}%", flush=True)
