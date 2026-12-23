#!/usr/bin/env python3
"""Neural Engine models for another set of networks: compiled models with their weights put in place of the old ones.

  python3 -I nine_models.py NETS MODELS OUT [MAP ...]

NETS: folder with MAP.json (512x256, 663 inputs or fewer). MODELS: folder with MAP.whole.v512.mlmodelc of any such networks (the Air made
the first ones, for 643 inputs; they are widened). OUT: where the new ones go. It says how far the old weights were from the new ones: 0
where the networks are the same.
"""
import json
import os
import re
import shutil
import struct
import sys

IN, CLASSES, OUT = 663, 68, 72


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


def varint(n):
    out = b""
    while n > 127:
        out, n = out + bytes([n & 127 | 128]), n >> 7
    return out + bytes([n])


def main():
    nets, models, out = sys.argv[1:4]
    maps = sys.argv[4:] or ["arena-21", "columns-21", "pillars-21"]
    for m in maps:
        name = m + ".whole.v512.mlmodelc"
        with open(os.path.join(nets, m + ".json")) as f:
            new = [halves(p) for p in parts(json.load(f))]
        with open(os.path.join(models, name, "weights", "weight.bin"), "rb") as f:
            old = f.read()
        with open(os.path.join(models, name, "model.mil")) as f:
            mil = f.read()
        with open(os.path.join(models, name, "coremldata.bin"), "rb") as f:
            about = f.read()
        was = int(re.search(r"tensor<fp16, \[512, (\d+)\]> x\)", mil).group(1))
        # each blob: a head of 64 bytes (a mark, the kind, its length, where it begins), then the numbers. All after the first move back
        # when that one grows
        blob, at, worst, moved = bytearray(old[:64]), 64, 0.0, {}
        for k, p in enumerate(new):
            mark, kind, size, begins = struct.unpack_from("<IIQQ", old, at)
            assert mark == 0xDEADBEEF and kind == 1 and begins in (0, at + 64), "a model of another shape"
            assert size == (len(p) // IN * was if k == 0 else len(p)), "a model of another shape"
            before, now = struct.unpack_from("<%de" % (size // 2), old, at + 64), struct.unpack("<%de" % (len(p) // 2), p)
            to, by = (IN, was) if k == 0 else (len(now), len(before))
            worst = max([worst] + [abs(before[j * by + i] - now[j * to + i]) for j in range(len(now) // to) for i in range(min(to, by))])
            moved[at] = len(blob)
            head = bytearray(old[at:at + 64])
            struct.pack_into("<QQ", head, 8, len(p), len(blob) + 64 if begins else 0)
            blob += head + p
            if k + 1 < len(new):
                blob += bytes(-len(blob) % 64)
            at = (at + 64 + size + 63) // 64 * 64
        assert at - len(old) in range(64), "more in the model than there should be"
        mil = re.sub(r"offset = uint64\((\d+)\)", lambda x: "offset = uint64(%d)" % moved[int(x.group(1))], mil).replace("[512, %d]" % was, "[512, %d]" % IN)
        a, b = varint(512) + varint(was), varint(512) + varint(IN)
        assert about.count(a) == 1 and len(a) == len(b), "the model says its shape in another way"
        to = os.path.join(out, name)
        if os.path.exists(to):
            sys.exit(to + " is there already")
        shutil.copytree(os.path.join(models, name), to)
        for file, what in [("weights/weight.bin", bytes(blob)), ("model.mil", mil.encode()), ("coremldata.bin", about.replace(a, b))]:
            with open(os.path.join(to, file), "wb") as f:
                f.write(what)
        print(m, "written for", IN, "inputs, from one for", was, "; the old weights were off by", worst, "at most")


main()
