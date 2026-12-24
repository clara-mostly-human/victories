# put-turns.py CRATE, after put-tries.py: with 8 in `WaveHow::other` the two fighters take turns as the outer one of the all-at-once way,
# by (now + way) & 1: the M1 Max's mend of the lean to seat 0.
import sys
d = sys.argv[1]
p = d + '/src/wave.h'
s = open(p).read()
def once(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a)
    s = s.replace(a, b)
once("    vf before[R];\n    float all = (float)got[1];", "    uint O = (t.C->other & 8) != 0 ? (t.N->now + I.way) & 1 : 0, Q = 1 - O;  // the fighter whose turns are gone through, and the other\n    vf before[R];\n    float all = (float)got[Q];")
once("vu a = vu(add[2 * r + 1]);", "vu a = vu(add[2 * r + Q]);")
once("uint left = LANE_BITS(add[2 * r] > vf(0.0f));", "uint left = LANE_BITS(add[2 * r + O] > vf(0.0f));")
once("float lines = share_out(add[2 * r], i)", "float lines = share_out(add[2 * r + O], i)")
once("(before[s] + add[2 * s + 1]) / vf(all)", "(before[s] + add[2 * s + Q]) / vf(all)")
once("look_up(t, node, vu(32 * r + i), me + vu(32 * s), many[s] > vu(0u), p[s]);", "look_up(t, node, O == 0 ? vu(32 * r + i) : me + vu(32 * s), O == 0 ? me + vu(32 * s) : vu(32 * r + i), many[s] > vu(0u), p[s]);")
once("vb wanted = add[2 * s + 1] > vf(0.0f);", "vb wanted = add[2 * s + Q] > vf(0.0f);")
once("look_up(t, node, vu(32 * r + i), me + vu(32 * s), wanted && many[s] == vu(0u), p[s]);", "look_up(t, node, O == 0 ? vu(32 * r + i) : me + vu(32 * s), O == 0 ? me + vu(32 * s) : vu(32 * r + i), wanted && many[s] == vu(0u), p[s]);")
once("go_on(t, item, I.way, node, at0, at1, vu(32 * r + i), me + vu(32 * s), many[s], p[s], deeper, m);", "go_on(t, item, I.way, node, at0, at1, O == 0 ? vu(32 * r + i) : me + vu(32 * s), O == 0 ? me + vu(32 * s) : vu(32 * r + i), many[s], p[s], deeper, m);")
open(p, 'w').write(s)
