import re
def edit(p,subs):
    s=open(p).read()
    for a,b,*n in subs:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a[:90]); s=s.replace(a,b)
    open(p,'w').write(s)
edit('gpu/src/wave.metal',[
("constant float FULL = 30000;\n","constant float FULL = 30000;\n// (of `ests`: nobody has tried yet)\n#define UNTRIED 20000.0f\ninline bool untried(float e) { return abs(e) > 0.5f * UNTRIED; }\n"),
("            b = max(lo + 2 * eps, min(ests[i].y, hi));\n","            b = max(lo + 2 * eps, min(untried(ests[i].y) ? lo + 0.5f : ests[i].y, hi));\n"),
("            a = min(hi - 2 * eps, max(ests[i].x, lo));\n","            a = min(hi - 2 * eps, max(untried(ests[i].x) ? hi - 0.5f : ests[i].x, lo));\n"),
("    // It is to be proven that it is worth `b` at least, or `a` at most: by the side that hopes for it, by the likely one if both do.","    // It is to be proven that it is worth `b` at least, or `a` at most: by the side that hopes for it, if both do by the one whose\n    // guess has come to as much before, or the one that was thought to when it was asked for."),
("    const float2 e = clamp(ests[id], v.x, v.y);\n","    const float2 e = ests[id];\n    const float aim = clamp(asks[id].aim, v.x, v.y);\n"),
("v.x >= b - 2 * eps ? false : e.x + e.y >= a + b;","v.x >= b - 2 * eps ? false : !untried(e.x) && e.x >= b - eps ? true : !untried(e.y) && e.y <= a + eps ? false : 2 * aim >= a + b;"),
])
s=open('gpu/src/wave2.metal').read()
s=s.replace("""    // (as if both had done well so far: what the position before is likely to be worth, less what came of it already)
    ests[n] = clamp(h.rosy != 0 ? 0.5f * (ests[of.node].x + ests[of.node].y) - (float)gain : 0.0f, v.x, v.y);
""","""    // (nobody has tried it; as if both had done well so far: what the position before was asked for, less what came of it already)
    ests[n] = float2(-UNTRIED, UNTRIED);
    asks[n].aim = 0.5f * (nodes[of.node].a + nodes[of.node].b) - (float)gain;
""")
a=s.index("// (and what it is likely to be: `ests`"); b=s.index("inline void wv_ask(")
s=s[:a]+"""// (and what it is likely to be: `ests`, what our guess there comes to as far as is known, and theirs. Ours can hope for as much as
// theirs lets it have, and theirs for as little as ours has. Where nobody has tried yet a side hopes for as much as it needs, `goal`
// (theirs, ours), and no more: so no turn is given up that nobody has tried, and none is taken for what is not known of it.)
inline float2 wv_likely(device const WvCell* cells, device const float2* bounds, device const float2* ests, float2 goal, uint at) {
    WvCell o = cells[at];
    if (o.child == LATER) o = cells[at - o.where];
    float g = o.gain;
    if (o.child == NONE) return g;
    if (o.child >= LATER) return g;
    float2 e = ests[o.child];
    if (untried(e.x)) e.x = goal.x - g;
    if (untried(e.y)) e.y = goal.y - g;
    return clamp(e, bounds[o.child].x, bounds[o.child].y) + g;
}
"""+s[b:]
s=s.replace("device const float2* ests, uint at, int z)","device const float2* ests, float2 goal, uint at, int z)").replace("device const float2* ests, uint at, float sign)","device const float2* ests, float2 goal, uint at, float sign)")
s=s.replace("device const float2* ests, threadgroup float* shared, uint lane, thread int& steps)","device const float2* ests, float2 goal, threadgroup float* shared, uint lane, thread int& steps)")
s=re.sub(r"(wv_likely|wv_est|wv_side)\(cells, bounds, ests, ",r"\1(cells, bounds, ests, goal, ",s)
s=s.replace("cells, bounds, ests, shared, lane, steps)","cells, bounds, ests, aims2, shared, lane, steps)")
i=s.index("kernel void wave_ask("); j=s.index("kernel void wave_worth(")
ask=s[i:j].replace("ests, goal, ","ests, aims2, ")
ask=ask.replace("    const uint work = q.made;\n","    const uint work = q.made;\n    const float2 aims2 = float2(q.a, q.b);\n",1)
# the gun used without a shot
old=ask[ask.index("                const float2 is = wv_likely("):ask.index("                if (any(to != e)) ests[g.child] = to;")]
ask=ask.replace(old,"""                const float2 v = bounds[g.child], e = ests[g.child];
                const float2 raw = o.child == NONE ? float2(0) : ests[o.child], is = wv_likely(cells, bounds, ests, aims2, at + k) - g.gain;
                float2 to = e;
                if (!untried(raw.x)) to.x = z == 0 ? max(e.x, is.x) : min(e.x, is.x);
                if (!untried(raw.y)) to.y = z == 0 ? max(e.y, is.y) : min(e.y, is.y);
                if (z == 1 && untried(e.x)) to.x = e.x;
                if (z == 0 && untried(e.y)) to.y = e.y;
                if (!untried(to.x)) to.x = clamp(to.x, v.x, v.y);
                if (!untried(to.y)) to.y = clamp(to.y, v.x, v.y);
""")
s=s[:i]+ask+s[j:]
w=s[s.index("kernel void wave_worth("):]
w2=w.replace("""                const float2 l = wv_likely(cells, bounds, ests, goal, strip[i] + k);
                e += p[i] * (z == 0 ? l.x : -l.y);
""","""                // (as far as is known: where nobody has tried nothing is)
                const WvCell o = cells[strip[i] + k];
                const float2 l = wv_likely(cells, bounds, ests, z == 0 ? float2(-1e7f, 0) : float2(0, 1e7f), strip[i] + k);
                const bool open = o.child < LATER && v.y - v.x > wv_eps(h, r - 1) && untried(z == 0 ? ests[o.child].x : ests[o.child].y);
                e += open ? -1e7f : p[i] * (z == 0 ? l.x : -l.y);
""")
assert w2!=w; w=w2
w2=w.replace("""            is.x = likely;
            is.y = max(is.x, is.y);
""","""            is.x = likely < -0.5f * UNTRIED ? -UNTRIED : likely;
            if (!untried(is.x)) is.y = max(is.x, is.y);
""").replace("""            is.y = -likely;
            is.x = min(is.x, is.y);
""","""            is.y = likely < -0.5f * UNTRIED ? UNTRIED : -likely;
            if (!untried(is.y)) is.x = min(is.x, is.y);
""").replace("    ests[id] = clamp(is, out.x, out.y);\n","    ests[id] = float2(untried(is.x) ? is.x : clamp(is.x, out.x, out.y), untried(is.y) ? is.y : clamp(is.y, out.x, out.y));\n")
assert w2.count("0.5f * UNTRIED")==2 and w2!=w
s=s[:s.index("kernel void wave_worth(")]+w2
open('gpu/src/wave2.metal','w').write(s)
edit('gpu/src/field.metal',[
("""// What a cell is worth to side `z`: for sure, what it can hope for, and likely (`wv_likely`).
inline float3 fl_worth(WvCell o, int z, device const float2* bounds, device const float2* ests) {
""","""// What a cell is worth to side `z`: for sure, what it can hope for, and likely (`wv_likely`). `goal`: what the sides hope for where nobody
// has tried; `rate`: the other side's hope counts, not what is known.
inline float3 fl_worth(WvCell o, int z, device const float2* bounds, device const float2* ests, float2 goal, bool rate) {
"""),
("    const float2 b = bounds[o.child], e = clamp(ests[o.child], b.x, b.y);\n","""    const float2 b = bounds[o.child];
    float2 e = ests[o.child];
    const bool2 open = bool2(untried(e.x), untried(e.y));
    e = clamp(select(e, goal - (float)o.gain, open), b.x, b.y);
    if (!rate && b.y - b.x > 0.004f) {
        if (z == 0 && open.x) return float3(b.x + o.gain, e.y + o.gain, -1e7f);
        if (z == 1 && open.y) return float3(-(b.y + o.gain), -(e.x + o.gain), -1e7f);
    }
"""),
("fl_worth(cells[strip[i] + col], z, bounds, ests)","fl_worth(cells[strip[i] + col], z, bounds, ests, float2(q.a, q.b), rate)"),
("fl_worth(a, z, bounds, ests)","fl_worth(a, z, bounds, ests, float2(q.a, q.b), rate)",2),
])
edit('gpu/src/wave.rs',[
("            self.buf_of::<[f32; 2]>(0, V_ESTS, n)[i] = [0.0; 2];\n","            self.buf_of::<[f32; 2]>(0, V_ESTS, n)[i] = [-UNTRIED, UNTRIED];\n"),
("        (e[0] + e[1]) * 0.5\n","""        let aim = f32::from_bits(self.buf_of::<[u32; 4]>(0, V_ASKS, i as usize + 1)[i as usize][3]);
        match (e[0] > -0.5 * UNTRIED, e[1] < 0.5 * UNTRIED) {
            (true, true) => (e[0] + e[1]) * 0.5,
            (true, false) => e[0],
            (false, true) => e[1],
            _ => aim,
        }
"""),
("impl LastGpu {\n    /// Makes room","/// (of what a position is likely to be worth: nobody has tried)\nconst UNTRIED: f32 = 20000.0;\n\nimpl LastGpu {\n    /// Makes room"),
])
