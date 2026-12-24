def edit(p,subs):
    s=open(p).read()
    for a,b,*n in subs:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a[:90]); s=s.replace(a,b)
    open(p,'w').write(s)
s=open('field.metal').read()
a=s.index("    if (part == FW * FW / 32) {\n        int far = 0;"); b=s.index("    int2 v = int2((int)(t % FW) - FW / 2, (int)(t / FW) - FW / 2);\n    v = turned_back(pic, v.x, v.y);\n    float most = 0;")
s=s[:a]+'''    // (only tiles where it can be, or could before)
    const int box = jobs[tid].bites, wide = 2 * box + 1;
    if (lane == 0 && part == 0) to[FFAR] = jobs[tid].near;
    const uint t = part * 32 + lane;
    if (t >= (uint)(wide * wide)) return;
    int2 v = int2((int)t % wide - box, (int)t / wide - box);
    device Chance& out = to[fl_tile(v)];
'''+s[b+len("    int2 v = int2((int)(t % FW) - FW / 2, (int)(t / FW) - FW / 2);\n"):]
s=s.replace("    to[t] = (Chance)min(ceil(most / whole + 0.3f), (float)TWICE);","    out = (Chance)min(ceil(most / whole + 0.3f), (float)TWICE);")
s=s.replace('''. A group for each
// tick and 32 tiles, a thread a tile; the last one of a tick, with a single tile, works out how far off the plan can be too.''','''. A group for each
// tick and 32 tiles, a thread a tile.''')
s=s.replace("(in `wave_plan`: the tick, and which 32 tiles)","(in `wave_plan`: the tick, and which 32 tiles; `bites`: how far off tiles are looked at, `near`: how far off it can be)")
s=s.replace("    for (uint k = 0; k < h.fs / 2; k++) ((device uint*)to)[k] = 0;","    for (int k = 0; k < d * FT / 2; k++) ((device uint*)to)[k] = 0;")
open('field.metal','w').write(s)
s=open('wave2.metal').read()
a=s.index("            const uint n = r * (FW * FW / 32 + 1);"); b=s.index("        if (z == 0) {\n            out.x = max(out.x, sure);")
s=s[:a]+'''            // How far off it can be tick by tick, and the groups for the tiles in between.
            device const uint* ex = extras + q.xat[1 - z];
            int far[8], box[8];
            uint n = 0;
            for (int k = 1; k <= (int)r; k++) {
                int f = 0;
                for (uint j = lane; j < few + all_else.n; j += 32) {
                    if (j >= few && (ex[j - few] & XREST) == 0) continue;
                    for (int i = 0; i < WG; i++) {
                        if (p[i] == 0) continue;
                        const WvCell o = cells[strip[i] + j];
                        if (j >= few && o.child != NONE && o.child >= LATER) continue;
                        const int2 come = abs(wv_come(o.where, z));
                        f = max(f, max(come.x, come.y) + (k == 1 ? 0 : wv_far(o, z, k - 1, r - 1, fields, h)));
                    }
                }
                far[k] = simd_max(f);
                box[k] = min(max(far[k], (int)fl_side(fields, h, id, z)[(k - 1) * FT + FFAR]), FW / 2);
                n += ((2 * box[k] + 1) * (2 * box[k] + 1) + 31) / 32;
            }
            if (lane == 0) {
                uint at = atomic_fetch_add_explicit((device atomic_uint*)&h.plans[0], n, memory_order_relaxed);
                if (at + n > h.jmax) {
                    atomic_fetch_or_explicit(&h.full, 512, memory_order_relaxed);
                } else {
                    for (int k = 1; k <= (int)r; k++) for (int t = 0; t < (2 * box[k] + 1) * (2 * box[k] + 1); t += 32) {
                        jobs[at++] = WvJob{place * 2 + z, (uint)k << 8 | t / 32, 0, 0, (uint)box[k], (uint)far[k], 0, 0};
                    }
                }
            }
        }
'''+s[b:]
s=s.replace("        if (r < h.depth && sure > (z == 0 ? out.x : -out.y)) {","        if (sure < (z == 0 ? out.x : -out.y) + 0.05f * wv_eps(h, r)) sure = -INFINITY;     // (not worth it)\n        if (r < h.depth && sure > (z == 0 ? out.x : -out.y)) {")
x="device const WvAims* aims [[buffer(27)]], device WvJob* jobs [[buffer(8)]], uint tid"
assert s.count(x)==1; s=s.replace(x,"device WvAims* aims [[buffer(27)]], device WvJob* jobs [[buffer(8)]], device Chance* fields [[buffer(28)]], device const uint* extras [[buffer(29)]], uint tid")
open('wave2.metal','w').write(s)
