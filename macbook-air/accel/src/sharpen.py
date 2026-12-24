"""sharpen.py NET.json OUT.json FACTOR: the same network with its turn scores multiplied by FACTOR before they become shares (order of turns and the value unchanged)"""
import sys, json, numpy as np
j = json.load(open(sys.argv[1])); h1, h2, f = j["h1"], j["h2"], float(sys.argv[3]); IN, C = 643, 68
w = np.array(j["w"], np.float32); k = h2 * C + C
assert len(w) == IN * h1 + h1 + h1 * h2 + h2 + h2 + 1 + k, len(w)
w[-k:] *= f; j["w"] = [float(f"{v:.6g}") for v in w]; json.dump(j, open(sys.argv[2], "w"))
