"""heldside.py IN OUT: of netbench after's files, the solved positions of games never taught (one in five, netbench exact's choice)"""
import sys, numpy as np
def held(g):
    h = 0xcbf29ce484222325
    for b in g.encode(): h = ((h ^ b) * 0x100000001b3) & 0xffffffffffffffff
    return (h >> 20 & 0xffff) % 5 == 0
i, o = sys.argv[1:3]; T = open(i + ".txt").read().splitlines(); M = np.fromfile(i + ".meta", dtype="<i4").reshape(-1, 8); R = np.memmap(i + ".bin", dtype=np.uint8, mode="r").reshape(-1, 1024)
k = np.array([held(t.split()[0]) for t in T]); new = np.cumsum(k) - 1; on = k[M[:, 0]]; m = M[on].copy(); m[:, 0] = new[m[:, 0]]; m.tofile(o + ".meta"); np.array(R[on]).tofile(o + ".bin")
open(o + ".txt", "w").write("".join(t + "\n" for t, h in zip(T, k) if h)); print(k.sum(), "of", len(T), "sides,", on.sum(), "positions after")
