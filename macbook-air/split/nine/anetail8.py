"""anetail8.py NET.json OUTPREFIX KIND VIEWS...: the whole network as compiled Core ML models with whole numbers of 8 bits.
KIND: w8 (weights only, a scale each output), w8a8 (weights and what goes into each layer; SCALES.json gives the largest value of each, else guesses), p4/p6/p8: palettes of 16, 64, 256 values for a layer's weights."""
import sys, json, shutil, os
import numpy as np, coremltools as ct
from coremltools.converters.mil import Builder as mb
from coremltools.converters.mil.mil import types
import coremltools.optimize.coreml as opt
C = 68
j = json.load(open(sys.argv[1])); IN, h1, h2 = j["in"], j["h1"], j["h2"]; w = np.array(j["w"], np.float32); W, at = [], 0
for s in ((IN, h1), (h1,), (h1, h2), (h2,), (h2, 1), (1,), (h2, C), (C,)):
    n = int(np.prod(s)); W.append(w[at:at + n].reshape(s)); at += n
assert at == len(w)
last = np.concatenate([W[4], W[6], np.zeros((h2, 3), np.float32)], 1); lb = np.concatenate([W[5], W[7], np.zeros(3, np.float32)])
f = lambda a: a.astype(np.float16)
act = lambda z: mb.real_div(x=z, y=mb.add(x=mb.abs(x=z), y=np.float16(1.0)))
kind = sys.argv[3]; tops = json.load(open(os.environ["SCALES"])) if "SCALES" in os.environ else [4.0, 1.0, 1.0]
def weight(a):                                   # (outputs x inputs) in 8 bits, a scale for each output
    if kind not in ("w8", "w8a8"): return f(a)
    s = np.maximum(np.abs(a).max(1), 1e-6) / 127.0
    return mb.constexpr_blockwise_shift_scale(data=np.clip(np.round(a / s[:, None]), -127, 127).astype(np.int8), scale=f(s[:, None]))
def inp(x, k):
    if kind != "w8a8": return x
    s = np.float16(tops[k] / 127.0)
    return mb.dequantize(input=mb.quantize(input=x, scale=s, output_dtype="int8"), scale=s)
for B in [int(b) for b in sys.argv[4:]]:
    @mb.program(input_specs=[mb.TensorSpec(shape=(B, IN), dtype=types.fp16)], opset_version=ct.target.macOS15)
    def prog(x):
        x = act(mb.linear(x=inp(x, 0), weight=weight(W[0].T), bias=f(W[1])))
        x = act(mb.linear(x=inp(x, 1), weight=weight(W[2].T), bias=f(W[3])))
        return mb.linear(x=inp(x, 2), weight=weight(last.T), bias=f(lb), name="out")
    m = ct.convert(prog, convert_to="mlprogram", compute_units=ct.ComputeUnit.CPU_AND_NE, minimum_deployment_target=ct.target.macOS15, outputs=[ct.TensorType(name="out", dtype=np.float16)])
    if kind[0] == "p":
        m = opt.palettize_weights(m, opt.OptimizationConfig(global_config=opt.OpPalettizerConfig(mode="kmeans", nbits=int(kind[1:]), weight_threshold=512)))
    to = f"{sys.argv[2]}.v{B}.mlmodelc"; shutil.rmtree(to, ignore_errors=True); shutil.copytree(m.get_compiled_model_path(), to)
    print(to, flush=True)
