kernel void w_lists(TABLES, WAVE, constant GAims& aim [[buffer(9)]], uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (g / 2 >= N.growing) return;
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* shares = (threadgroup float*)pool;
    THE_WAVE; WORLD;
    uint x = g & 1, node = t.lines[t.grow[g / 2]].node;
    device const WNode& d = t.nodes[node];
    GF f = pos[d.grown - 1].f[x], o = pos[d.grown - 1].f[1 - x];
    uint total = listed(c, f, o, (int)x, aim, rows + (size_t)(d.at[x] & (C.ring - 1)) * OUT + 1, C.even, m, codes, shares);
    uint at = simd_broadcast_first(m == 0 ? aadd(&N.acts, (total + ACT_STEP - 1) / ACT_STEP) : 0u);
    for (uint i = m; i < total; i += 32) new_act(acts[at * ACT_STEP + place_of(pool, total, i)], codes[i], shares[i]);
    if (m == 0) lists_at(t, node, x, at, total);
}
