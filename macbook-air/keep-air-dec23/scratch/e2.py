import re
def edit(p,subs):
    s=open(p).read()
    for a,b,*n in subs:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a[:90]); s=s.replace(a,b)
    open(p,'w').write(s)
for p in ('gpu/src/wave.metal','gpu/src/wave2.metal','gpu/src/field.metal'):
    s=open(p).read(); s=s.replace("device const float* ests","device const float2* ests").replace("device float* ests","device float2* ests"); open(p,'w').write(s)
edit('gpu/src/wave.metal',[
("    uint made;             // 1: there is a guess; 2 and 4: our floor, their ceiling is worked on in this wave\n","    uint made;             // 1: there is a guess; 2 and 4: our floor, their ceiling is worked on in this wave\n    float hope[2];         // what each side's guess could come to (as a worth to us), if all it hopes for were so (`ests`)\n"),
("sizeof(WvNode) == 72 + 22 * WG","sizeof(WvNode) == 80 + 22 * WG"),
("""        const float eps = wv_eps(h, h.depth), lo = bounds[i].x, hi = bounds[i].y, e = clamp(ests[i], lo, hi);
""","""        const float eps = wv_eps(h, h.depth), lo = bounds[i].x, hi = bounds[i].y;
"""),
("            b = max(lo + 2 * eps, e);\n","            b = max(lo + 2 * eps, min(ests[i].y, hi));\n"),
("            a = min(hi - 2 * eps, e);\n","            a = min(hi - 2 * eps, max(ests[i].x, lo));\n"),
("            q.full[z] = 0;\n        }\n    }\n","            q.full[z] = 0;\n        }\n        q.hope[0] = 1000;\n        q.hope[1] = -1000;\n    }\n"),
("""    // Only what is likely to be so gets proven: that it is worth `b` at least, or `a` at most; both only
    // if it seems to be worth something in between.
    float e = ests[id];
    q.made = 1 | (e > a + eps || e >= b - eps ? 2 : 0) | (e < b - eps || e <= a + eps ? 4 : 0);
""","""    // It is to be proven that it is worth `b` at least, or `a` at most: by the side that hopes for it, by the likely one if both do. If
    // neither has a guess that could do it, both look for a better one.
    const bool ours = min(q.hope[0], v.y) >= b - eps, theirs = max(q.hope[1], v.x) <= a + eps;
    const float2 e = clamp(ests[id], v.x, v.y);
    q.made = 1 | (ours == theirs ? (ours ? (e.x + e.y >= a + b ? 2 : 4) : 6) : ours ? 2 : 4);
"""),
])
edit('gpu/src/wave2.metal',[
("    ests[n] = clamp(h.rosy != 0 ? ests[of.node] - (float)gain : 0.0f, v.x, v.y);\n","    ests[n] = clamp(h.rosy != 0 ? 0.5f * (ests[of.node].x + ests[of.node].y) - (float)gain : 0.0f, v.x, v.y);\n"),
("""// (and what it is likely to be)
inline float wv_est(device const WvCell* cells, device const float2* bounds, device const float2* ests, uint at) {
""","""// (and what it is likely to be: `ests`, what our guess there comes to as far as is known, and theirs. Ours can hope for as much as
// theirs lets it have, until more is known, and theirs for as little as ours has: so no turn is given up that nobody has tried.)
inline float2 wv_likely(device const WvCell* cells, device const float2* bounds, device const float2* ests, uint at) {
"""),
("inline float wv_side(device const WvCell* cells, device const float2* bounds, device const float2* ests, uint at, float sign) {\n    return sign * wv_est(cells, bounds, ests, at);\n}",
"""inline float wv_est(device const WvCell* cells, device const float2* bounds, device const float2* ests, uint at, int z) {
    const float2 v = wv_likely(cells, bounds, ests, at);
    return z == 0 ? v.y : v.x;
}
inline float wv_side(device const WvCell* cells, device const float2* bounds, device const float2* ests, uint at, float sign) {
    const float2 v = wv_likely(cells, bounds, ests, at);
    return sign > 0 ? v.y : -v.x;
}"""),
("wv_est(cells, bounds, ests, strip[i] + k);","wv_est(cells, bounds, ests, strip[i] + k, z);"),
("wv_est(cells, bounds, ests, at[i] + t);","wv_est(cells, bounds, ests, at[i] + t, z);"),
("            if ((work >> (1 + z)) & 1) q.mix[z][i] = mix[z].p[i];\n","            if ((work >> (1 + z)) & 1) q.mix[z][i] = mix[z].p[i];\n"),
("""    if (lane != 0) return;
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < WG; i++) {
""","""    if (lane != 0) return;
    for (int z = 0; z < 2; z++) {
        if ((work >> (1 + z)) & 1) q.hope[z] = z == 0 ? mix[z].holds : -mix[z].holds;
        for (int i = 0; i < WG; i++) {
"""),
("    float is = 0;\n    int sides = 0;\n","    float2 is = ests[id];\n"),
("                e += p[i] * wv_side(cells, bounds, ests, strip[i] + k, sign);\n","                const float2 l = wv_likely(cells, bounds, ests, strip[i] + k);\n                e += p[i] * (z == 0 ? l.x : -l.y);\n"),
("        is += sign * likely;\n        sides++;\n","""        if (z == 0) {
            is.x = likely;
            is.y = max(is.x, is.y);
        } else {
            is.y = -likely;
            is.x = min(is.x, is.y);
        }
"""),
("    ests[id] = clamp(is / sides, out.x, out.y);\n","    ests[id] = clamp(is, out.x, out.y);\n"),
("        const float sign = z == 0 ? 1.0f : -1.0f;\n        float p[WG], whole = 0;\n","        float p[WG], whole = 0;\n"),
])
s=open('gpu/src/field.metal').read()
a=s.index("// What a cell is worth to side `z`: for sure, and likely."); b=s.index("// ---- all shots at once: what those of the other side")
s=s[:a]+'''// What a cell is worth to side `z`: for sure, what it can hope for, and likely (`wv_likely`).
inline float3 fl_worth(WvCell o, int z, device const float2* bounds, device const float2* ests) {
    if (o.child == NONE) return z == 0 ? o.gain : -o.gain;
    if (o.child >= LATER) return float3(-1000, o.gain, o.gain);
    const float2 b = bounds[o.child], e = clamp(ests[o.child], b.x, b.y);
    return z == 0 ? float3(b.x, e.y, e.x) + o.gain : -(float3(b.y, e.x, e.y) + o.gain);
}

'''+s[b:]
for a,b,n in [("            float2 top = -INFINITY;","            float3 top = -INFINITY;",1),("    float2 v = 0;\n    short by[WG];","    float3 v = 0;\n    short by[WG];",1),
 ("const float2 w = fl_worth(a, z, bounds, ests);","const float3 w = fl_worth(a, z, bounds, ests);",2),
 ("                const float2 g = w - plain * is","                const float3 g = w - plain * is",1),
 ("    v = fine_col ? v / sum - 1e-4f : float2(-1000, INFINITY);","    v = fine_col ? v / sum - 1e-4f : float3(-1000, INFINITY, INFINITY);",1),
 ("likely = simd_min(is_one && (fine || self >= 0) ? v.y : INFINITY);","likely = simd_min(is_one && (fine || self >= 0) ? v.z : INFINITY);",1)]:
    assert s.count(a)==n,(s.count(a),a); s=s.replace(a,b)
open('gpu/src/field.metal','w').write(s)
s=open('gpu/src/wave.rs').read()
s=s.replace("    made: u32,\n}\nconst _: () = assert!(std::mem::size_of::<Node>() == 72 + 22 * GUESS);","    made: u32,\n    hope: [f32; 2],\n}\nconst _: () = assert!(std::mem::size_of::<Node>() == 80 + 22 * GUESS);")
s=s.replace("        self.buf_of::<f32>(0, V_ESTS, n);","        self.buf_of::<[f32; 2]>(0, V_ESTS, n);").replace("self.buf_of::<f32>(0, V_ESTS, n)[i] = 0.0;","self.buf_of::<[f32; 2]>(0, V_ESTS, n)[i] = [0.0; 2];")
s=s.replace("self.buf_of::<f32>(0, V_ESTS, i as usize + 1)[i as usize] = (v[0] + v[1]) * 0.5;","self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize] = [(v[0] + v[1]) * 0.5; 2];")
s=s.replace("bytes(&self.buf_of::<f32>(0, V_ESTS, all)[..n])","bytes(&self.buf_of::<[f32; 2]>(0, V_ESTS, all)[..n])")
s=s.replace("self.buf_of::<f32>(0, V_ESTS, i as usize + 1)[i as usize] = est.clamp(v[0], v[1]);","self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize] = [est.clamp(v[0], v[1]); 2];")
s=s.replace("self.buf_of::<f32>(0, V_ESTS, i as usize + 1)[i as usize]","self.est(i)").replace("self.buf_of::<f32>(0, V_ESTS, c.child as usize + 1)[c.child as usize]","self.est(c.child)")
s=s.replace("        q.made = 1;\n    }\n","        q.made = 1;\n        q.hope = [1000.0, -1000.0];\n    }\n    fn est(&self, i: u32) -> f32 {\n        let e = self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize];\n        (e[0] + e[1]) * 0.5\n    }\n")
s=s.replace("(V_ESTS, 4 * n)","(V_ESTS, 8 * n)").replace("all * (std::mem::size_of::<WvState>() + 8 + 4 + 16)","all * (std::mem::size_of::<WvState>() + 8 + 8 + 16)")
assert "buf_of::<f32>(0, V_ESTS" not in s
open('gpu/src/wave.rs','w').write(s)
