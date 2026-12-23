// The searches of `forest.h` on the graphics chip: a kernel for every step, each a thin cover over the function there.
// `Stream` (forest.rs) has the order of the steps. Some take their number of thread groups from `FCount::args`.
#define FOREST constant FTree* told [[buffer(9)]], device const FPlace* table [[buffer(10)]], device FCount* count [[buffer(11)]], device GFresh* fresh [[buffer(12)]], device GSeen* seen [[buffer(13)]], device char* store [[buffer(14)]], device FTree* trees [[buffer(15)]], device char* own [[buffer(16)]], device GRow* ring [[buffer(19)]], device FBoard* boards [[buffer(20)]], device const GPos* asked [[buffer(17)]], device const uint* asked_view [[buffer(18)]], device GRow* answers [[buffer(21)]], constant FAsk& ask [[buffer(30)]]
#define THIS Forest w; w.A = &ask; w.N = count; w.fresh = fresh; w.seen = seen; w.store = store; w.trees = trees; w.told = told; w.table = table; w.ring = ring; w.boards = boards; w.asked = asked; w.asked_view = asked_view; w.answers = answers; \
    w.lines = (device FLine*)(own + SC_LINES); w.tails = (device FStep*)(own + SC_TAILS); w.leaf = (device uint*)(own + SC_LEAF); w.grow = (device uint*)(own + SC_GROW); w.leaf_row = (device uint*)(own + SC_ROW); w.leaf_pos = (device GPos*)(own + SC_POS)

kernel void w_walk(FOREST, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    THIS;
    f_walk(w, g, m);
}
kernel void w_next(FOREST) {
    THIS;
    f_next(w);
}
kernel void w_grow(TABLES, FOREST, uint i [[thread_position_in_grid]]) {
    WORLD;
    THIS;
    f_grow(w, c, i);
}
// a SIMD group a list: fighter `g & 1`'s at a position that a second line came to
kernel void w_lists(TABLES, FOREST, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* part = (threadgroup float*)pool;
    WORLD;
    THIS;
    if (g / 2 >= count->n_growing) return;
    device const FLine& L = w.lines[w.grow[g / 2]];
    uint x = g & 1, node = L.node, from, to;
    if (L.state == L_WIDE && (L.pair >> x & 1) == 0) return;
    Grove t = grove(w, L.slot);
    device FNode& d = t.nodes[node];
    device const GPos& s = t.pos[d.grown - 1];
    float4 z = float4(((device const packed_half4*)(t.rows + (size_t)(2 * node + x) * OUT + 1))[way_of(m)]);
    GF f = s.f[x], o = s.f[1 - x];
    uint total = listed(c, s, f, o, (int)x, w.told[L.slot].aim, z, ask.even, m, codes, part);
    uint room = room_of(L, x, total, from, to), at = 0;
    if (simd_is_first()) at = aadd(&t.T->acts, room);
    at = simd_broadcast_first(at);
    for (uint i = m; i < total; i += 32) {
        uint place = place_of(pool, total, i);
        if (place >= from && place < to) new_act(t.acts[at * ACT_STEP + place - from], codes[i], part[i]);
    }
    if (simd_is_first()) lists_at(d, L, x, total, at);
}
kernel void w_leaf(TABLES, FOREST, NETIN, uint i [[thread_position_in_grid]]) {
    WORLD;
    THIS;
    f_leaf(w, c, i);
    for (uint x = 0; x < 2; x++) f_read(w, c, 2 * i + x, idx, val, cnt);
}
kernel void w_back(FOREST, device const float* out [[buffer(29)]], uint i [[thread_position_in_grid]]) {
    THIS;
    f_back(w, out, i);
}
kernel void w_answer(FOREST, device const float* out [[buffer(29)]], uint i [[thread_position_in_grid]]) {
    THIS;
    f_answer(w, out, i);
}
