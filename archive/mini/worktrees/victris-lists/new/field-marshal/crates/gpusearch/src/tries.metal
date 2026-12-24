// Other ways to do the first and the second layer (`net.metal`) and the lists (`flow.metal`), for timing: same inputs, same
// places, same numbers.

// first layer, U units a thread instead of 4: a thread reads each input's row number and value once for all of them
#define FIRST(NAME, FOURS) \
kernel void NAME(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]], \
                 device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], uint2 p [[thread_position_in_grid]]) { \
    int v = p.y, at = p.x * 4 * FOURS; \
    float4 z[FOURS]; \
    for (int i = 0; i < FOURS; i++) z[i] = float4(((device const packed_float4*)(b + at))[i]); \
    int n = cnt[v]; \
    device const ushort* row = idx + v * CAPIN; \
    device const float* x = val + v * CAPIN; \
    for (int k = 0; k < n; k++) { \
        device const packed_half4* r = (device const packed_half4*)(w + row[k] * H1 + at); \
        float y = x[k]; \
        for (int i = 0; i < FOURS; i++) z[i] += y * float4(r[i]); \
    } \
    for (int i = 0; i < FOURS; i++) ((device packed_half4*)(a1 + v * H1 + at))[i] = packed_half4(half4(ACT(z[i]))); \
}
FIRST(first8, 2)
FIRST(first16, 4)
// the same, two inputs a round
kernel void first16b(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]],
                     device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], uint2 p [[thread_position_in_grid]]) {
    int v = p.y, at = p.x * 16;
    float4 z[4];
    for (int i = 0; i < 4; i++) z[i] = float4(((device const packed_float4*)(b + at))[i]);
    int n = cnt[v], k = 0;
    device const ushort* row = idx + v * CAPIN;
    device const float* x = val + v * CAPIN;
    for (; k + 1 < n; k += 2) {
        device const packed_half4 *r = (device const packed_half4*)(w + row[k] * H1 + at), *s = (device const packed_half4*)(w + row[k + 1] * H1 + at);
        float y = x[k], u = x[k + 1];
        for (int i = 0; i < 4; i++) z[i] += y * float4(r[i]) + u * float4(s[i]);
    }
    if (k < n) for (int i = 0; i < 4; i++) z[i] += x[k] * float4(((device const packed_half4*)(w + row[k] * H1 + at))[i]);
    for (int i = 0; i < 4; i++) ((device packed_half4*)(a1 + v * H1 + at))[i] = packed_half4(half4(ACT(z[i])));
}

// second layer, a tile of ROWS_ views by COLS_ units whose size the compiler knows, with GROUPS_ SIMD groups on it
#define SECOND(NAME, ROWS_, COLS_, K_, RELAXED_, SCOPE_) \
kernel void NAME(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], uint2 g [[threadgroup_position_in_grid]]) { \
    using namespace mpp; using namespace mpp::tensor_ops; \
    constexpr auto d = matmul2d_descriptor(ROWS_, COLS_, K_, false, false, RELAXED_); \
    matmul2d<d, SCOPE_> op; \
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a1, dextents<int32_t, 2>(H1, NV)), W(w + W2, dextents<int32_t, 2>(H2, H1)), O(a2, dextents<int32_t, 2>(H2, NV)); \
    auto mA = A.slice<H1, ROWS_>(0, g.y * ROWS_); auto mW = W.slice<COLS_, H1>(g.x * COLS_, 0); auto mO = O.slice<COLS_, ROWS_>(g.x * COLS_, g.y * ROWS_); \
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), half>(); \
    op.run(mA, mW, c); \
    _Pragma("clang loop unroll(full)") \
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); float z = float(c[i]) + b[H1 + g.x * COLS_ + at[0]]; c[i] = half(ACT(z)); } \
    c.store(mO); \
}
#define ANY static_cast<int>(dynamic_extent)
SECOND(second_fixed, 16, 32, ANY, false, execution_simdgroup)
SECOND(second_fixed_k, 16, 32, H1, false, execution_simdgroup)
SECOND(second_relaxed, 16, 32, ANY, true, execution_simdgroup)
SECOND(second_32, 32, 32, ANY, false, execution_simdgroup)
SECOND(second_16x64, 16, 64, ANY, false, execution_simdgroup)
SECOND(second_4groups, 64, 32, ANY, false, execution_simdgroups<4>)

// the step that makes the lists, stopped early, to see what its parts take
inline void listed_a(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, device const float* logits, float even, uint m, threadgroup float* pool, thread Listed& l) {
    uint n = m < MOVES ? (uint)turns_of(c, f, o, x, aim, (int)m, l.code) : 0;
    l.n = n;
    l.at = simd_prefix_exclusive_sum(n);
    l.total = simd_sum(n);
    for (uint i = 0; i < n; i++) { l.prior[i] = 0.01f; l.place[i] = l.at + i; }
    return;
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

inline void listed_b(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, device const float* logits, float even, uint m, threadgroup float* pool, thread Listed& l) {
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
    for (uint i = 0; i < n; i++) l.place[i] = l.at + i;
    return;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if (n == 0) return;
    for (uint k = 0; k < l.total; k++) {
        float p = pool[k];
        for (uint i = 0; i < n; i++) l.place[i] += p > l.prior[i] || (p == l.prior[i] && k < l.at + i) ? 1 : 0;
    }
}

kernel void learn_turns(TABLES, constant GAims& aim [[buffer(9)]], constant GCfg& cfg [[buffer(10)]], device uint* n_acts [[buffer(11)]], ASKS, device const GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device GGot* got [[buffer(19)]],
                    device const float* out [[buffer(29)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v / 2 >= value >> 16) return;
    threadgroup float pool[TURNS_MAX];
    WORLD;
    uint at = (value & 0xffff) + v / 2, id = asks[at].id, x = v & 1;
    device GGot& g = got[at];
    if (x == 0 && m == 31) g.v = tanh((out[v * OUT] - out[(v + 1) * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    Listed l;
    listed_a(c, f, o, (int)x, aim, out + v * OUT + 1, cfg.even, m, pool, l);
    uint part = (value & 0xffff) / (NV / 2);
    uint from = simd_broadcast_first(m == 0 ? aadd(n_acts + part, (l.total + LIST_STEP - 1) / LIST_STEP * LIST_STEP) : 0u);
    if (m == 0) {
        g.acts[x] = from;
        g.len[x] = l.total;
    }
    if (from + TURNS_MAX > (part + 1) * PART_LEN(cfg.max_acts)) return;
    for (uint i = 0; i < l.n; i++) new_act(acts[from + l.place[i]], l.code[i], l.prior[i]);
}
kernel void learn_shares(TABLES, constant GAims& aim [[buffer(9)]], constant GCfg& cfg [[buffer(10)]], device uint* n_acts [[buffer(11)]], ASKS, device const GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device GGot* got [[buffer(19)]],
                    device const float* out [[buffer(29)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v / 2 >= value >> 16) return;
    threadgroup float pool[TURNS_MAX];
    WORLD;
    uint at = (value & 0xffff) + v / 2, id = asks[at].id, x = v & 1;
    device GGot& g = got[at];
    if (x == 0 && m == 31) g.v = tanh((out[v * OUT] - out[(v + 1) * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    Listed l;
    listed_b(c, f, o, (int)x, aim, out + v * OUT + 1, cfg.even, m, pool, l);
    uint part = (value & 0xffff) / (NV / 2);
    uint from = simd_broadcast_first(m == 0 ? aadd(n_acts + part, (l.total + LIST_STEP - 1) / LIST_STEP * LIST_STEP) : 0u);
    if (m == 0) {
        g.acts[x] = from;
        g.len[x] = l.total;
    }
    if (from + TURNS_MAX > (part + 1) * PART_LEN(cfg.max_acts)) return;
    for (uint i = 0; i < l.n; i++) new_act(acts[from + l.place[i]], l.code[i], l.prior[i]);
}

// first layer, 32 units a thread
FIRST(first32, 8)

// lists: once the shares are known, every thread takes every 32nd turn of the list, so the work is spread evenly
inline void listed_even(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, device const float* logits, float even, uint m, threadgroup float* pool, threadgroup uint* codes, thread Listed& l) {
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
        pool[l.at + i] = l.prior[i];
        codes[l.at + i] = l.code[i];
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
}
// where turn `i` of the list stands in it, the largest share first (turns with the same share stay in the engine's order)
inline uint place_of(threadgroup const float4* pool, uint total, uint i) {
    float p = ((threadgroup const float*)pool)[i];
    uint place = 0;
    uint4 at = uint4(0, 1, 2, 3);
    for (uint k = 0; 4 * k < total; k++, at += 4) {
        float4 q = pool[k];
        place += popcount((uint)dot(float4((q > p || (q == p && at < i)) && at < total), float4(1, 2, 4, 8)));
    }
    return place;
}
kernel void learn_even(TABLES, constant GAims& aim [[buffer(9)]], constant GCfg& cfg [[buffer(10)]], device uint* n_acts [[buffer(11)]], ASKS, device const GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device GGot* got [[buffer(19)]],
                    device const float* out [[buffer(29)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v / 2 >= value >> 16) return;
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup uint codes[TURNS_MAX];
    WORLD;
    uint at = (value & 0xffff) + v / 2, id = asks[at].id, x = v & 1;
    device GGot& g = got[at];
    if (x == 0 && m == 31) g.v = tanh((out[v * OUT] - out[(v + 1) * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    Listed l;
    listed_even(c, f, o, (int)x, aim, out + v * OUT + 1, cfg.even, m, (threadgroup float*)pool, codes, l);
    uint part = (value & 0xffff) / (NV / 2);
    uint from = simd_broadcast_first(m == 0 ? aadd(n_acts + part, (l.total + LIST_STEP - 1) / LIST_STEP * LIST_STEP) : 0u);
    if (m == 0) {
        g.acts[x] = from;
        g.len[x] = l.total;
    }
    if (from + TURNS_MAX > (part + 1) * PART_LEN(cfg.max_acts)) return;
    for (uint i = m; i < l.total; i += 32) new_act(acts[from + place_of(pool, l.total, i)], codes[i], ((threadgroup const float*)pool)[i]);
}
// the same, one share at a time
inline uint place_of1(threadgroup const float4* pool, uint total, uint i) {
    threadgroup const float* all = (threadgroup const float*)pool;
    float p = all[i];
    uint place = 0;
    for (uint k = 0; k < total; k++) place += all[k] > p || (all[k] == p && k < i) ? 1 : 0;
    return place;
}
kernel void learn_even1(TABLES, constant GAims& aim [[buffer(9)]], constant GCfg& cfg [[buffer(10)]], device uint* n_acts [[buffer(11)]], ASKS, device const GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device GGot* got [[buffer(19)]],
                    device const float* out [[buffer(29)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v / 2 >= value >> 16) return;
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup uint codes[TURNS_MAX];
    WORLD;
    uint at = (value & 0xffff) + v / 2, id = asks[at].id, x = v & 1;
    device GGot& g = got[at];
    if (x == 0 && m == 31) g.v = tanh((out[v * OUT] - out[(v + 1) * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    Listed l;
    listed_even(c, f, o, (int)x, aim, out + v * OUT + 1, cfg.even, m, (threadgroup float*)pool, codes, l);
    uint part = (value & 0xffff) / (NV / 2);
    uint from = simd_broadcast_first(m == 0 ? aadd(n_acts + part, (l.total + LIST_STEP - 1) / LIST_STEP * LIST_STEP) : 0u);
    if (m == 0) {
        g.acts[x] = from;
        g.len[x] = l.total;
    }
    if (from + TURNS_MAX > (part + 1) * PART_LEN(cfg.max_acts)) return;
    for (uint i = m; i < l.total; i += 32) new_act(acts[from + place_of1(pool, l.total, i)], codes[i], ((threadgroup const float*)pool)[i]);
}
