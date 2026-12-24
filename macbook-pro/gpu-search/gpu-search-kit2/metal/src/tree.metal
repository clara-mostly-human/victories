#define TREE constant GCfg& cfg [[buffer(10)]], device GCount* counts [[buffer(11)]], device uint* args [[buffer(12)]], device GNode* nodes [[buffer(13)]], device GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device uint* hash [[buffer(16)]], device uint* claims [[buffer(17)]], device GLine* lines [[buffer(18)]], device uint* path [[buffer(19)]], device uint* lists [[buffer(20)]], device uint* picked [[buffer(21)]]
#define TREE_ Tree t; t.C = &cfg; t.N = counts; t.args = args; t.nodes = nodes; t.pos = pos; t.acts = acts; t.hash = hash; t.claims = claims; t.lines = lines; t.path = path; t.lists = lists; t.picks = picked
#define NETIN device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]]
kernel void w_start(TREE, constant uint& levels [[buffer(30)]]) { TREE_; wave_start(t, levels); }
kernel void w_fill(TREE, constant uint& l [[buffer(30)]], uint i [[thread_position_in_grid]]) { TREE_; wave_fill(t, l, i); }
kernel void w_go(TREE, constant uint& l [[buffer(30)]], uint i [[thread_position_in_grid]]) { TREE_; wave_go(t, l, i); }
kernel void w_make(TABLES, TREE, NETIN, uint i [[thread_position_in_grid]]) { TREE_; WORLD; wave_make(t, c, i, idx, val, cnt); }
kernel void w_learn(TABLES, constant GAims& aim [[buffer(9)]], TREE, device const float* out [[buffer(29)]], uint v [[thread_position_in_grid]]) { TREE_; WORLD; wave_learn(t, c, aim, out, v); }
kernel void w_back(TREE, uint i [[thread_position_in_grid]]) { TREE_; wave_back(t, i); }
kernel void w_plant(TABLES, TREE, NETIN) { TREE_; WORLD; plant(t, c, idx, val, cnt); }
