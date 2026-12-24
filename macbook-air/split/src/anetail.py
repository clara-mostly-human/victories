"""anetail.py NET.json OUTPREFIX tail|whole VIEWS...: the network, or what comes after its first layer, as compiled Core ML models
of fixed batch sizes, half floats in and out; 72 numbers a view: the score, the 68 kinds of turn, 3 zeros."""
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
whole = sys.argv[3] == "whole"; assert whole or sys.argv[3] == "tail"
for B in [int(b) for b in sys.argv[4:]]:
    @mb.program(input_specs=[mb.TensorSpec(shape=(B, IN if whole else h1), dtype=types.fp16)], opset_version=ct.target.macOS15)
    def prog(x):
        if whole: x = act(mb.linear(x=x, weight=f(W[0].T), bias=f(W[1])))
        x = act(mb.linear(x=x, weight=f(W[2].T), bias=f(W[3])))
        return mb.linear(x=x, weight=f(last.T), bias=f(lb), name="out")
    m = ct.convert(prog, convert_to="mlprogram", compute_units=ct.ComputeUnit.CPU_AND_NE, minimum_deployment_target=ct.target.macOS15, outputs=[ct.TensorType(name="out", dtype=np.float16)])
    to = f"{sys.argv[2]}.v{B}.mlmodelc"; shutil.rmtree(to, ignore_errors=True); shutil.copytree(m.get_compiled_model_path(), to)
    print(to, flush=True)
