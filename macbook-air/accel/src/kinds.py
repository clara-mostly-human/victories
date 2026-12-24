"""kinds.py LESSONS.bin NET...: what kinds of turn networks put their weight on, over ordinary held-out positions (and what the lessons say)"""
import sys, json, numpy as np, mlx.core as mx
mx.set_memory_limit(4 << 30); IN, C, PAD = 643, 68, 128
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
r = np.array(np.memmap(sys.argv[1], dtype=rec, mode="r")[:20000]); legal = r["legal"].astype(bool); tot = r["pol"].astype(np.float32).sum(-1)
on = (tot > 0) & (legal.sum(-1) >= 2); act = lambda z: z / (1 + mx.abs(z))
def show(name, p):
    p = p[on]; m = p.reshape(-1, C // 4, 4); g = np.stack([m[:, 0], m[:, 1:9].sum(1), m[:, 9:].sum(1)], 1).mean(0)
    print(f"{name:34} stand and do nothing {100 * g[0, 0]:5.2f}%, stand and attack {100 * g[0, 1:].sum():5.2f}, step only {100 * g[1, 0]:5.2f}, step and attack {100 * g[1, 1:].sum():5.2f}, dash {100 * g[2].sum():5.2f}; ranged/frost/repulsor {', '.join(f'{100 * v:.2f}' for v in g[:, 1:].sum(0))}; first choice nothing {100 * (p.argmax(-1) == 0).mean():.2f}%; spread {np.exp(-(p * np.log(np.maximum(p, 1e-9))).sum(-1)).mean():.2f} kinds, weight on the first {100 * p.max(-1).mean():.1f}%")
show("the search's shares in the lessons", (r["pol"] / np.maximum(tot, 1)[..., None]).astype(np.float32))
for f in sys.argv[2:]:
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    o = []
    for a in range(0, len(r), 4096):
        q = r[a:a + 4096]; n = len(q); z = mx.zeros((2 * n, IN)); x = z.at[mx.arange(2 * n)[:, None], mx.array(q["v"]["i"].reshape(2 * n, PAD).astype(np.int32))].add(mx.array(q["v"]["x"].reshape(2 * n, PAD).astype(np.float32)))
        lo = (act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[6] + P[7]).reshape(n, 2, C); o.append(np.array(mx.softmax(mx.where(mx.array(legal[a:a + 4096]), lo, -1e9), axis=-1)))
    show("/".join(f.split("/")[-2:]), np.concatenate(o))
