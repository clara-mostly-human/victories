"""The real network on the Neural Engine, through Core ML (the only public way in): is it really
placed there, how long is one trip, how many views a second in bulk, how far off are the answers.
  ane.py NET.json DUMP.bin [H1xH2 ...]   extra sizes get random weights"""
import sys, json, time, tempfile
import numpy as np
import coremltools as ct
from coremltools.converters.mil import Builder as mb
from coremltools.models.compute_plan import MLComputePlan

PAD, C = 112, 68
rec = np.dtype([("v", [("i", "<u2", PAD), ("x", "<f4", PAD)], 2), ("legal", "u1", (2, C)), ("pol", "u1", (2, C)), ("t", "<f4")])
j = json.load(open(sys.argv[1])); IN, h1, h2 = j["in"], j["h1"], j["h2"]; w = np.array(j["w"], np.float32)
def cut(w, IN, h1, h2):
    out, at = [], 0
    for s in ((IN, h1), (h1,), (h1, h2), (h2,), (h2, 1), (1,), (h2, C), (C,)):
        n = int(np.prod(s)); out.append(w[at:at + n].reshape(s)); at += n
    assert at == len(w); return out
d = np.fromfile(sys.argv[2], dtype=rec, offset=4, count=2048)
X = np.zeros((4096, IN), np.float32)
for r in range(len(d)):
    for f in (0, 1):
        i, x = d["v"]["i"][r, f], d["v"]["x"][r, f]; k = (x != 0) & (i < IN); X[2 * r + f, i[k]] = x[k]
nact = lambda z: z / (1 + np.abs(z))
def exact(W, x):
    W = [a.astype(np.float64) for a in W]
    a2 = nact(nact(x @ W[0] + W[1]) @ W[2] + W[3])
    return np.concatenate([a2 @ W[4] + W[5], a2 @ W[6] + W[7]], 1)

def model(W, B, units):
    act = lambda z: mb.real_div(x=z, y=mb.add(x=mb.abs(x=z), y=np.float32(1.0)))
    @mb.program(input_specs=[mb.TensorSpec(shape=(B, W[0].shape[0]))], opset_version=ct.target.macOS15)
    def prog(x):
        h = act(mb.linear(x=x, weight=W[0].T, bias=W[1]))
        h = act(mb.linear(x=h, weight=W[2].T, bias=W[3]))
        return mb.linear(x=h, weight=np.concatenate([W[4], W[6]], 1).T, bias=np.concatenate([W[5], W[7]]), name="out")
    return ct.convert(prog, convert_to="mlprogram", compute_units=units, compute_precision=ct.precision.FLOAT16, minimum_deployment_target=ct.target.macOS15)

def where(m, units):
    plan = MLComputePlan.load_from_path(m.get_compiled_model_path(), compute_units=units)
    n = {}
    for op in plan.model_structure.program.functions["main"].block.operations:
        u = plan.get_compute_device_usage_for_mlprogram_operation(op)
        if u is not None:
            k = type(u.preferred_compute_device).__name__.replace("ML", "").replace("ComputeDevice", "")
            n[k] = n.get(k, 0) + 1
    return n

sizes = [("%dx%d (live net)" % (h1, h2), cut(w, IN, h1, h2))]
rng = np.random.default_rng(1)
for s in sys.argv[3:]:
    a, b = map(int, s.split("x"))
    sizes.append((s, [(rng.normal(size=q) * k).astype(np.float32) for q, k in (((IN, a), .06), ((a,), .06), ((a, b), .09), ((b,), .09), ((b, 1), .1), ((1,), .1), ((b, C), .1), ((C,), .1))]))
for name, W in sizes:
    for units, un in ((ct.ComputeUnit.CPU_AND_NE, "Neural Engine"), (ct.ComputeUnit.CPU_AND_GPU, "GPU"), (ct.ComputeUnit.CPU_ONLY, "CPU")):
        for B in ((2, 64, 512, 4096) if un == "Neural Engine" else (4096,)):
            m = model(W, B, units)
            inp = {"x": X[:B]}
            for _ in range(5): o = m.predict(inp)["out"]
            b = 1e9
            for _ in range(300 if B < 4096 else 60):
                t = time.perf_counter(); m.predict(inp); b = min(b, time.perf_counter() - t)
            e = np.abs(o - exact(W, X[:B]))
            print(f"{name:20s} asked for {un:13s} placed on {where(m, units)}  batch {B:4d}: {b*1e6:7.0f} us a trip, {B/b/1e6:6.2f} M views/s, off by {e.mean():.1e} typical, {e.max():.1e} worst", flush=True)
