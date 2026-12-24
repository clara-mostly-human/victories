"""anemodel.py NET.json OUTPREFIX: the network as compiled Core ML models of fixed batch sizes, 16-bit in and out."""
import sys, json, shutil
import numpy as np, coremltools as ct
from coremltools.converters.mil import Builder as mb
from coremltools.converters.mil.mil import types
C = 68
j = json.load(open(sys.argv[1])); IN, h1, h2 = j["in"], j["h1"], j["h2"]; w = np.array(j["w"], np.float32); W, at = [], 0
for s in ((IN, h1), (h1,), (h1, h2), (h2,), (h2, 1), (1,), (h2, C), (C,)):
    n = int(np.prod(s)); W.append(w[at:at + n].reshape(s)); at += n
assert at == len(w)
W = [a.astype(np.float16) for a in W]
act = lambda z: mb.real_div(x=z, y=mb.add(x=mb.abs(x=z), y=np.float16(1.0)))
for B in [int(b) for b in sys.argv[3:]]:
    @mb.program(input_specs=[mb.TensorSpec(shape=(B, IN), dtype=types.fp16)], opset_version=ct.target.macOS15)
    def prog(x):
        h = act(mb.linear(x=x, weight=W[0].T, bias=W[1]))
        h = act(mb.linear(x=h, weight=W[2].T, bias=W[3]))
        return mb.linear(x=h, weight=np.concatenate([W[4], W[6]], 1).T, bias=np.concatenate([W[5], W[7]]), name="out")
    m = ct.convert(prog, convert_to="mlprogram", compute_units=ct.ComputeUnit.CPU_AND_NE, minimum_deployment_target=ct.target.macOS15, outputs=[ct.TensorType(name="out", dtype=np.float16)])
    to = f"{sys.argv[2]}.v{B}.mlmodelc"; shutil.rmtree(to, ignore_errors=True); shutil.copytree(m.get_compiled_model_path(), to)
    print(to, flush=True)
