"""merge.py OUT.json NET.json NET.json...: one network that says the average of several (their scores and their numbers for each kind of turn), exactly: they stand side by side inside"""
import sys, json, numpy as np
IN, C = 643, 68; act = lambda z: z / (1 + np.abs(z)); N = []
for f in sys.argv[2:]:
    j = json.load(open(f)); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"]); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(w[at:at + k].reshape(s)); at += k
    N.append(P)
k = len(N); H1, H2 = sum(len(P[1]) for P in N), sum(len(P[3]) for P in N); w2 = np.zeros((H1, H2)); a = b = 0
for P in N: w2[a:a + len(P[1]), b:b + len(P[3])] = P[2]; a += len(P[1]); b += len(P[3])
o = [np.concatenate([P[0] for P in N], 1), np.concatenate([P[1] for P in N]), w2, np.concatenate([P[3] for P in N]), np.concatenate([P[4] for P in N]) / k, sum(P[5] for P in N) / k, np.concatenate([P[6] for P in N]) / k, sum(P[7] for P in N) / k]
run = lambda P, x: (lambda h: np.concatenate([(h @ P[4] + P[5])[:, None], h @ P[6] + P[7]], 1))(act(act(x @ P[0] + P[1]) @ P[2] + P[3])); r = np.random.default_rng(1); x = r.random((32, IN)) * (r.random((32, IN)) < .1); assert np.allclose(run(o, x), sum(run(P, x) for P in N) / k)
json.dump({**j, "h1": H1, "h2": H2, "note": {"average of": sys.argv[2:]}, "w": np.concatenate([q.reshape(-1) for q in o]).tolist()}, open(sys.argv[1], "w")); print(sys.argv[1], H1, H2)
