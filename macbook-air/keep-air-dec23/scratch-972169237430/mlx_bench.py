"""MLX on the M5 GPU: raw matmul rates and the pvnet (635->128->64->1+68) scored and trained in bulk."""
import time, sys
import mlx.core as mx
import mlx.nn as nn
import mlx.optimizers as optim

def timeit(f, reps):
    f(); f()  # warm
    t = time.perf_counter()
    for _ in range(reps):
        f()
    return (time.perf_counter() - t) / reps

print("mlx", mx.__version__, mx.default_device())

# 1. raw matmul rates
for n in (1024, 2048, 4096):
    for dt in (mx.float32, mx.float16, mx.bfloat16):
        a = mx.random.normal((n, n)).astype(dt); b = mx.random.normal((n, n)).astype(dt); mx.eval(a, b)
        def f():
            mx.eval(a @ b)
        s = timeit(f, 10)
        print(f"matmul {n}^3 {str(dt):14s} {2*n**3/s/1e12:6.2f} TFLOP/s")
# int8: MLX has no int8 matmul on GPU path we can rely on; skip

# 2. pvnet forward in bulk
IN, H1, H2, OUT = 635, 128, 64, 69
act = lambda z: z / (1 + mx.abs(z))
class Net(nn.Module):
    def __init__(s):
        super().__init__()
        s.l1 = nn.Linear(IN, H1); s.l2 = nn.Linear(H1, H2); s.l3 = nn.Linear(H2, OUT)
    def __call__(s, x):
        return s.l3(act(s.l2(act(s.l1(x)))))

for dt in (mx.float32, mx.float16, mx.bfloat16):
    net = Net(); net.set_dtype(dt); mx.eval(net.parameters())
    for B in (256, 4096, 65536):
        # sparse-ish 0/1 inputs, about 60 of 635 set
        x = (mx.random.uniform(shape=(B, IN)) < 60 / IN).astype(dt); mx.eval(x)
        def f():
            mx.eval(net(x))
        s = timeit(f, 20)
        print(f"forward {str(dt):14s} batch {B:6d}: {s*1e3:8.3f} ms  {B/s/1e6:7.2f} M positions/s")

# 3. training step (Adam), float32 and bf16 weights
for dt in (mx.float32, mx.bfloat16):
    net = Net(); net.set_dtype(dt); mx.eval(net.parameters())
    opt = optim.Adam(learning_rate=0.002)
    def loss_fn(m, x, y):
        o = m(x).astype(mx.float32)
        return mx.mean((o[:, 0] - y) ** 2) + mx.mean(nn.losses.cross_entropy(o[:, 1:], mx.zeros(x.shape[0], dtype=mx.int32)))
    lg = nn.value_and_grad(net, loss_fn)
    for B in (512, 4096):
        x = (mx.random.uniform(shape=(B, IN)) < 60 / IN).astype(dt); y = mx.random.uniform(shape=(B,)); mx.eval(x, y)
        def f():
            l, g = lg(net, x, y); opt.update(net, g); mx.eval(net.parameters(), opt.state, l)
        s = timeit(f, 30)
        print(f"train {str(dt):14s} batch {B:5d}: {s*1e3:8.3f} ms/step  {B/s/1e6:7.3f} M positions/s")
