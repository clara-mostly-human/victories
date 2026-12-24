#define TREE constant GCfg& cfg [[buffer(10)]], device GCount* counts [[buffer(11)]], device uint* args [[buffer(12)]], device GNode* nodes [[buffer(13)]], device GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device uint* hash [[buffer(16)]], device uint* claims [[buffer(17)]], device GLine* lines [[buffer(18)]], device uint* path [[buffer(19)]], device uint* lists [[buffer(20)]], device uint* picked [[buffer(21)]]
#define TREE_ Tree t; t.C = &cfg; t.N = counts; t.args = args; t.nodes = nodes; t.pos = pos; t.acts = acts; t.hash = hash; t.claims = claims; t.lines = lines; t.path = path; t.lists = lists; t.picks = picked
kernel void w_start(TREE, constant uint& levels [[buffer(30)]]) { TREE_; wave_start(t, levels); }
kernel void w_fill(TREE, constant uint& l [[buffer(30)]], uint i [[thread_position_in_grid]]) { TREE_; wave_fill(t, l, i); }
kernel void w_go(TREE, constant uint& l [[buffer(30)]], uint i [[thread_position_in_grid]]) { TREE_; wave_go(t, l, i); }
kernel void w_make(TABLES, TREE, uint i [[thread_position_in_grid]]) { TREE_; WORLD; wave_make(t, c, i); }
kernel void w_read(TABLES, TREE, NETIN, uint v [[thread_position_in_grid]]) { TREE_; WORLD; wave_read(t, c, v, idx, val, cnt); }
// `wave_learn` with a thread for every way of moving
kernel void w_learn(TABLES, constant GAims& aim [[buffer(9)]], TREE, device const float* out [[buffer(29)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    TREE_;
    if (v / 2 >= counts->n_leaves) return;
    threadgroup float pool[TURNS_MAX];
    WORLD;
    uint id = leaves_at(t)[v / 2], x = v & 1;
    if (v % 2 == 0 && m == 31) nodes[id].v = tanh((out[v * OUT] - out[(v + 1) * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    Listed l;
    listed(c, f, o, (int)x, aim, out + v * OUT + 1, cfg.even, m, pool, l);
    uint at = simd_broadcast_first(m == 0 ? list_starts(t, id, x, l.total) : 0u);
    for (uint i = 0; i < l.n; i++) new_act(acts[at + l.place[i]], l.code[i], l.prior[i]);
}
kernel void w_back(TREE, uint i [[thread_position_in_grid]]) { TREE_; wave_back(t, i); }
kernel void w_plant(TREE) { TREE_; plant(t); }
