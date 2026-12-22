# firstorder.py FILE KIND R MAX: how many rounds of plain "matrix times mix" methods the noted games need until the proven
# bounds are 0.1, 0.01 hp apart (what the matrix hardware can do is A times Y; this says how often it would have to)
import sys, numpy as np
sys.path.insert(0, 'src'); from games import read
f, kind, r, most = sys.argv[1], *map(int, sys.argv[2:5])
G = [a for k, t, a in read(f) if k == kind and (r == 0 or t == r) and max(a.shape) <= most and a.min(1).max() < a.max(0).min() - 1e-9]
rng = np.random.default_rng(1); G = [G[i] for i in rng.permutation(len(G))[:400]]
B = len(G); A = np.zeros((B, most, most)); mr = np.zeros((B, most), bool); mc = np.zeros((B, most), bool)
span = np.array([a.max() - a.min() for a in G]); low = np.array([a.min() for a in G])
for i, a in enumerate(G):
    A[i, :a.shape[0], :a.shape[1]] = (a - low[i]) / span[i]; mr[i, :a.shape[0]] = 1; mc[i, :a.shape[1]] = 1
T = A.transpose(0, 2, 1); ax = lambda x: np.einsum('bij,bi->bj', A, x); ay = lambda y: np.einsum('bij,bj->bi', A, y)
norm = lambda q, m: np.where(q.sum(1, keepdims=True) > 0, q / np.maximum(q.sum(1, keepdims=True), 1e-300), m / m.sum(1, keepdims=True))
def run(pred, rounds, power=2):
    Rx, Ry = np.zeros((B, most)), np.zeros((B, most)); lx, ly = np.zeros((B, most)), np.zeros((B, most)); sx, sy = Rx.copy(), Ry.copy()
    best = np.full(B, 1e9); at = {.1: np.full(B, np.inf), .01: np.full(B, np.inf)}
    lo, hi = np.full(B, -1e9), np.full(B, 1e9)
    x, y = norm(Rx, mr), norm(Ry, mc)
    for t in range(1, rounds + 1):
        u = ay(y); g = np.where(mr, u - (u * x).sum(1, keepdims=True), 0); Rx = np.where(mr, np.maximum(Rx + g, 0), 0)
        x = norm(np.where(mr, np.maximum(Rx + (g if pred else 0), 0), 0), mr)
        v = -ax(x); g = np.where(mc, v - (v * y).sum(1, keepdims=True), 0); Ry = np.where(mc, np.maximum(Ry + g, 0), 0)
        y = norm(np.where(mc, np.maximum(Ry + (g if pred else 0), 0), 0), mc)
        w = t ** power; sx += w * x; sy += w * y
        if t & (t - 1) == 0 or t % 32 == 0:
            for X, Y in ((x, y), (norm(sx, mr), norm(sy, mc))):
                lo = np.maximum(lo, np.where(mc, ax(X), 1e9).min(1)); hi = np.minimum(hi, np.where(mr, ay(Y), -1e9).max(1))
            gap = (hi - lo) * span
            for e in at: at[e] = np.where((gap <= e) & np.isinf(at[e]), t, at[e])
    return at
for name, pred in (('regret matching+', False), ('predictive regret matching+', True)):
    at = run(pred, 2048)
    print(f'kind {kind} r {r} up to {most}: {B} games, {name}:', '; '.join(f'{e} hp: rounds half {np.median(a):.0f}, 90% {np.percentile(a, 90):.0f}, not in 2048 {np.isinf(a).mean():.3f}' for e, a in at.items()))
