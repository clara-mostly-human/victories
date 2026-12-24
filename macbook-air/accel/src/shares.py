"""shares.py DIR...: what the shares in laid-out held-out lessons look like: how many turns are legal, how many got any share, how much of the weight sits on small shares.
Forced (plain) visits show as many turns with small shares; earned ones leave most of them at nothing."""
import sys, numpy as np
C, PAD = 68, 128
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
for d in sys.argv[1:]:
    r = np.memmap(d + "/test.bin", dtype=rec, mode="r"); p = np.array(r["pol"]).reshape(-1, C).astype(float); g = np.array(r["legal"]).reshape(-1, C) > 0
    s = p.sum(-1); has = s > 0; p, g, s = p[has], g[has], s[has]; q = p / s[:, None]; n = g.sum(-1); k = (q > 0).sum(-1)
    H = -(np.where(q > 0, q * np.log(np.where(q > 0, q, 1)), 0)).sum(-1)
    print(f"{d:28} {len(r):6} positions, shares on {has.mean():.3f}; sum of a row {s.mean():.0f}; legal {n.mean():.1f}, with a share {k.mean():.1f} ({(k / n).mean():.3f}); entropy {H.mean():.4f}; biggest {q.max(-1).mean():.3f}; weight on shares under 2% {np.where(q < .02, q, 0).sum(-1).mean():.4f}, 2 to 5% {np.where((q >= .02) & (q < .05), q, 0).sum(-1).mean():.4f}; result target {np.array(r['t']).mean():.3f}")
