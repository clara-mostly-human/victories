def edit(p,subs):
    s=open(p).read()
    for a,b,*n in subs:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a[:90]); s=s.replace(a,b)
    open(p,'w').write(s)
edit('gpu/src/wave.metal',[
("    float hope[2];         // what each side's guess could come to (as a worth to us), if all it hopes for were so (`ests`)\n};\nstatic_assert(sizeof(WvNode) == 80 + 22 * WG, \"WvNode\");",
 "    float hope[2];         // what each side's guess could come to (as a worth to us), if all it hopes for were so (`ests`)\n    uint now;              // how often it was worked on\n    uchar firm[4];         // how often in a row each side's mix has stood what it was held against (`wave_ask`)\n};\nstatic_assert(sizeof(WvNode) == 88 + 22 * WG, \"WvNode\");"),
("    uint jobs[3], plans[3], jmax;   // groups on the list, of `wave_shots` and `wave_plan`, and the room\n",
 "    uint jobs[3], plans[3], jmax;   // groups on the list, of `wave_shots` and `wave_plan`, and the room\n    uint turn;              // goes up whenever a layer is gone through\n"),
("// ---- the next part of a layer's cells,","""// ---- a layer is gone through (once more, maybe: before what is above it goes on)
kernel void wave_clear(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    h.turn += 1;
    device WvLayer& l = h.l[r];
    l.part = l.all_miss = l.all_born = 0;
    device WvCount* c[5] = {&h.l[r - 1].asked, &l.act, &l.cells, &l.miss, &l.born};
    for (int i = 0; i < 5; i++) {
        atomic_store_explicit(&c[i]->n, 0, memory_order_relaxed);
        atomic_store_explicit(&c[i]->groups, 0, memory_order_relaxed);
    }
}

// ---- the next part of a layer's cells,"""),
("""    float a = atomic_load_explicit(&asks[id].a, memory_order_relaxed) / 65536.0f, b = atomic_load_explicit(&asks[id].b, memory_order_relaxed) / 65536.0f;
    atomic_store_explicit(&asks[id].a, INT_MAX, memory_order_relaxed);
    atomic_store_explicit(&asks[id].b, INT_MIN, memory_order_relaxed);
    float2 v = bounds[id];
    float eps = wv_eps(h, r);
    if (v.y - v.x <= eps || v.x >= b - eps || v.y <= a + eps) return;
    device WvNode& q = nodes[id];
""","""    // (if the layer is gone through once more: what was asked before)
    device WvNode& q = nodes[id];
    const int ia = atomic_load_explicit(&asks[id].a, memory_order_relaxed), ib = atomic_load_explicit(&asks[id].b, memory_order_relaxed);
    float a = ia == INT_MAX ? q.a : ia / 65536.0f, b = ia == INT_MAX ? q.b : ib / 65536.0f;
    atomic_store_explicit(&asks[id].a, INT_MAX, memory_order_relaxed);
    atomic_store_explicit(&asks[id].b, INT_MIN, memory_order_relaxed);
    float2 v = bounds[id];
    float eps = wv_eps(h, r);
    q.a = a;
    q.b = b;
    if (v.y - v.x <= eps || v.x >= b - eps || v.y <= a + eps) return;
"""),
("        q.hope[0] = 1000;\n        q.hope[1] = -1000;\n    }\n","        q.hope[0] = 1000;\n        q.hope[1] = -1000;\n        q.now = 0;\n        q.firm[0] = q.firm[1] = 0;\n    }\n    q.now += 1;\n"),
("    q.a = a;\n    q.b = b;\n    for (int z = 0; z < 2; z++) {\n        if (!((q.made >> (1 + z)) & 1)) continue;\n        // A fresh","    for (int z = 0; z < 2; z++) {\n        if (!((q.made >> (1 + z)) & 1)) continue;\n        // A fresh"),
])
edit('gpu/src/field.metal',[("(h.wave & 255) << XWAVE","(q.now & 255) << XWAVE",2),("wv_new(q, z, t, p, h.wave)","wv_new(q, z, t, p, q.now)")])
edit('gpu/src/wave2.metal',[
("atomic_exchange_explicit(&q.wave, h.wave, memory_order_relaxed) == h.wave","atomic_exchange_explicit(&q.wave, h.turn, memory_order_relaxed) == h.turn"),
("h.wave * 0.7548777f","q.now * 0.7548777f"),
("((h.wave - (ex[k - few] >> XWAVE)) & 255) > 1","((q.now - (ex[k - few] >> XWAVE)) & 255) > 1"),
("q.used[z][i] = h.wave & 255","q.used[z][i] = q.now & 255"),
("mix[1 - z].p, h.wave)","mix[1 - z].p, q.now)"),("mix[z].p, h.wave)","mix[z].p, q.now)"),
("    const float eps = wv_eps(h, r), less = wv_eps(h, r - 1);\n    const uint work = q.made;\n","    const float eps = wv_eps(h, r), less = wv_eps(h, r - 1);\n    const uint work = q.made;\n    uint firm[2] = {q.firm[0], q.firm[1]};\n"),
("            for (int i = 0; i < WG; i++) mix[z].p[i] = q.mix[z][i];\n            mix[z].holds = was;\n        }\n","            for (int i = 0; i < WG; i++) mix[z].p[i] = q.mix[z][i];\n            mix[z].holds = was;\n            firm[z] = min(firm[z] + 1, 12u);\n        } else {\n            firm[z] = 0;\n        }\n"),
("""        // (the turns it has least to spare against come first, so many at once: a mix that fails does so against one of those, and
        // what the others lead to need not be known then)
""","""        // The turns it has least to spare against come first, of those the ones the other side thinks of, and only a few at once: a
        // mix that fails does so against one of those, and what the others lead to need not be known then. Twice as many each time
        // it still stands.
"""),
("        float slack[(WX + 64) / 32 + 1];\n","        float slack[(WX + 64) / 32 + 1], after[(WX + 64) / 32 + 1];\n"),
("            slack[k / 32] = INFINITY;\n            float lo = 0, is = 0;\n","            after[k / 32] = INFINITY;\n            float lo = 0, is = 0;\n"),
("            slack[k / 32] = max(is - goal, 0.0f);\n        }\n        for (uint c = 0; c < h.cols; c++) {","""            slack[k / 32] = max(is - goal, 0.0f);
            const uint t = k < few ? k : ex[k - few] & XSHOT;
            const bool gun = k < few && ((list[k] >> 5) & 7) == 4;
            float off = 2;
            for (int j = 0; j < q.n[1 - z]; j++) {
                const uint o = q.on[1 - z][j];
                if (o == t || (gun && (list[o] & 255) == ((list[t] & 31) | 1 << 5))) off = min(off, q.mix[1 - z][j] > 0 ? 0.0f : 1.0f);
            }
            after[k / 32] = slack[k / 32] + off * eps;
        }
        const uint most = min(h.cols << firm[z], many);
        for (uint c = 0; c < most; c++) {"""),
("                if (slack[j / 32] >= low) continue;\n                low = slack[j / 32];\n","                if (after[j / 32] >= low) continue;\n                low = after[j / 32];\n"),
("            slack[k / 32] = INFINITY;\n            const bool full","            after[k / 32] = INFINITY;\n            const bool full"),
("            const float spare = full ? 0.0f : m;\n","            const float spare = full ? 0.0f : slack[k / 32];\n"),
("        if ((work >> (1 + z)) & 1) q.hope[z] = z == 0 ? mix[z].holds : -mix[z].holds;\n","        if ((work >> (1 + z)) & 1) q.hope[z] = z == 0 ? mix[z].holds : -mix[z].holds;\n        q.firm[z] = firm[z];\n"),
])
edit('gpu/src/wave.rs',[
("    hope: [f32; 2],\n}\nconst _: () = assert!(std::mem::size_of::<Node>() == 80 + 22 * GUESS);","    hope: [f32; 2],\n    now: u32,\n    firm: [u8; 4],\n}\nconst _: () = assert!(std::mem::size_of::<Node>() == 88 + 22 * GUESS);"),
("    jmax: u32,\n}\n","    jmax: u32,\n    turn: u32,\n}\n"),
("let w = self.buf_of::<Head>(0, HEAD, 1)[0].wave; let mut n","let w = q.now; let mut n"),
("        l.extend([kernel(\"wave_begin%\"), as_told(112 * r + 4), kernel(\"wave_part%\"), 1]);","        l.extend([kernel(\"wave_clear%\"), 1, kernel(\"wave_begin%\"), as_told(112 * r + 4), kernel(\"wave_part%\"), 1]);"),
])
edit('gpu/src/last.rs',[('"wave_reset%", ','"wave_reset%", "wave_clear%", ')])
