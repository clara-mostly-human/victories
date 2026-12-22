#define NETIN device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]]
// A list of turns with its shares, by one SIMD group: a thread for every way of moving (`turns_of`), so the slowest thread
// has nine turns to look at and not the whole list.
struct Listed {
    uint n, at;                // this thread's turns, and how many the threads before it have
    uint code[MOVE_TURNS];
    float prior[MOVE_TURNS];
    uint place[MOVE_TURNS];    // where each stands in the list, the largest share first
    uint total;                // turns of the whole list
};
// `logits`: the network's numbers for the kinds of turn; `pool`: room for the whole list's shares. As `turns` and `shares`.
inline void listed(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, device const float* logits, float even, uint m, threadgroup float* pool, thread Listed& l) {
    uint n = m < MOVES ? (uint)turns_of(c, f, o, x, aim, (int)m, l.code) : 0;
    l.n = n;
    l.at = simd_prefix_exclusive_sum(n);
    l.total = simd_sum(n);
    // turns of one kind share its number, and all turns of a kind belong to one way of moving
    int kind[MOVE_TURNS];
    for (uint i = 0; i < n; i++) kind[i] = kind_of_turn(l.code[i]);
    float top = -1e30f;
    for (uint i = 0; i < n; i++) {
        int same = 0;
        for (uint j = 0; j < n; j++) same += kind[j] == kind[i] ? 1 : 0;
        l.prior[i] = logits[kind[i]] - (same > 1 ? log((float)same) : 0.0f);
        top = max(top, l.prior[i]);
    }
    top = simd_max(top);
    float sum = 0.0f;
    for (uint i = 0; i < n; i++) {
        l.prior[i] = exp(l.prior[i] - top);
        sum += l.prior[i];
    }
    float scale = max(simd_sum(sum), 1e-9f), flat = even / (float)l.total;
    for (uint i = 0; i < n; i++) {
        l.prior[i] = (1.0f - even) * l.prior[i] / scale + flat;
        l.place[i] = 0;
        pool[l.at + i] = l.prior[i];
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if (n == 0) return;
    for (uint k = 0; k < l.total; k++) {
        float p = pool[k];
        for (uint i = 0; i < n; i++) l.place[i] += p > l.prior[i] || (p == l.prior[i] && k < l.at + i) ? 1 : 0;
    }
}
