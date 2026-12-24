#define WAVE constant WCfg& C [[buffer(10)]], constant WAsk& A [[buffer(30)]], device WCount& N [[buffer(11)]], device WNode* nodes [[buffer(15)]], device GPos* pos [[buffer(14)]], device GAct* acts [[buffer(16)]], device WKid* kids [[buffer(17)]], device WBoard* boards [[buffer(18)]], device GRow* rows [[buffer(19)]], FRESH, device char* scratch [[buffer(20)]]
#define THE_WAVE Wave t; t.C = &C; t.A = &A; t.N = &N; t.nodes = nodes; t.pos = pos; t.acts = acts; t.kids = kids; t.boards = boards; t.rows = rows; t.fresh = fresh; t.seen = seen; \
    t.items = (device WItem*)(scratch + SC_ITEMS); t.sums = (device WSum*)(scratch + SC_SUMS); t.lines = (device WLine*)(scratch + SC_LINES); t.tails = (device WStep*)(scratch + SC_TAILS); t.leaf = (device uint*)(scratch + SC_LEAF); \
    t.grow = (device uint*)(scratch + SC_GROW); t.leaf_pos = (device GPos*)(scratch + SC_POS); t.leaf_row = (device uint*)(scratch + SC_ROW)
kernel void w_open(WAVE) { THE_WAVE; wave_open(t); }
kernel void w_split(WAVE, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) { THE_WAVE; wave_split(t, A.level, g, m); }
kernel void w_walk(WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; wave_walk(t, i); }
kernel void w_grow(TABLES, WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; WORLD; wave_grow(t, c, i); }
kernel void w_leaf(TABLES, WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; WORLD; wave_leaf(t, c, i); }
kernel void w_read(TABLES, WAVE, device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]], uint i [[thread_position_in_grid]]) { THE_WAVE; WORLD; wave_read(t, c, i, idx, val, cnt); }
kernel void w_learn(WAVE, device const float* out [[buffer(29)]], uint i [[thread_position_in_grid]]) { THE_WAVE; wave_learn(t, out, i); }
kernel void w_back(WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; wave_back(t, i); }
kernel void w_up(WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; wave_up(t, A.level, i); }
