# abl.py OUT_DIR WHAT: a copy of the shaders with part of wave_shots left out (to see what it costs)
import sys,shutil,os
o,w=sys.argv[1:3]; shutil.rmtree(o,ignore_errors=True); shutil.copytree('/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src',o)
P=o+'/field.metal'; s=open(P).read()
def r(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
if w=='a': r("for (int j = 0; j < mine.ticks && hurt < TWICE; j++) {","for (int j = 0; j < mine.ticks && hurt < TWICE && r > 99; j++) {")
if w=='b': r("        for (int k = lane; k < nm; k += 32) {\n            const uint w = list","        for (int k = lane; k < nm && r > 99; k += 32) {\n            const uint w = list")
if w=='c': r("    while (left != 0) {\n        // Those guessed","    while (left != 0 && r > 99) {\n        // Those guessed")
if w=='d': r("for (int k = -1; k < nm && tried < (r > 2 ? 32 : 8); k++) {","for (int k = -1; k < min(nm,0); k++) {")
if w=='e': r("    nm = min(nm","    nm = 0; nm = min(nm") if False else r("    const uint t = few" if False else "        const int to = nm + simd_prefix_exclusive_sum(take);","        const int to = nm + simd_prefix_exclusive_sum(take);")
open(P,'w').write(s)
