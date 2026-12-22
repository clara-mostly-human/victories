# games.py FILE...: what the noted games look like, by kind and ticks to go
import sys, struct, collections, numpy as np
def read(f, most=1 << 60):
    b = memoryview(open(f, 'rb').read()); at = 0; out = []
    while at + 16 <= len(b) and len(out) < most:
        k, r, m, n = struct.unpack_from('<4I', b, at); at += 16
        if at + 8 * m * n > len(b): break
        out.append((k, r, np.frombuffer(b, '<f8', m * n, at).reshape(m, n))); at += 8 * m * n
    return out
if __name__ == '__main__':
    q = lambda v: ' '.join(f'{x:.0f}' for x in np.percentile(v, [10, 50, 90, 99, 100]))
    by = collections.defaultdict(list)
    for f in sys.argv[1:]:
        for k, r, a in read(f): by[k, r].append(a)
    for (k, r), l in sorted(by.items()):
        rows, cols = [a.shape[0] for a in l], [a.shape[1] for a in l]
        lo = np.array([a.min(1).max() for a in l]); hi = np.array([a.max(0).min() for a in l])
        whole = np.mean([np.all(a == np.round(a)) for a in l]); big = max(np.abs(a).max() for a in l)
        print(f'kind {k} r {r}: {len(l)} games; rows {q(rows)}; columns {q(cols)}; cells {q([a.size for a in l])}; no mixing {np.mean(hi - lo < 1e-9):.2f}; whole numbers {whole:.2f}; largest {big:.0f}; floor to ceiling {q(10 * (hi - lo))} (tenths)')
