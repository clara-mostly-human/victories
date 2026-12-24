"""spent.py AFTER SLIM.jsonl OLD NET...: among turns equally good over the solved ticks (netbench after: good ones), how a net rates the kinds of turn a tick later, in chance to win
(points of 100), each less the mean of the same side's good turns without attack or dash; and among bad ones too"""
import sys, json, numpy as np, mlx.core as mx
if len(sys.argv) > 1: mx.set_default_device(mx.cpu)
IN, C, PAD = 643, 68, 128; f = sys.argv[1]; M = np.fromfile(f + ".meta", dtype="<i4").reshape(-1, 8); R = np.fromfile(f + ".bin", dtype=np.uint8).reshape(-1, 2, 512); T = [l.split() for l in open(f + ".txt")]
I = R[:, :, :256].copy().view("<u2").astype(np.int32); X = R[:, :, 256:].copy().view("<f2").astype(np.float32); act = lambda z: z / (1 + mx.abs(z)); side = np.where(M[:, 1] == 0, 1, -1)
J = {}
for l in open(sys.argv[2]): d = json.loads(l); J[d["game"], str(d["tick"])] = d
def kind(i): 
    g, t, s = T[M[i, 0]][:3]; d = J[g, t]; q = d["turns_us" if int(s) == d["us"] else "turns_them"][M[i, 2]]
    return (q[2] or "") + ("+dash" if q[1] else "+step" if q[0] else "")
K = np.array([kind(i) or "nothing" for i in range(len(M))]); quiet = np.isin(K, ["nothing", "+step"])
def win(net):
    j = json.load(open(net)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"], np.float32); at = 0; P = []; V = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,)]: k = int(np.prod(s)); P.append(mx.array(w[at:at + k].reshape(s))); at += k
    for a in range(0, len(I), 4096):
        n = len(I[a:a + 4096]); x = mx.zeros((2 * n, IN)).at[mx.arange(2 * n)[:, None], mx.array(I[a:a + 4096].reshape(2 * n, PAD))].add(mx.array(X[a:a + 4096].reshape(2 * n, PAD)))
        o = (act(act(x @ P[0] + P[1]) @ P[2] + P[3]) @ P[4] + P[5]).reshape(n, 2); V.append(np.array(o[:, 0] - o[:, 1]))
    v = 1 / (1 + np.exp(-side * np.concatenate(V))); return np.where(M[:, 7] == 9, v, (M[:, 7] + 1) / 2)
p = M[:, 4] / 1e6; names = sys.argv[3:]; W = {n: win(n) for n in names}; n = len(T)
for good in (1, 0):
    print("turns that lose nothing over 5 ticks" if good else "turns that surely give up more than 2 hp"); b = (M[:, 3] == good); q = (M[:, 3] == 1) & quiet; den = np.bincount(M[q, 0], p[q], n); ok = den > 0
    for k in sorted(set(K), key=lambda k: -(K[b] == k).sum())[:12]:
        u = b & (K == k) & ok[M[:, 0]]
        if u.sum() < 200: continue
        out = []
        for z in names:
            base = np.bincount(M[q, 0], (p * W[z])[q], n) / np.maximum(den, 1e-9); m = np.bincount(M[u, 0], (p * W[z])[u], n) / np.maximum(np.bincount(M[u, 0], p[u], n), 1e-9); h = np.bincount(M[u, 0], p[u], n) > 0; d = 100 * (m - base)[h]; out.append(f"{z.split('/')[-1][:10]} {d.mean():+.2f} +- {1.96 * d.std() / np.sqrt(len(d)):.2f}")
        print(f"  {k:18} {h.sum():5} sides: " + "; ".join(out), flush=True)
