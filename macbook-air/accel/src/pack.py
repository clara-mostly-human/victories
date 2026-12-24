"""pack.py NET.json OUT.json: the same network with its numbers cut to 6 digits, a third of the size; prints the largest change of an answer on random inputs"""
import sys, json, numpy as np
j = json.load(open(sys.argv[1])); w = [float(f"{x:.6g}") for x in j["w"]]; IN, C, h1, h2 = 643, 68, j["h1"], j["h2"]; act = lambda z: z / (1 + np.abs(z))
def run(w, x):
    w = np.array(w, np.float64); at = 0; P = []
    for s in [(IN, h1), (h1,), (h1, h2), (h2,), (h2,), (1,), (h2, C), (C,)]: k = int(np.prod(s)); P.append(w[at:at + k].reshape(s)); at += k
    h = act(act(x @ P[0] + P[1]) @ P[2] + P[3]); return np.concatenate([(h @ P[4] + P[5])[:, None], h @ P[6] + P[7]], 1)
r = np.random.default_rng(1); x = r.random((256, IN)) * (r.random((256, IN)) < .1); print("largest change", np.abs(run(w, x) - run(j["w"], x)).max())
json.dump({**j, "w": w}, open(sys.argv[2], "w"), separators=(",", ":"))
