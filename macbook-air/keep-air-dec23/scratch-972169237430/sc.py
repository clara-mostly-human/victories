p = "/Users/me/Projects/victris/accel/src/score.py"; s = open(p).read()
a = """print(f"{len(n)} games"""; assert s.count(a) == 1
s = s.replace(a, """if all(__import__("os").path.exists(f + ".i32") for f in F): # tick, in sight, tiles apart, hp difference
    K = np.concatenate([np.fromfile(f + ".i32", dtype="<i4").reshape(-1, 4) for f in F]); assert len(K) == len(T); see, near = K[:, 1] > 0, K[:, 2] <= 7
    B += [("in sight", see), ("out of sight, 7 or nearer", ~see & near), ("out of sight, farther", ~see & ~near)]
""" + a)
open(p, "w").write(s)
