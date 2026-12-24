"""MLX on this GPU: raw products, bulk scoring at several network sizes, on the real net's shapes.
Run twice: as is, and with MLX_METAL_GPU_ARCH=applegpu_g16g, which makes MLX believe the chip has
no Neural Accelerators (it then uses its ordinary shader kernels). Same chip, same code."""
import time, sys
import mlx.core as mx
import numpy as np

print("mlx", mx.__version__, mx.device_info().get("architecture"))

def best(f, reps, warm=3):
    for _ in range(warm):
        f()
    b = 1e9
    for _ in range(reps):
        t = time.perf_counter(); f(); b = min(b, time.perf_counter() - t)
    return b

mx.random.seed(1)
for n in (1024, 2048):
    a = mx.random.normal((n, n)); b = mx.random.normal((n, n)); mx.eval(a, b)
    exact = np.array(a, dtype=np.float64) @ np.array(b, dtype=np.float64)
    for dt in (mx.float32, mx.float16, mx.bfloat16):
        x, y = a.astype(dt), b.astype(dt); mx.eval(x, y)
        s = best(lambda: mx.eval(x @ y), 12)
        got = np.array((x @ y).astype(mx.float32), dtype=np.float64)
        print(f"product {n:4d} {str(dt)[9:]:9s} {s*1e3:7.2f} ms {n**3/s/1e12:6.2f} T mult-adds/s   typical miss {np.sqrt(np.mean((got-exact)**2))/np.sqrt(np.mean(exact**2)):.1e}")

act = lambda z: z / (1 + mx.abs(z))
def make(h1, h2, dt, IN=635, OUT=69):
    return [mx.random.normal(s).astype(dt) * k for s, k in (((IN, h1), .06), ((h1,), .06), ((h1, h2), .09), ((h2,), .09), ((h2, OUT), .1), ((OUT,), .1))]
def fwd(w, x):
    return act(act(x @ w[0] + w[1]) @ w[2] + w[3]) @ w[4] + w[5]

for h1, h2 in ((128, 64), (512, 256), (1024, 512), (2048, 1024)):
    for dt in (mx.float32, mx.float16):
        w = make(h1, h2, dt); mx.eval(w)
        line = []
        for B in (2, 256, 4096, 32768):
            x = (mx.random.uniform(shape=(B, 635)) < 60 / 635).astype(dt); mx.eval(x)
            f = mx.compile(lambda x: fwd(w, x))
            s = best(lambda: mx.eval(f(x)), 30 if B < 32768 else 10)
            line.append(f"{B:5d} views {s*1e6:8.0f} us = {B/s/1e6:7.2f} M/s")
        print(f"score {h1:4d}x{h2:<4d} {str(dt)[9:]:8s} " + " | ".join(line), flush=True)
