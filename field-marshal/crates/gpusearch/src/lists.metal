#define NETIN device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]]
// A list of turns with its shares, by one SIMD group: a thread for every way of moving (`turns_of`), so the slowest thread
// has nine turns to look at and not the whole list.
// `logits`: the network's numbers for the kinds of turn; `codes` and `pool`: room for the turns of the whole list and their
// shares, which are there for all threads when this returns, in the engine's order. Returns how many. As `turns` and `shares`.
inline uint listed(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, device const float* logits, float even, uint m, threadgroup uint* codes, threadgroup float* pool) {
    uint code[MOVE_TURNS];
    float prior[MOVE_TURNS];
    uint n = m < MOVES ? (uint)turns_of(c, f, o, x, aim, (int)m, code) : 0;
    uint at = simd_prefix_exclusive_sum(n), total = simd_sum(n);
    // turns of one kind share its number, and all turns of a kind belong to one way of moving
    int kind[MOVE_TURNS];
    for (uint i = 0; i < n; i++) kind[i] = kind_of_turn(code[i]);
    float top = -1e30f;
    for (uint i = 0; i < n; i++) {
        int same = 0;
        for (uint j = 0; j < n; j++) same += kind[j] == kind[i] ? 1 : 0;
        prior[i] = logits[kind[i]] - (same > 1 ? log((float)same) : 0.0f);
        top = max(top, prior[i]);
    }
    top = simd_max(top);
    float sum = 0.0f;
    for (uint i = 0; i < n; i++) {
        prior[i] = exp(prior[i] - top);
        sum += prior[i];
    }
    float scale = max(simd_sum(sum), 1e-9f), flat = even / (float)total;
    for (uint i = 0; i < n; i++) {
        codes[at + i] = code[i];
        pool[at + i] = (1.0f - even) * prior[i] / scale + flat;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    return total;
}
// Where turn `i` of a list of `total` stands in it: the largest share first, turns with the same share in the engine's order.
inline uint place_of(threadgroup const float4* pool, uint total, uint i) {
    float p = ((threadgroup const float*)pool)[i];
    uint place = 0;
    uint4 at = {0, 1, 2, 3};
    for (uint k = 0; 4 * k < total; k++, at += 4) {
        float4 q = pool[k];
        uint4 before = select(uint4(0), uint4(1), (q > p || (q == p && at < i)) && at < total);
        place += before.x + before.y + before.z + before.w;
    }
    return place;
}
