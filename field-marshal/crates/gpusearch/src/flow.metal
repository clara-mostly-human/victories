// The graphics chip's part of the steady flow (`flow.h`): a batch of positions, `value` = where it starts in the lists of
// asks and answers | how many << 16.
#define ASKS device const GAsk* asks [[buffer(18)]], constant uint& value [[buffer(30)]]
kernel void f_step(TABLES, ASKS, device GPos* pos [[buffer(14)]], device GGot* got [[buffer(19)]], uint i [[thread_position_in_grid]]) {
    if (i >= value >> 16) return;
    WORLD;
    uint at = (value & 0xffff) + i;
    GAsk a = asks[at];
    if (a.from == NONE) {
        got[at].result = pos[a.id].result;
        got[at].name = GName{0u, 0u};
        return;
    }
    GPos s = pos[a.from];
    step(c, s, a.code[0], a.code[1]);
    pos[a.id] = s;
    got[at].result = (uint)s.result | (s.flags != 0 ? 256u : 0u);
#if NAMES
    got[at].name = name_of(s);
#endif
}
kernel void f_read(TABLES, ASKS, NETIN, FRESH, device const GKnown* known [[buffer(16)]], device const half* kept [[buffer(17)]], device float* out [[buffer(29)]], device const GPos* pos [[buffer(14)]], uint v [[thread_position_in_grid]]) {
    if (v / 2 >= value >> 16) return;
    WORLD;
    GPos s = pos[asks[(value & 0xffff) + v / 2].id];
    device ushort* i0 = idx + v * CAPIN;
    device float* v0 = val + v * CAPIN;
    int n = encode(c, s, (int)(v & 1), i0, v0);
    cnt[v] = (ushort)n;
    device GFresh& f = fresh[PLACE];
    uint row = v;
    if (f.now != 0) {
        GName k = {0x243f6a88u + SALT, 0x13198a2eu};
        for (int i = 0; i < n; i++) {
            name_more(k, (uint)i0[i]);
            name_more(k, as_type<uint>(v0[i]));
        }
        seen[v].a = k.a;
        seen[v].b = k.b;
        uint at = k.a & (KNOWN - 1);
        GKnown e = known[at];
        if (e.a == k.a && e.b == k.b && e.now != 0) {
            // (`third` writes whole tiles, which end before the last rows)
            row = NV + TILE - 1 - aadd(&f.had, 1);
            seen[v].row = row;
            out[row * OUT] = e.v;
            for (uint i = 1; i < OUT; i++) out[row * OUT + i] = kept[at * OUT + i];
            return;
        }
        row = aadd(&f.n, 1);
    }
    seen[v].row = row;
    seen[row].view = v;
}
// next to nothing: see `gm_beat`
kernel void f_beat(device uint* out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i; }
// a SIMD group a view
kernel void f_learn(TABLES, constant GAims& aim [[buffer(9)]], constant GCfg& cfg [[buffer(10)]], device uint* n_acts [[buffer(11)]], ASKS, device const GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device GGot* got [[buffer(19)]],
                    device const float* out [[buffer(29)]], FRESH, device GKnown* known [[buffer(16)]], device half* kept [[buffer(17)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v / 2 >= value >> 16) return;
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* shares = (threadgroup float*)pool;
    WORLD;
    uint at = (value & 0xffff) + v / 2, id = asks[at].id, x = v & 1;
    device GGot& g = got[at];
    uint row = seen[v].row;
    if (x == 0 && m == 31) g.v = tanh((out[row * OUT] - out[seen[v + 1].row * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    uint total = listed(c, f, o, (int)x, aim, out + row * OUT + 1, cfg.even, m, codes, shares);
    uint part = (value & 0xffff) / (NV / 2);
    uint from = simd_broadcast_first(m == 0 ? aadd(n_acts + part, (total + LIST_STEP - 1) / LIST_STEP * LIST_STEP) : 0u);
    if (m == 0) {
        g.acts[x] = from;
        g.len[x] = total;
    }
    device GFresh& fr = fresh[PLACE];
    if (fr.now != 0 && row < fr.n) {
        // new: it is known from now on. (One view of a batch at most writes to a place, the first that comes there.)
        uint at = seen[v].a & (KNOWN - 1);
        if (simd_broadcast_first(m == 0 && aswap(&known[at].now, fr.now) != fr.now ? 1u : 0u) != 0) {
            if (m == 0) {
                known[at].a = seen[v].a;
                known[at].b = seen[v].b;
                known[at].v = out[row * OUT];
            }
            for (uint i = m; i < OUT; i += 32) kept[at * OUT + i] = (half)out[row * OUT + i];
        }
    }
    if (from + TURNS_MAX > (part + 1) * PART_LEN(cfg.max_acts)) return;
    // (every thread takes every 32nd turn: the ways of moving have from none to nine)
    for (uint i = m; i < total; i += 32) new_act(acts[from + place_of(pool, total, i)], codes[i], shares[i]);
}
