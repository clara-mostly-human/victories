"""widen.py NET.json H1 H2 OUT.json [SEED]: the same network with more units: it says exactly the same at the start; the new units see the inputs (and the old units) with
small random weights, and nothing listens to them yet, so training can put them to use"""
import sys, json, numpy as np
IN, C = 643, 68; j = json.load(open(sys.argv[1])); H1, H2 = int(sys.argv[2]), int(sys.argv[3]); h1, h2 = j["h1"], j["h2"]; w = np.array(j["w"]); at = 0; P = []; r = np.random.default_rng(int(sys.argv[5]) if len(sys.argv) > 5 else 1)
for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(w[at:at + k].reshape(s)); at += k
def new(like, shape): return r.normal(0, like.std(), shape)
w1 = np.concatenate([P[0], new(P[0], (IN, H1 - h1))], 1); b1 = np.concatenate([P[1], new(P[1], H1 - h1)])
w2 = np.zeros((H1, H2)); w2[:h1, :h2] = P[2]; w2[:, h2:] = new(P[2], (H1, H2 - h2)) * np.sqrt(h1 / H1); b2 = np.concatenate([P[3], new(P[3], H2 - h2)])
o = [w1, b1, w2, b2, np.concatenate([P[4], np.zeros(H2 - h2)]), P[5], np.concatenate([P[6], np.zeros((H2 - h2, C))]), P[7]]
act = lambda z: z / (1 + np.abs(z)); f = lambda P, x: (lambda h: np.concatenate([(h @ P[4] + P[5])[:, None], h @ P[6] + P[7]], 1))(act(act(x @ P[0] + P[1]) @ P[2] + P[3])); x = r.random((32, IN)) * (r.random((32, IN)) < .1); assert np.allclose(f(P, x), f(o, x))
json.dump({**j, "h1": H1, "h2": H2, "note": {"widened": sys.argv[1]}, "w": np.concatenate([q.reshape(-1) for q in o]).tolist()}, open(sys.argv[4], "w")); print("widened", sys.argv[1], h1, h2, "to", H1, H2)
