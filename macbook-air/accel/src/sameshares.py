"""sameshares.py EARNED.bin NAME=OTHER.bin...: how far other versions of the same lessons are from the earned shares (same positions in the same order)"""
import sys, numpy as np
rec = np.dtype([("v", [("i", "<u2", 128), ("x", "<f2", 128)], 2), ("legal", "u1", (2, 68)), ("pol", "u1", (2, 68)), ("t", "<f4")])
L = lambda f: np.memmap(f, dtype=rec, mode="r"); a = L(sys.argv[1]); on = (np.array(a["legal"]).sum(-1) >= 2) & (np.array(a["pol"]).astype(int).sum(-1) > 0)
P = lambda r: (lambda p: p / np.maximum(p.sum(-1, keepdims=True), 1))(np.array(r["pol"]).astype(np.float64))[on]
sp = lambda p: np.exp(-(p * np.log(np.maximum(p, 1e-12))).sum(-1)); e = P(a); print(f"{len(a)} positions, {on.sum()} sides; earned: spread {sp(e).mean():.2f} kinds, first {100*e.max(-1).mean():.1f}%, kinds with a share {(e>0).sum(-1).mean():.1f}")
for q in sys.argv[2:]:
    n, f = q.split("="); b = L(f); assert len(b) == len(a) and all((np.array(b["v"]["i"][k:k+4000]) == np.array(a["v"]["i"][k:k+4000])).all() for k in range(0, len(a), 40000)); p = P(b); d = abs(p - e).sum(-1) / 2
    print(f"   {n:10} weight in another place {100*d.mean():.2f}% (half {100*np.median(d):.2f}, one in ten over {100*np.quantile(d,.9):.2f}); spread {sp(p).mean():.2f}, first {100*p.max(-1).mean():.1f}%, kinds {(p>0).sum(-1).mean():.1f}; same first choice {100*(p.argmax(-1)==e.argmax(-1)).mean():.1f}%")
