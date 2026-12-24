import sys, numpy as np
C, PAD = 68, 128
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f2", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
L = [l.split() for l in open(sys.argv[1]) if l[:1].isdigit()]; print("first line", L[0])
D = "/Users/me/Projects/victris/accel/data/val/kind/"
for c, col in ((2, -2), (0, -1)):
    r = np.memmap(f"{D}cov{c}/test.bin", dtype=rec, mode="r"); K = np.fromfile(f"{D}cov{c}.i32", dtype="<i4").reshape(-1, 4); n = 0; bad = 0; tick = 0; extra = 0
    m = min(len(L) // 2, len(r))
    for i, l in enumerate(L[:2 * m]):
        q = r[i // 2]; f = int(l[2]); tick += K[i // 2, 0] != int(l[1]); mine = sum(1 << k for k in range(C) if q["legal"][f][k]); want = int(l[col], 16)
        given = sum(1 << k for k in range(C) if q["pol"][f][k]); n += 1; bad += mine != (want | given); extra += (given & ~want) != 0
    print(f"rule {c}: {n} lessons compared, tick differs in {tick}, list differs in {bad} (kinds with a share outside the rule in {extra})")
