def edit(p,subs):
    s=open(p).read()
    for a,b,*n in subs:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a[:90]); s=s.replace(a,b)
    open(p,'w').write(s)
edit('gpu/src/wave2.metal',[
("        uint at[WG];\n        bool all_there = true;\n","        uint at[WG];\n        float held[WG];       // (how much of each of the other's guessed turns holds it down)\n        for (int i = 0; i < WG; i++) held[i] = 0;\n        bool all_there = true;\n"),
("            if (k >= 0) at[i] = strips[q.strip[y][k]].at;\n","            if (k >= 0) {\n                at[i] = strips[q.strip[y][k]].at;\n                held[k] += mix[z].weight[i];\n            }\n"),
("        if (!all_there) continue;\n        device const uint* list = turns + q.list[z];\n        const uint few = q.few[z];\n","        if (!all_there) continue;\n        device const uint* list = turns + q.list[z];\n        const uint few = q.few[z];\n        // (all its shots are rated against those: `wave_shots`)\n        rated[z] = q.nt[z] > few;\n        for (int i = 0; i < WG && lane == 0; i++) mixes[(h.lmax + place) * 2 * WG + z * WG + i] = held[i];\n"),
("    int answers[2] = {0, 0};\n","    int answers[2] = {0, 0};\n    bool rated[2] = {false, false};\n"),
("""                const uint body = list[t] & 31;
                uint many = 0, at = 0xFFFFFFFF;
                for (uint k = lane; k < q.nt[z]; k += 32) many += (list[k] & 255) == (body | 1 << 5);
                many = simd_sum(many);
                if (many == 0) continue;
                // (they stand together, those of a body)
                for (uint k = lane; k < q.nt[z] && at == 0xFFFFFFFF; k += 32) at = (list[k] & 255) == (body | 1 << 5) ? k : at;
                t = min(simd_min(at) + (h.wave * 7) % many, (uint)q.nt[z] - 1);
            }
""","""                continue;
            }
"""),
("                // (what all shots of that body do at least: one of them, each time another; and is it so much?)\n","                // (what all shots of that body do at least; is it so much?)\n"),
("        if (lane == 0) aims[place * 2 + z].answers = answers[z];\n","        if (lane == 0) aims[place * 2 + z].answers = answers[z];\n"),
("    if (lane != 0) return;\n    for (int z = 0; z < 2; z++) {\n        if ((work","    if (lane != 0) return;\n    for (int z = 0; z < 2; z++) {\n        aims[place * 2 + z].rated = rated[z] ? 1 : 0;\n        if ((work"),
])
edit('gpu/src/field.metal',[
("    uint duals, answers;      //","    uint rated;               // this side's own shots are to be rated (by `wave_shots`: 1 and the first group for it)\n    uint answers;      //"),
("(for a look: how many turns hold it down, bit 16: all are guessed ones; and how many answers to them were found)","(for a look: how many answers to what holds it down were found)"),
("""        aims[place * 2 + z].told = at;
        aims[place * 2 + z].n = n;
        q.full[1 - z] = 0;
    }
""","""        aims[place * 2 + z].told = at;
        aims[place * 2 + z].n = n;
        q.full[1 - z] = 0;
    }
    // And its own shots against what holds a side down: the best of them are turns to try.
    for (int z = 0; z < 2 && lane == 0; z++) {
        if (!((q.made >> (1 + z)) & 1) || aims[place * 2 + z].rated == 0) continue;
        const uint few = q.few[z], nt = q.nt[z], n = gun >= 0 && nt > few ? (nt - few + 31) / 32 : 0;
        const uint at = n == 0 ? 0 : atomic_fetch_add_explicit((device atomic_uint*)&h.jobs[0], n, memory_order_relaxed);
        if (at + n > h.jmax) atomic_fetch_or_explicit(&h.full, 256, memory_order_relaxed);
        for (uint k = 0; k < n && at + k < h.jmax; k++) jobs[at + k] = WvJob{at + n > h.jmax ? 0xFFFFFFFF : place * 2 + 1 - z, k | RATE, INFINITY, INFINITY, 0, 0, 0, 0};
        aims[place * 2 + z].rated = n == 0 ? 0 : 1 + at;
    }
"""),
("struct WvJob {\n","#define RATE (1u << 31)   // (in `WvJob.first`: these shots are rated for the side that has them)\nstruct WvJob {\n"),
("    const int gun = W.w->gun_at, x = s.x, nx = q.nx[1 - z];\n    const float goal = aims[at].least;\n    const uint few = q.few[1 - z], nt = q.nt[1 - z], t = few + jobs[tid].first * 32 + lane;\n",
 "    // (`rate`: the mix is what holds the other side down, and nothing is to be done about the shots)\n    const bool rate = (jobs[tid].first & RATE) != 0;\n    const uint part = jobs[tid].first & ~RATE;\n    const int gun = W.w->gun_at, x = s.x, nx = rate ? q.xdone[1 - z] : q.nx[1 - z];\n    const float goal = rate ? INFINITY : aims[at].least;\n    const uint few = q.few[1 - z], nt = q.nt[1 - z], t = few + part * 32 + lane;\n"),
("            if (o - few >= jobs[tid].first * 32 && o - few < jobs[tid].first * 32 + 32) own[(o - few) & 31] = k;\n","            if (o - few >= part * 32 && o - few < part * 32 + 32) own[(o - few) & 31] = k;\n"),
("        p[i] = mixes[place * 2 * WG + z * WG + i];\n        sum += p[i];\n        strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;\n        left |=","        p[i] = mixes[rate ? (h.lmax + place) * 2 * WG + (1 - z) * WG + i : place * 2 * WG + z * WG + i];\n        sum += p[i];\n        strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;\n        left |="),
("    const bool sure = v.x >= goal, fine = v.y >= goal;\n    for (int i = 0; i < WG && fine_col; i++) {","    if (rate) {\n        bites[tid * 32 + lane] = is_one ? v.z : INFINITY;\n        return;\n    }\n    const bool sure = v.x >= goal, fine = v.y >= goal;\n    for (int i = 0; i < WG && fine_col; i++) {"),
])
s=open('gpu/src/field.metal').read()
a=s.index("kernel void wave_tell("); b=s.index("// ---- shots that hit in the tick they are fired")
t=s[a:b]; assert t.rstrip().endswith("    }\n}")
t=t.rstrip()[:-1]+'''    // Its own shots that do best against what holds a side down get into its guess.
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1) || aims[place * 2 + z].rated == 0) continue;
        const uint few = q.few[z], from = aims[place * 2 + z].rated - 1, n = (q.nt[z] - few + 31) / 32;
        if (from + n > h.jmax) return;
        float best = z == 0 ? -q.hope[0] : q.hope[1];
        best -= 0.1f * wv_eps(h, r);
        uint who = 0xFFFFFFFF;
        for (uint k = 0; k < n && few + 32 * k + lane < q.nt[z]; k++) {
            const uint t = few + 32 * k + lane;
            const float v = found[(from + k) * 32 + lane];
            if (v >= best) continue;
            bool has = false;
            for (int i = 0; i < q.n[z]; i++) has = has || q.on[z][i] == t;
            if (has) continue;
            best = v;
            who = t;
        }
        float p[WG];
        for (int i = 0; i < WG; i++) p[i] = q.mix[z][i];
        for (uint k = 0; k < h.shots; k++) {
            const float m = simd_min(who == 0xFFFFFFFF ? INFINITY : best);
            if (m == INFINITY) break;
            const uint l = simd_min(who != 0xFFFFFFFF && best == m ? lane : 99u), t = simd_min(lane == l ? who : 0xFFFFFFFF);
            if (lane == l) who = 0xFFFFFFFF;
            if (lane == 0) wv_new(q, z, t, p, h.wave);
        }
        simdgroup_barrier(mem_flags::mem_device);
    }
}

'''
s=s[:a]+t+s[b:]
open('gpu/src/field.metal','w').write(s)
edit('gpu/src/wave.metal',[("    uint jobs[3], plans[3], jmax;","    uint shots;             // its own shots put into a guess at once (`wave_tell`)\n    uint jobs[3], plans[3], jmax;")])
edit('gpu/src/wave.rs',[("    tell: u32,\n    jobs:","    tell: u32,\n    shots: u32,\n    jobs:"),("            tell: std::env","            shots: std::env::var(\"WAVE_SHOTS\").map_or(2, |v| v.parse().unwrap()),\n            tell: std::env"),
("self.buf_of::<[f32; 2 * GUESS]>(0, V_MIXES, room.asked);","self.buf_of::<[f32; 2 * GUESS]>(0, V_MIXES, room.asked * 2);"),
("8 * GUESS + 64","16 * GUESS + 64")])
