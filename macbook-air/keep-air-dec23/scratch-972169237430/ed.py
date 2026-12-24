p = "/Users/me/Projects/victris/accel/src/mlx_tune2.py"; s = open(p).read()
def sub(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a); s = s.replace(a, b)
sub("""def step(P, M, V, D, lr, c1, c2):
    l, G = grad(P, full(D[0], D[1]), *D[2:]);""", """# FROM=NET[+NET]: a bigger network (or several, averaged) as teacher: the shares taught are KD parts of its own and the rest the lesson's, the score KDV
# parts of its own; where a lesson has no shares or no result, the teacher's alone
FROM, KD, KDV = os.environ.get("FROM"), env("KD", 0.5), env("KDV", env("KD", 0.5)); TE = []
for f in (FROM.split("+") if FROM else []):
    q = json.load(open(f)); a1, a2 = q["h1"], q["h2"]; u = np.array(q["w"], np.float32); at = 0; TE.append([])
    for s in [(IN, a1), (a1,), (a1, a2), (a2,), (a2,), (1,), (a2, C), (C,)]: k = int(np.prod(s)); TE[-1].append(mx.array(u[at:at + k].reshape(s))); at += k
    assert at == len(u)
def soft(X, D):
    legal, on, pi, t, has = D[:5]; n = X.shape[0] // 2; q = 0; d = 0
    for Q in TE:
        a = act(act(X @ Q[0] + Q[1]) @ Q[2] + Q[3]); g = (a @ Q[4] + Q[5]).reshape(n, 2); d = d + g[:, 0] - g[:, 1]
        q = q + mx.softmax(mx.where(legal, (a @ Q[6] + Q[7]).reshape(n, 2, C), -1e9), axis=-1)
    q = q / len(TE); v = mx.sigmoid(d / len(TE)); w = (KD * on + (1 - on))[..., None]
    return [legal, (legal.sum(-1) >= 2).astype(mx.float32), (1 - w) * pi + w * q, (1 - KDV * has - (1 - has)) * t + (KDV * has + (1 - has)) * v, mx.ones_like(has)] + list(D[5:])
def step(P, M, V, D, lr, c1, c2):
    X = full(D[0], D[1]); D = D[:2] + (soft(X, D[2:]) if TE else D[2:]); l, G = grad(P, X, *D[2:]);""")
sub('"hpw": HPW}', '"hpw": HPW, "from": FROM, "kd": KD if FROM else 0, "kdv": KDV if FROM else 0}')
open(p, "w").write(s)
