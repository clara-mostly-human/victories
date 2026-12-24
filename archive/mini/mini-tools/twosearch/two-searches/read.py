# read.py ALONE FIRST SECOND: what the batches of a search did on the GPU, alone and beside another search (logs of `speed` with GPUSEARCH_LOG)
# a line of a log: handed over, taken by the driver, began on the GPU, ended there, seen by the core (seconds, one clock for all)
import sys, bisect, statistics as st
def read(p): return sorted([x for x in (tuple(map(float, l.split())) for l in open(p)) if len(x) == 5 and x[2] > 0], key=lambda x: x[2])
us = lambda x: f"{1e6*st.median(x):.0f} us ({len(x)} batches)" if x else "none"
def union(iv):
    out = []
    for a, b in sorted(iv):
        if out and a <= out[-1][1]: out[-1][1] = max(out[-1][1], b)
        else: out.append([a, b])
    return out
def busy(v): return sum(b - a for a, b in union([(x[2], x[3]) for x in v]))
def one(name, v, lo, hi):
    v = [x for x in v if lo <= x[2] and x[3] <= hi]
    ready = [(b[2] - a[3], b[2] - b[0]) for a, b in zip(v, v[1:]) if a[3] - b[0] > 2e-4 and b[2] - a[3] < 5e-3]
    print(f"{name}: {len(v)} batches in {hi-lo:.1f} s, on the GPU {100*busy(v)/(hi-lo):.0f}% of the time, one takes {us([x[3]-x[2] for x in v])}; in line 0.2 ms ahead: the GPU goes on to it after {us([g for g, _ in ready])}")
    return v
def over(a, b, V, S):
    i, t = bisect.bisect_left(S, a - 0.02), 0
    while i < len(V) and V[i][2] < b:
        t += max(0, min(b, V[i][3]) - max(a, V[i][2])); i += 1
    return t
v = read(sys.argv[1]); one("alone", v, v[0][2], v[-1][3])
if len(sys.argv) > 3:
    A, B = read(sys.argv[2]), read(sys.argv[3])
    lo, hi = max(A[0][2], B[0][2]), min(A[-1][3], B[-1][3])
    A, B = one("first of two", A, lo, hi), one("second of two", B, lo, hi)
    both = busy(A) + busy(B) - busy(A + B)
    print(f"both on the GPU at once {100*both/(hi-lo):.0f}% of the time ({100*busy(A)*busy(B)/(hi-lo)**2:.0f}% if they took no notice of each other), at least one {100*busy(A+B)/(hi-lo):.0f}%")
    for V, W, n in ((A, B, "first"), (B, A, "second")):
        S = [x[2] for x in W]; p = [(b[3] - b[2], over(b[2], b[3], W, S)) for b in V]
        gaps = [(b[2] - a[3], over(a[3], b[2], W, S)) for a, b in zip(V, V[1:]) if a[3] - b[0] > 2e-4 and 2e-5 < b[2] - a[3] < 5e-3]
        print(f"{n}: a batch with the GPU to itself {us([e for e, o in p if o == 0])}, beside the other's all the time {us([e for e, o in p if o > 0.9 * e])}")
        if gaps: print(f"   ready, and began 20 us or more after its turn: {len(gaps)} of {len(V)}, {1e3*sum(g for g, _ in gaps):.0f} ms in all; the other was on the GPU for {100*sum(o for _, o in gaps)/sum(g for g, _ in gaps):.0f}% of that")
