"""chance.py FILE LINES[,LINES] NAMES: how much of what separates a network from its lessons is chance (netbench chance).
Two searches A, B of the same position in mirror images: the squared distance of the network from the search's typical answer is the
mean of (net - A)(net - B); half of (A - B)^2 is what differs from one search to the next. The same between two numbers of lines."""
import sys, json, numpy as np
R = [json.loads(l) for l in open(sys.argv[1]) if l.endswith('}\n')]; L = sys.argv[2].split(","); N = sys.argv[3].split(",")
A, B, O = (np.array([r[k] for r in R]) for k in ("a", "b", "own")); g = np.array([r["i"] for r in R]); VA, VB = np.array([r["va"] for r in R]), np.array([r["vb"] for r in R])
def pm(v):
    m = v.mean(); u, k = np.unique(g, return_inverse=True); c = np.bincount(k, v - m); return f"{1e3*m:6.1f} +- {1e3*1.96*np.sqrt((c**2).sum())/len(v):.1f}"
tv = lambda p, q: 100 * abs(p - q).sum(-1).mean() / 2
sp = lambda p: np.exp(-(p * np.log(np.maximum(p, 1e-12))).sum(-1)).mean()
print(f"{len(R)} sides of {len(set(g))} positions. Squared distances x1000")
for j, l in enumerate(L):
    print(f"{l} lines: spread {sp(A[:, j]):.2f} kinds, first {100*A[:, j].max(-1).mean():.1f}%; two searches: weight elsewhere {tv(A[:, j], B[:, j]):.1f}%, same first choice {100*(A[:, j].argmax(-1) == B[:, j].argmax(-1)).mean():.1f}%; chance (one search) {pm(((A[:, j]-B[:, j])**2).sum(-1)/2)}; value of the two apart {abs(VA[:, j]-VB[:, j]).mean():.4f}")
    for n, o in zip(N, O.transpose(1, 0, 2)): print(f"     {n:14} from the typical answer {pm(((o-A[:, j])*(o-B[:, j])).sum(-1))}; weight elsewhere {(tv(o, A[:, j])+tv(o, B[:, j]))/2:.1f}%, same first choice {50*((o.argmax(-1) == A[:, j].argmax(-1)).mean()+(o.argmax(-1) == B[:, j].argmax(-1)).mean()):.1f}%; spread {sp(o):.2f}")
for j in range(len(L)):
    for k in range(j + 1, len(L)): print(f"{L[j]} against {L[k]} lines, typical answers: {pm(((A[:, j]-A[:, k])*(B[:, j]-B[:, k])).sum(-1))}; weight elsewhere (same image) {(tv(A[:, j], A[:, k])+tv(B[:, j], B[:, k]))/2:.1f}%, same first choice {50*((A[:, j].argmax(-1) == A[:, k].argmax(-1)).mean()+(B[:, j].argmax(-1) == B[:, k].argmax(-1)).mean()):.1f}%; value {((VA[:, j]-VA[:, k])*(VB[:, j]-VB[:, k])).mean()*1e3:.2f}")
