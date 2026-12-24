"""lescheck.py DIR...: what the taught moves of laid-out lessons look like, set beside each other"""
import numpy as np, sys, glob
rec = np.dtype([("v", [("i", "<u2", 128), ("x", "<f2", 128)], 2), ("legal", "u1", (2, 68)), ("pol", "u1", (2, 68)), ("t", "<f4")])
P = []
for d in sys.argv[1:]:
    r = np.array(np.memmap(sorted(glob.glob(d + "/e0c*.bin"))[0], dtype=rec, mode="r")[:200000])
    p = r["pol"].astype(np.float64); s = p.sum(-1, keepdims=True); on = s[..., 0] > 0; p = (p / np.maximum(s, 1))[on]
    P.append(p.mean(0)); q = np.where(p > 0, p, 1)
    print(f"{d}: {len(r)} positions, target mean {r['t'].mean():.4f} sd {r['t'].std():.4f}, legal kinds {r['legal'].sum(-1).mean():.2f}, taught {on.mean():.3f}, top share {p.max(-1).mean():.3f}, entropy {-(p*np.log(q)).sum(-1).mean():.3f}, taught but illegal {((r['pol']>0)&(r['legal']==0)).sum()}")
for i in range(1, len(P)): print("half the sum of share differences by turn kind, against the first: %.3f; largest kinds" % (abs(P[i]-P[0]).sum()/2), [(int(k), round(P[0][k],3), round(P[i][k],3)) for k in np.argsort(-P[0])[:6]])
