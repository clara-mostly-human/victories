import sys, numpy as np
PAD, C = 128, 68
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
for f in sys.argv[1:]:
    r = np.memmap(f, dtype=rec, mode="r"); p = np.array(r["pol"]).astype(float); L = np.array(r["legal"]).astype(bool); s = p.sum(-1); on = (s > 0) & (L.sum(-1) >= 2)
    q = p / np.maximum(s, 1)[..., None]; H = -(q * np.log(np.where(q > 0, q, 1))).sum(-1)
    print(f, len(r), "sides with shares", (s > 0).mean().round(3), "taught", on.mean().round(3), "entropy", H[on].mean().round(4), "kinds with a share", (p > 0).sum(-1)[on].mean().round(2), "on offer", L.sum(-1)[on].mean().round(2), "one kind only", ((L.sum(-1) == 1).mean()).round(3), "share off the list", (p * ~L).sum())
