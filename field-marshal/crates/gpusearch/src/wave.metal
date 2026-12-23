// The search in waves on the graphics chip: a kernel for every step of `wave.h`, each a thin cover over the function there.
// `Ocean` (ocean.rs) has the order of the steps. Most take their number of thread groups from `WCount::args`.
#define SEA constant WCfg& cfg [[buffer(10)]], device WCount* count [[buffer(11)]], device GFresh* fresh [[buffer(12)]], device GSeen* seen [[buffer(13)]], device WNode* nodes [[buffer(14)]], device GPos* pos [[buffer(15)]], device GAct* acts [[buffer(16)]], device WKid* kids [[buffer(17)]], device char* own [[buffer(18)]], device GRow* rows [[buffer(19)]], device WBoard* boards [[buffer(20)]], device char* nine [[buffer(21)]], constant WAsk& ask [[buffer(30)]]
#define WAVE Wave t; device char* mine = own + (ask.now & 1) * SC_ALL; t.C = &cfg; t.A = &ask; t.N = count; t.O = &count->own[ask.now & 1]; t.nodes = nodes; t.pos = pos; t.acts = acts; t.kids = kids; t.boards = boards; t.rows = rows; t.fresh = fresh; t.seen = seen; \
    t.items = (device WItem*)(mine + SC_ITEMS); t.sums = (device WSum*)(mine + SC_SUMS); t.todo = (device uint*)(mine + SC_TODO); t.lines = (device WLine*)(mine + SC_LINES); t.tails = (device WStep*)(mine + SC_TAILS); \
    t.leaf = (device uint*)(mine + SC_LEAF); t.grow = (device uint*)(mine + SC_GROW); t.listed = (device uint*)(mine + SC_LISTED); t.leaf_pos = (device GPos*)(mine + SC_POS); t.leaf_row = (device uint*)(mine + SC_ROW); t.away_view = (device uint*)(mine + SC_AWAY); \
    t.filled = (device uint*)nine; t.away = (device WAway*)(nine + PLACES_ * sizeof(uint))

// the first position of all is in `pos[0]` and `nodes[0]`: it goes through the network, and gets its lists (`wave_plant` in wave.cpp)
kernel void w_plant(SEA) {
    WAVE;
    device WCount& N = *count;
    N.rows += fresh->n + min(N.away, N.may);
    N.now = ask.now;
    aadd(&N.begun, 1);
    N.away = 0;
    N.may = 0;
    fresh->now = ask.now;
    fresh->n = 0;
    fresh->had = 0;
    fresh->lists = 0;
    device WOwn& O = *t.O;
    EACH for (uint k = 0; k < A_ALL; k++) args_to(O.args[k], 0, 1);
    args_to(O.args[A_LEAF], 1, 1);
    args_to(O.args[A_FIRST], 1, 0);
    args_to(O.args[A_SECOND], H2 / 32, 0);
    args_to(O.args[A_THIRD], OUT / 24, 0);
    args_to(O.args[A_BACK], 1, 1);
    args_to(O.args[A_LISTS], 2, 1);
    args_to(O.args[A_SHOW], 1, 1);
    O.wide = 0;
    O.items = 0;
    O.lines_now = 1;
    O.leaves = 1;
    O.growing = 1;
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
kernel void w_open(SEA) {
    WAVE;
    wave_open(t);
}
kernel void w_next(SEA) {
    WAVE;
    wave_next(t);
}
kernel void w_split(SEA, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    WAVE;
    wave_split(t, g, m);
}
kernel void w_walk(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_walk(t, i);
}
// 32 positions a SIMD group (in the step after it, it would be one: the game is long, and every other thread would wait for it)
kernel void w_grow(TABLES, SEA, uint i [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    wave_grow(t, c, in_piece(ask.level, i));
}
// a SIMD group a list: fighter `g & 1`'s at a position that a second line came to
kernel void w_lists(TABLES, constant GAims& aim [[buffer(9)]], SEA, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* part = (threadgroup float*)pool;
    WORLD;
    WAVE;
    g = piece_of(ask.level, g);
    if (g / 2 >= t.O->growing) return;
    uint x = g & 1, node = t.lines[t.grow[g / 2]].node, at = nodes[node].at[x], place = nodes[node].grown - 1;
    float4 z = float4(((device const packed_half4*)(rows + (size_t)(at & (cfg.ring - 1)) * OUT + 1))[way_of(m)]);
    GF f = pos[place].f[x], o = pos[place].f[1 - x];
    uint total = listed(c, pos[place], f, o, (int)x, aim, z, cfg.even, m, codes, part);
    uint from = simd_broadcast_first(m == 0 ? aadd(&count->acts, (total + ACT_STEP - 1) / ACT_STEP) : 0u);
    for (uint i = m; i < total; i += 32) new_act(acts[from * ACT_STEP + place_of(pool, total, i)], codes[i], part[i]);
    if (m == 0) lists_at(t, g / 2, x, from, total);
}
kernel void w_show(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_show(t, i);
}
kernel void w_leaf(TABLES, SEA, NETIN, uint i [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    i = in_piece(ask.level, i);
    wave_leaf(t, c, i);
    for (uint x = 0; x < 2; x++) wave_read(t, c, 2 * i + x, idx, val, cnt);
}
// the first position of all, as each fighter sees it
kernel void w_read(TABLES, SEA, NETIN, uint v [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    if (v < 2) wave_read(t, c, v, idx, val, cnt);
}
// Boards go to the Neural Engine: the network's own inputs, all of them, zeros too, in half floats. PLACE_VIEWS threads a place.
kernel void w_send(TABLES, SEA, NETIN, uint i [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    uint v = 0;
    if (wave_send(t, i, v) == NONE) return;
    device half* r = ask.x_at[i >> PLACE_BITS] + (i & (PLACE_VIEWS - 1)) * ask.x_row;
    for (uint k = 0; k < NET_IN; k++) r[k] = 0.0h;
    c.sums = false;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, false);
    uint n = (uint)encode(c, t.leaf_pos[v >> 1], (int)(v & 1), o);
    for (uint k = 0; k < n; k++) r[idx[v * CAPIN + k]] = (half)val[v * CAPIN + k];
}
// its answers
kernel void w_late(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    WAway w;
    uint at;
    if (!late_at(t, i, w, at)) return;
    row_wide(rows + (size_t)(w.row & (cfg.ring - 1)) * OUT, ask.y_at[i >> PLACE_BITS] + (i & (PLACE_VIEWS - 1)) * ask.y_row);
    wave_late(t, w);
}
kernel void w_mend(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_mend(t, i);
}
kernel void w_back(SEA, device const float* out [[buffer(29)]], uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_back(t, out, in_piece(ask.level, i));
}
kernel void w_up(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_up(t, i);
}
// next to nothing: see `gm_beat`
kernel void w_beat(device uint* out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i; }
