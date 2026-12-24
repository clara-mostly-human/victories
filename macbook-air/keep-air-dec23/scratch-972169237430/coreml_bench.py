"""Core ML: the pvnet (635->128->64->69) on the Neural Engine vs GPU vs CPU, in bulk."""
import time, numpy as np, coremltools as ct
from coremltools.converters.mil import Builder as mb
from coremltools.converters.mil.mil import types

IN, H1, H2, OUT = 635, 128, 64, 69
rng = np.random.default_rng(1)
W1 = (rng.normal(size=(H1, IN)) * 0.05).astype(np.float32); b1 = np.zeros(H1, np.float32)
W2 = (rng.normal(size=(H2, H1)) * 0.1).astype(np.float32); b2 = np.zeros(H2, np.float32)
W3 = (rng.normal(size=(OUT, H2)) * 0.1).astype(np.float32); b3 = np.zeros(OUT, np.float32)

def act(z):
    return mb.real_div(x=z, y=mb.add(x=mb.abs(x=z), y=1.0))

def build(B):
    @mb.program(input_specs=[mb.TensorSpec(shape=(B, IN))], opset_version=ct.target.macOS15)
    def prog(x):
        h = act(mb.linear(x=x, weight=W1, bias=b1))
        h = act(mb.linear(x=h, weight=W2, bias=b2))
        return mb.linear(x=h, weight=W3, bias=b3, name="out")
    return prog

def ref(x):
    a = lambda z: z / (1 + np.abs(z))
    return a(a(x @ W1.T + b1) @ W2.T + b2) @ W3.T + b3

for B in (1, 256, 4096):
    prog = build(B)
    x = (rng.uniform(size=(B, IN)) < 60 / IN).astype(np.float32)
    for cu_name, cu, prec in (("CPU_ONLY f32", ct.ComputeUnit.CPU_ONLY, ct.precision.FLOAT32),
                              ("CPU_AND_GPU f16", ct.ComputeUnit.CPU_AND_GPU, ct.precision.FLOAT16),
                              ("CPU_AND_NE f16", ct.ComputeUnit.CPU_AND_NE, ct.precision.FLOAT16)):
        m = ct.convert(prog, convert_to="mlprogram", compute_precision=prec, compute_units=cu,
                       minimum_deployment_target=ct.target.macOS15)
        inp = {"x": x}
        for _ in range(3):
            o = m.predict(inp)["out"]
        reps = 200 if B <= 256 else 50
        t = time.perf_counter()
        for _ in range(reps):
            m.predict(inp)
        s = (time.perf_counter() - t) / reps
        err = float(np.max(np.abs(o - ref(x))))
        print(f"batch {B:5d} {cu_name:16s}: {s*1e3:8.3f} ms/call  {B/s/1e6:7.3f} M positions/s  max err {err:.1e}", flush=True)
