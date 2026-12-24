"""swap.py SCORE.json SHARES.json OUT.json: one network with the score of the first and the shares of the second, exactly (the two stand side by side
inside, so it is twice as wide: for matches at equal lines, not for speed). Checks itself on random inputs."""
import sys, json, numpy as np
IN, C = 643, 68; act = lambda z: z / (1 + np.abs(z))
def load(f):
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"]); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(w[at:at + k].reshape(s)); at += k
    assert at == len(w); return j, P
def run(P, x): h = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); return h @ P[4] + P[5], h @ P[6] + P[7]
(ja, a), (jb, b) = load(sys.argv[1]), load(sys.argv[2]); z = np.zeros
o = [np.concatenate([a[0], b[0]], 1), np.concatenate([a[1], b[1]]), np.block([[a[2], z((a[2].shape[0], b[2].shape[1]))], [z((b[2].shape[0], a[2].shape[1])), b[2]]]), np.concatenate([a[3], b[3]]),
     np.concatenate([a[4], z(len(b[4]))]), a[5], np.concatenate([z(a[6].shape), b[6]]), b[7]]
x = np.random.default_rng(1).random((64, IN)) * (np.random.default_rng(2).random((64, IN)) < 0.1); g, l = run(o, x); assert np.allclose(g, run(a, x)[0]) and np.allclose(l, run(b, x)[1])
json.dump({**ja, "h1": o[1].size, "h2": o[3].size, "note": {"score": sys.argv[1], "shares": sys.argv[2]}, "w": np.concatenate([q.reshape(-1) for q in o]).tolist()}, open(sys.argv[3], "w")); print(sys.argv[3], o[1].size, o[3].size, "score of", sys.argv[1], "shares of", sys.argv[2])
