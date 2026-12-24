"""unseen.py NAME...: weight on the ranged attacks (kinds 1 to 3 of attack) by whether the fighters see each other"""
import sys, numpy as np
C, PAD = 68, 128
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
for n in sys.argv[1:]:
    r = np.memmap(f"data/val/kind/{n}/test.bin", dtype=rec, mode="r"); K = np.fromfile(f"data/val/kind/{n}.i32", dtype="<i4").reshape(-1, 4); assert len(K) == len(r)
    p = np.array(r["pol"]).astype(float); p /= np.maximum(p.sum(-1, keepdims=True), 1); g = np.array(r["legal"]) > 0; see = K[:, 1] > 0; o = f"{n}: seen {100 * see.mean():.1f}%"
    for nm, b in (("seen", see), ("unseen", ~see)):
        o += f" | {nm}: " + ", ".join(f"attack {a} legal {100 * g[b][:, :, a::4].any(-1).mean():.1f}% weight {100 * p[b][:, :, a::4].sum(-1).mean():.2f}%" for a in (1, 2, 3))
    print(o)
