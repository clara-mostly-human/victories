// The search in waves on the graphics chip: a kernel for every step of `wave.h`, each a thin cover over the function there.
// `Ocean` (ocean.rs) has the order of the steps. Most take their number of thread groups from `WCount::args`.
#define SEA constant WCfg& cfg [[buffer(10)]], device WCount* count [[buffer(11)]], device GFresh* fresh [[buffer(12)]], device GSeen* seen [[buffer(13)]], device WNode* nodes [[buffer(14)]], device GPos* pos [[buffer(15)]], device GAct* acts [[buffer(16)]], device WKid* kids [[buffer(17)]], device char* own [[buffer(18)]], device GRow* rows [[buffer(19)]], device WBoard* boards [[buffer(20)]], device char* nine [[buffer(21)]], constant WAsk& ask [[buffer(30)]]
#define WAVE Wave t; t.C = &cfg; t.A = &ask; t.N = count; t.nodes = nodes; t.pos = pos; t.acts = acts; t.kids = kids; t.boards = boards; t.rows = rows; t.fresh = fresh; t.seen = seen; \
    t.items = (device WItem*)(own + SC_ITEMS); t.sums = (device WSum*)(own + SC_SUMS); t.todo = (device uint*)(own + SC_TODO); t.lines = (device WLine*)(own + SC_LINES); t.tails = (device WStep*)(own + SC_TAILS); \
    t.leaf = (device uint*)(own + SC_LEAF); t.grow = (device uint*)(own + SC_GROW); t.leaf_pos = (device GPos*)(own + SC_POS); t.leaf_row = (device uint*)(own + SC_ROW); t.away_view = (device uint*)(own + SC_AWAY); \
    t.filled = (device uint*)nine; t.away = (device WAway*)(nine + PLACES_ * sizeof(uint))

// the first position of all is in `pos[0]` and `nodes[0]`: it goes through the network, and gets its lists (`wave_plant` in wave.cpp)
kernel void w_plant(SEA) {
    WAVE;
    device WCount& N = *count;
    N.rows += fresh->n;
    N.now = ask.now;
    N.begun += 1;
    fresh->now = ask.now;
    fresh->n = 0;
    fresh->had = 0;
    fresh->lists = 0;
    EACH for (uint k = 0; k < A_ALL; k++) args_to(N.args[k], 0, 1);
    args_to(N.args[A_LEAF], 1, 1);
    args_to(N.args[A_FIRST], 1, 0);
    args_to(N.args[A_SECOND], H2 / 32, 0);
    args_to(N.args[A_THIRD], OUT / 24, 0);
    args_to(N.args[A_BACK], 1, 1);
    args_to(N.args[A_LISTS], 1, 1);
    N.lines_now = 1;
    N.leaves = 1;
    N.growing = 1;
    WLine L;
    L.item = NONE;
    L.x = L.y = L.node = L.pair = L.at[0] = L.at[1] = L.len = L.id = L.many = 0;
    L.state = L_GROW;
    L.leaf = 1;
    L.v = 0.0f;
    t.lines[0] = L;
    t.leaf[0] = 0;
    t.grow[0] = 0;
    t.leaf_pos[0] = pos[0];
    t.leaf_row[0] = 0;
}
// thread groups of one SIMD group each, as many as the hand-over says: the first begins the wave, then all take from the queue
kernel void w_split(SEA, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    WAVE;
    wave_split(t, g, m);
}
kernel void w_walk(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_walk(t, i);
}
// a SIMD group a position that a second line came to: its place in the store, and both fighters' lists there
kernel void w_lists(TABLES, constant GAims& aim [[buffer(9)]], SEA, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* part = (threadgroup float*)pool;
    WORLD;
    WAVE;
    if (g >= count->growing) return;
    uint node = t.lines[t.grow[g]].node, at[2] = {nodes[node].at[0], nodes[node].at[1]};
    if (m == 0) wave_grow(t, c, g);
    threadgroup_barrier(mem_flags::mem_device);
    uint place = nodes[node].grown - 1;
    for (uint x = 0; x < 2; x++) {
        float4 z = float4(((device const packed_half4*)(rows + (size_t)(at[x] & (cfg.ring - 1)) * OUT + 1))[way_of(m)]);
        GF f = pos[place].f[x], o = pos[place].f[1 - x];
        uint total = listed(c, f, o, (int)x, aim, z, cfg.even, m, codes, part);
        uint from = simd_broadcast_first(m == 0 ? aadd(&count->acts, (total + ACT_STEP - 1) / ACT_STEP) : 0u);
        for (uint i = m; i < total; i += 32) new_act(acts[from * ACT_STEP + place_of(pool, total, i)], codes[i], part[i]);
        if (m == 0) lists_at(t, node, x, from, total);
        threadgroup_barrier(mem_flags::mem_threadgroup);
    }
}
kernel void w_leaf(TABLES, SEA, NETIN, uint i [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    wave_leaf(t, c, i);
    for (uint x = 0; x < 2; x++) wave_read(t, c, 2 * i + x, idx, val, cnt);
}
// the first position of all, as each fighter sees it
kernel void w_read(TABLES, SEA, NETIN, uint v [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    if (v < 2) wave_read(t, c, v, idx, val, cnt);
}
// Boards go to the Neural Engine: the network's own inputs, all of them, zeros too, in half floats. `level`: which of the wave's places
// this is for; slot 27 has that place's memory.
kernel void w_send(TABLES, SEA, NETIN, device half* x [[buffer(27)]], uint u [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    uint v = 0;
    if (wave_send(t, (ask.level << PLACE_BITS) + u, v) == NONE) return;
    device half* r = x + u * ask.x_row;
    for (uint i = 0; i < NET_IN; i++) r[i] = 0.0h;
    c.sums = false;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, false);
    uint n = (uint)encode(c, t.leaf_pos[v >> 1], (int)(v & 1), o);
    for (uint k = 0; k < n; k++) r[idx[v * CAPIN + k]] = (half)val[v * CAPIN + k];
}
// its answers: `level`: which of the places to be emptied; slot 28 has its memory
kernel void w_late(SEA, device const half* y [[buffer(28)]], uint u [[thread_position_in_grid]]) {
    WAVE;
    WAway w;
    uint at;
    if (!late_at(t, (ask.level << PLACE_BITS) + u, w, at)) return;
    row_wide(rows + (size_t)(w.row & (cfg.ring - 1)) * OUT, y + u * ask.y_row);
    wave_late(t, w);
}
kernel void w_mend(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_mend(t, i);
}
kernel void w_back(SEA, device const float* out [[buffer(29)]], uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_back(t, out, i);
}
// next to nothing: see `gm_beat`
kernel void w_beat(device uint* out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i; }
