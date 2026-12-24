import numpy as np, time, sys
rec = np.dtype([("v", [("i", "<u2", 128), ("x", "<f2", 128)], 2), ("legal", "u1", (2, 68)), ("pol", "u1", (2, 68)), ("t", "<f4")])
t0 = time.time(); ps = [f"data/{d}/e1c3.bin" for d in ("sp-columns", "sp-columns-more")]
r = [np.array(np.memmap(p, dtype=rec, mode="r")[1::2]) for p in ps]
for p, x in zip(ps, r):
    print(p, len(x), "positions, target mean %.4f sd %.4f" % (x["t"].mean(), x["t"].std()), "legal kinds %.2f" % x["legal"].sum(-1).mean(), "taught share %.3f" % (x["pol"].sum(-1) > 0).mean(), "inputs/view %.1f" % (x["v"]["x"] != 0).sum(-1).mean())
print("%.1f s" % (time.time() - t0))
