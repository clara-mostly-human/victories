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
    got[at].name = name_of(s);
}
kernel void f_read(TABLES, ASKS, NETIN, device const GPos* pos [[buffer(14)]], uint v [[thread_position_in_grid]]) {
    if (v / 2 >= value >> 16) {
        if (v < NV) cnt[v] = 0;
        return;
    }
    WORLD;
    GPos s = pos[asks[(value & 0xffff) + v / 2].id];
    cnt[v] = (ushort)encode(c, s, (int)(v & 1), idx + v * CAPIN, val + v * CAPIN);
}
// next to nothing: see `gm_beat`
kernel void f_beat(device uint* out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i; }
// a SIMD group a view
kernel void f_learn(TABLES, constant GAims& aim [[buffer(9)]], constant GCfg& cfg [[buffer(10)]], device uint* n_acts [[buffer(11)]], ASKS, device const GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device GGot* got [[buffer(19)]],
                    device const float* out [[buffer(29)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v / 2 >= value >> 16) return;
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* shares = (threadgroup float*)pool;
    WORLD;
    uint at = (value & 0xffff) + v / 2, id = asks[at].id, x = v & 1;
    device GGot& g = got[at];
    if (x == 0 && m == 31) g.v = tanh((out[v * OUT] - out[(v + 1) * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    uint total = listed(c, f, o, (int)x, aim, out + v * OUT + 1, cfg.even, m, codes, shares);
    uint part = (value & 0xffff) / (NV / 2);
    uint from = simd_broadcast_first(m == 0 ? aadd(n_acts + part, (total + LIST_STEP - 1) / LIST_STEP * LIST_STEP) : 0u);
    if (m == 0) {
        g.acts[x] = from;
        g.len[x] = total;
    }
    if (from + TURNS_MAX > (part + 1) * PART_LEN(cfg.max_acts)) return;
    // (every thread takes every 32nd turn: the ways of moving have from none to nine)
    for (uint i = m; i < total; i += 32) new_act(acts[from + place_of(pool, total, i)], codes[i], shares[i]);
}
