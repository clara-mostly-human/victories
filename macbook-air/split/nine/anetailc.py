"""anetailc.py NET.json OUTPREFIX KIND VIEWS...: the whole network with 1x1 convolutions, which is how the Neural Engine likes it.
KIND: c (x is 1 x in x 1 x views: a row for each input), ct (x is views x in as before, turned round in the model), l (as c, but with views in 8 rows: 1 x in x 8 x views/8)."""
import sys, json, shutil
import numpy as np, coremltools as ct
from coremltools.converters.mil import Builder as mb
from coremltools.converters.mil.mil import types
C = 68
j = json.load(open(sys.argv[1])); IN, h1, h2 = j["in"], j["h1"], j["h2"]; w = np.array(j["w"], np.float32); W, at = [], 0
for s in ((IN, h1), (h1,), (h1, h2), (h2,), (h2, 1), (1,), (h2, C), (C,)):
    n = int(np.prod(s)); W.append(w[at:at + n].reshape(s)); at += n
assert at == len(w)
last = np.concatenate([W[4], W[6], np.zeros((h2, 3), np.float32)], 1); lb = np.concatenate([W[5], W[7], np.zeros(3, np.float32)])
f = lambda a: a.astype(np.float16)
act = lambda z: mb.real_div(x=z, y=mb.add(x=mb.abs(x=z), y=np.float16(1.0)))
conv = lambda x, a, b, **k: mb.conv(x=x, weight=f(a.T)[:, :, None, None], bias=f(b), pad_type="valid", **k)
kind = sys.argv[3]
for B in [int(b) for b in sys.argv[4:]]:
    shape = {"c": (1, IN, 1, B), "l": (1, IN, 8, B // 8), "ct": (B, IN)}[kind]
    @mb.program(input_specs=[mb.TensorSpec(shape=shape, dtype=types.fp16)], opset_version=ct.target.macOS15)
    def prog(x):
        if kind == "ct": x = mb.reshape(x=mb.transpose(x=x, perm=[1, 0]), shape=[1, IN, 1, B])
        x = act(conv(x, W[0], W[1])); x = act(conv(x, W[2], W[3]))
        if kind != "ct": return conv(x, last, lb, name="out")
        return mb.transpose(x=mb.reshape(x=conv(x, last, lb), shape=[72, B]), perm=[1, 0], name="out")
    m = ct.convert(prog, convert_to="mlprogram", compute_units=ct.ComputeUnit.CPU_AND_NE, minimum_deployment_target=ct.target.macOS15, outputs=[ct.TensorType(name="out", dtype=np.float16)])
    to = f"{sys.argv[2]}.v{B}.mlmodelc"; shutil.rmtree(to, ignore_errors=True); shutil.copytree(m.get_compiled_model_path(), to)
    print(to, flush=True)
