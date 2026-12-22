#!/usr/bin/env python3
"""Neural Engine models for another set of networks: compiled models of the same shape with their weights put in place of the old ones.

  python3 -I nine_models.py NETS MODELS OUT [MAP ...]

NETS: folder with MAP.json (512x256, 643 inputs or fewer). MODELS: folder with MAP.whole.v512.mlmodelc of any such networks (the Air made
the first ones). OUT: where the new ones go. It says how far the old weights were from the new ones: 0 where the networks are the same.
"""
import json
import os
import shutil
import struct
import sys

IN, CLASSES, OUT = 643, 68, 72


def halves(v):
    return struct.pack("<%de" % len(v), *v)


def parts(net):
    """What each weight in the model's file is, in the file's order."""
    n, h1, h2, w = net["in"], net["h1"], net["h2"], net["w"]
    b1 = n * h1
    t2 = b1 + h1
    b2 = t2 + h1 * h2
    vw = b2 + h2
    tp = vw + h2 + 1
    pb = tp + h2 * CLASSES
    assert len(w) == pb + CLASSES, "a network of another kind"
    # (the file has a row for each number that comes out, the network one for each that goes in; inputs it doesn't know weigh nothing)
    first = [w[i * h1 + j] if i < n else 0.0 for j in range(h1) for i in range(IN)]
    second = [w[t2 + i * h2 + j] for j in range(h2) for i in range(h1)]
    last = w[vw:vw + h2] + [w[tp + i * CLASSES + j] for j in range(CLASSES) for i in range(h2)] + [0.0] * (h2 * (OUT - 1 - CLASSES))
    return [first, w[b1:t2], second, w[b2:vw], last, [w[vw + h2]] + w[pb:] + [0.0] * (OUT - 1 - CLASSES)]


def main():
    nets, models, out = sys.argv[1:4]
    maps = sys.argv[4:] or ["arena-21", "columns-21", "pillars-21"]
    for m in maps:
        name = m + ".whole.v512.mlmodelc"
        with open(os.path.join(nets, m + ".json")) as f:
            new = [halves(p) for p in parts(json.load(f))]
        with open(os.path.join(models, name, "weights", "weight.bin"), "rb") as f:
            blob = bytearray(f.read())
        # each blob: a head of 64 bytes (a mark, the kind, its length, where it begins), then the numbers
        at, worst = 64, 0.0
        for p in new:
            mark, kind, size, begins = struct.unpack_from("<IIQQ", blob, at)
            assert mark == 0xDEADBEEF and kind == 1 and size == len(p) and begins in (0, at + 64), "a model of another shape"
            old = struct.unpack_from("<%de" % (size // 2), blob, at + 64)
            worst = max(worst, max(abs(a - b) for a, b in zip(old, struct.unpack("<%de" % (size // 2), p))))
            blob[at + 64:at + 64 + size] = p
            at = (at + 64 + size + 63) // 64 * 64
        assert at == len(blob) or at - len(blob) < 64, "more in the model than there should be"
        to = os.path.join(out, name)
        if os.path.exists(to):
            sys.exit(to + " is there already")
        shutil.copytree(os.path.join(models, name), to)
        with open(os.path.join(to, "weights", "weight.bin"), "wb") as f:
            f.write(blob)
        print(m, "written; the old weights were off by", worst, "at most")


main()
