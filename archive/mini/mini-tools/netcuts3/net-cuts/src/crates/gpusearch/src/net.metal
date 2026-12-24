// The network (as gpunet's kernels): 643 inputs, H1 and H2 hidden, OUT numbers. Weights in half floats, all
// three layers in one buffer, the biases in another. NV: the most views of a batch, a multiple of 32. ROWS: the first
// layer's inputs, with the groups of `Tables::rows` after the network's own.
#define ACT(z) ((z) / (1.0f + abs(z)))
#define W2 (ROWS * H1)
#define W3 (W2 + H1 * H2)
#define TILE 16   // views of a tile of the layers
#define TABLES constant GRules& rules [[buffer(0)]], device const uchar* walls [[buffer(1)]], device const uint* free [[buffer(2)]], device const uchar* los [[buffer(3)]], device const ulong* near7 [[buffer(4)]], device const GSweep* sweeps [[buffer(5)]], device const GDir* dirs [[buffer(6)]], device const schar* reach [[buffer(7)]], device const schar* bounce [[buffer(8)]]
#define WORLD World c; c.R = &rules; c.walls = walls; c.free = free; c.los = los; c.near7 = near7; c.sweeps = sweeps; c.dirs = dirs; c.reach = reach; c.bounce = bounce; c.sums = true

// What the network said before. A search asks it about a third to half of its boards more than once: positions that differ in what
// the network is not told. So `KNOWN` boards keep a place by the name of their inputs, with the network's numbers; a board that
// has one skips the network, and one that has none takes the place of whichever was there. Only the ones that are new have a row
// in the layers between; the numbers of all of them end up in `out`, the known ones' in its last rows.
struct GFresh {     // of a batch
    uint now;       // its number, 0: nothing is looked up or kept, every view has the row of its own number
    uint n, had;    // views that are new, views that are known
    uint spare;
};
struct GSeen {      // of a view
    uint a, b;      // the name of its inputs
    uint row;       // where in `out` its numbers are
    uint view;      // (of a row) the view that has it
};
struct GKnown {     // a board: its name, the batch that wrote it last, the network's score; its other numbers are in `kept`
    uint a, b, now;
    float v;
};
#define FRESH device GFresh* fresh [[buffer(12)]], device GSeen* seen [[buffer(13)]]
#define NEW_ROWS(f) ((f).now != 0 ? (f).n : 2 * (value >> 16))
#define PLACE ((value & 0xffff) / (NV / 2))

// First layer: only the inputs that are not zero. The views of a batch have most of theirs in common, and a view by itself reads
// two bytes of weights for each product, more than the caches of a core can bring. So the HOT inputs that most views have (the
// core picks them now and then, `Metal::pick`) go through one matrix product, in which TILE views share each weight that is
// read, and only the others are added view by view. `hot`: the weights of those inputs one after the other, and then for each
// input its place among them, HOT or more for the others.
#define COLD 48       // so many inputs of a view that are not hot have room in the group's memory
kernel void first(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]], device const half* hot [[buffer(20)]],
                  device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], FRESH, constant uint& value [[buffer(30)]],
                  uint g [[threadgroup_position_in_grid]], uint s [[simdgroup_index_in_threadgroup]], uint m [[thread_index_in_simdgroup]]) {
    uint rows = NEW_ROWS(fresh[PLACE]), row = g * TILE;
    if (row >= rows) return;
    using namespace mpp; using namespace mpp::tensor_ops;
    device const ushort* place = (device const ushort*)(hot + HOT * H1);
    threadgroup half x[TILE * HOT];
    threadgroup ushort cold[TILE * COLD], colds[TILE];
    threadgroup half much[TILE * COLD];
    threadgroup vec<SUM, 4> sums[SIMDS * TILE * 8];
    threadgroup SUM* rest = (threadgroup SUM*)sums;
    // a SIMD group a view: its hot inputs to their places, the others one after the other
    for (uint q = s; q < TILE; q += SIMDS) {
        for (uint i = m; i < HOT; i += 32) x[q * HOT + i] = 0.0h;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        uint v = row + q < rows ? seen[row + q].view : 0, n = row + q < rows ? (uint)cnt[v] : 0, c = 0;
        for (uint k0 = 0; k0 < n; k0 += 96) {
            // (all that has to be read is asked for before any of it is needed)
            ushort i[3], at[3];
            half y[3];
            for (uint j = 0; j < 3; j++) {
                uint k = min(k0 + 32 * j + m, (uint)CAPIN - 1);
                i[j] = idx[v * CAPIN + k];
                y[j] = (half)val[v * CAPIN + k];
            }
            for (uint j = 0; j < 3; j++) at[j] = k0 + 32 * j + m < n ? place[i[j]] : (ushort)HOT;
            for (uint j = 0; j < 3; j++) {
                if (at[j] < HOT) x[q * HOT + at[j]] = y[j];
                uint is = k0 + 32 * j + m < n && at[j] >= HOT ? 1 : 0, to = c + simd_prefix_exclusive_sum(is);
                if (is != 0 && to < COLD) {
                    cold[q * COLD + to] = i[j];
                    much[q * COLD + to] = y[j];
                }
                c += simd_sum(is);
            }
        }
        if (m == 0) colds[q] = (ushort)c;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    constexpr auto d = matmul2d_descriptor(TILE, 32, HOT, false, false, false, matmul2d_descriptor::mode::multiply_accumulate);
    matmul2d<d, execution_simdgroup> op;
    tensor<threadgroup half, extents<int32_t, HOT, TILE>, tensor_inline> A(x, extents<int32_t, HOT, TILE>());
    tensor<device half, dextents<int32_t, 2>, tensor_inline> W((device half*)hot, dextents<int32_t, 2>(H1, HOT)), O(a1, dextents<int32_t, 2>(H1, NV));
    tensor<threadgroup SUM, extents<int32_t, 32, TILE>, tensor_inline> R(rest + s * TILE * 32, extents<int32_t, 32, TILE>());
    uint q = m % 16, v = row + q < rows ? seen[row + q].view : 0, n = colds[q];
    for (uint u = s * 32; u < H1; u += SIMDS * 32) {
        // the others, 16 units of one view a thread
        uint at = u + m / 16 * 16;
        float4x4 z;
        for (int i = 0; i < 4; i++) z[i] = float4(((device const packed_float4*)(b + at))[i]);
        if (n <= COLD) {
            // (four at a time: the reads of all four are on their way before the first is needed)
            for (uint k = 0; k < n; k += 4) {
                half4x4 r[4];
                float y[4];
                #pragma clang loop unroll(full)
                for (uint j = 0; j < 4; j++) {
                    bool is = k + j < n;
                    y[j] = is ? (float)much[q * COLD + k + j] : 0.0f;
                    device const packed_half4* p = (device const packed_half4*)(w + (is ? (uint)cold[q * COLD + k + j] : 0u) * H1 + at);
                    for (int i = 0; i < 4; i++) r[j][i] = half4(p[i]);
                }
                #pragma clang loop unroll(full)
                for (uint j = 0; j < 4; j++)
                    for (int i = 0; i < 4; i++) z[i] += y[j] * float4(r[j][i]);
            }
        } else {
            for (uint k = 0; k < (uint)cnt[v]; k++) {
                uint j = idx[v * CAPIN + k];
                if (place[j] < HOT) continue;
                device const packed_half4* p = (device const packed_half4*)(w + j * H1 + at);
                float y = val[v * CAPIN + k];
                for (int i = 0; i < 4; i++) z[i] += y * float4(p[i]);
            }
        }
        for (int i = 0; i < 4; i++) sums[(s * TILE + q) * 8 + m / 16 * 4 + i] = vec<SUM, 4>(z[i]);
        simdgroup_barrier(mem_flags::mem_threadgroup);
        auto mW = W.template slice<32, HOT>(u, 0); auto mO = O.template slice<32, TILE>(u, row);
        auto c = op.template get_destination_cooperative_tensor<decltype(A), decltype(mW), float>();
        auto a = op.template get_destination_cooperative_tensor<decltype(A), decltype(mW), half>();
#if SUM_IS_HALF
        a.load(R);
        #pragma clang loop unroll(full)
        for (uint16_t i = 0; i < c.get_capacity(); i++) c[i] = float(a[i]);
#else
        c.load(R);
#endif
        op.run(A, mW, c);
        #pragma clang loop unroll(full)
        for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) a[i] = half(ACT(c[i]));
        a.store(mO);
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
}
// the same with nothing shared; a thread does as many units as 32 threads leave it (16 of 512)
#define FOURS (H1 / 128)
#define UNROLLED _Pragma("clang loop unroll(full)")
kernel void first_alone(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]],
                  device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], FRESH, constant uint& value [[buffer(30)]], uint2 p [[thread_position_in_grid]]) {
    if (p.y >= NEW_ROWS(fresh[PLACE])) return;
    int v = seen[p.y].view, at = p.x * 4 * FOURS;
    float4 z[FOURS];
    for (int i = 0; i < FOURS; i++) z[i] = float4(((device const packed_float4*)(b + at))[i]);
    int n = cnt[v];
    idx += v * CAPIN;
    val += v * CAPIN;
#if AT_ONCE > 1
    // AT_ONCE rows of weights at a time, and the next ones' numbers with them: a thread waits once for all of them
    ushort is[AT_ONCE];
    float xs[AT_ONCE];
    UNROLLED
    for (int j = 0; j < AT_ONCE; j++) { is[j] = idx[j]; xs[j] = val[j]; }
    for (int k = 0; k < n; k += AT_ONCE) {
        half4 row[AT_ONCE][FOURS];
        UNROLLED
        for (int j = 0; j < AT_ONCE; j++) {
            device const packed_half4* from = (device const packed_half4*)(w + (k + j < n ? (uint)is[j] : 0u) * H1 + at);
            UNROLLED
            for (int i = 0; i < FOURS; i++) row[j][i] = half4(from[i]);
        }
        ushort is2[AT_ONCE];
        float xs2[AT_ONCE];
        int next = min(k + AT_ONCE, CAPIN - AT_ONCE);
        UNROLLED
        for (int j = 0; j < AT_ONCE; j++) { is2[j] = idx[next + j]; xs2[j] = val[next + j]; }
        UNROLLED
        for (int j = 0; j < AT_ONCE; j++) {
            float x = k + j < n ? xs[j] : 0.0f;
            UNROLLED
            for (int i = 0; i < FOURS; i++) z[i] += x * float4(row[j][i]);
        }
        UNROLLED
        for (int j = 0; j < AT_ONCE; j++) { is[j] = is2[j]; xs[j] = xs2[j]; }
    }
#else
    for (int k = 0; k < n; k++) {
        device const packed_half4* row = (device const packed_half4*)(w + idx[k] * H1 + at);
        float x = val[k];
        for (int i = 0; i < FOURS; i++) z[i] += x * float4(row[i]);
    }
#endif
    for (int i = 0; i < FOURS; i++) ((device packed_half4*)(a1 + p.y * H1 + at))[i] = packed_half4(half4(ACT(z[i])));
}
// Part `part` of the sums of a tile: TILE views by WIDE units, over the SOME units before that are its share.
template <int SOME, int WIDE> void sum_part(device half* a, device half* w, uint before, uint after, uint part, uint2 g, threadgroup float* to) {
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, WIDE, SOME, false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a, dextents<int32_t, 2>(before, NV)), W(w, dextents<int32_t, 2>(after, before));
    tensor<threadgroup float, extents<int32_t, WIDE, TILE>, tensor_inline> T(to, extents<int32_t, WIDE, TILE>());
    auto mA = A.template slice<SOME, TILE>(part * SOME, g.y * TILE); auto mW = W.template slice<WIDE, SOME>(g.x * WIDE, part * SOME);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), float>();
    op.run(mA, mW, c);
    c.store(T);
}
// A tile of `TILE` views by 32 units: a1 x w2, bias and curve in place. (Tiles of 32 views take twice as long, and a small
// batch does not fill the GPU's cores with them; a side must be a multiple of 16.) A group does TWO_R x TWO_C tiles, one a SIMD
// group: those next to each other read the same weights or the same views at about the same time.
#if FIXED
#define INNER(n) n
#define PIECE(t, a, b, x, y) t.template slice<a, b>(x, y)
#else
#define INNER(n) static_cast<int>(dynamic_extent)
#define PIECE(t, a, b, x, y) t.slice(x, y)
#endif
kernel void second(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], FRESH, constant uint& value [[buffer(30)]], uint2 p [[threadgroup_position_in_grid]], uint s [[simdgroup_index_in_threadgroup]], uint m [[thread_index_in_simdgroup]]) {
    uint part = s % TWO_K, t = s / TWO_K;
    uint2 g = {p.x * TWO_C + t % TWO_C, p.y * TWO_R + t / TWO_C};
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
#if TWO_K > 1
    // each SIMD group of a tile adds up a part of the units before, and then all of them put the parts together
    threadgroup float some[TWO_R * TWO_C * TWO_K * TILE * 32];
    sum_part<H1 / TWO_K, 32>(a1, w + W2, H1, H2, part, g, some + s * TILE * 32);
    threadgroup_barrier(mem_flags::mem_threadgroup);
    for (uint e = part * 32 + m; e < TILE * 32; e += TWO_K * 32) {
        float z = b[H1 + g.x * 32 + e % 32];
        for (uint k = 0; k < TWO_K; k++) z += some[(t * TWO_K + k) * TILE * 32 + e];
        a2[(g.y * TILE + e / 32) * H2 + g.x * 32 + e % 32] = half(ACT(z));
    }
#else
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 32, INNER(H1), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a1, dextents<int32_t, 2>(H1, NV)), W(w + W2, dextents<int32_t, 2>(H2, H1)), O(a2, dextents<int32_t, 2>(H2, NV));
    auto mA = PIECE(A, H1, TILE, 0, g.y * TILE); auto mW = PIECE(W, 32, H1, g.x * 32, 0); auto mO = PIECE(O, 32, TILE, g.x * 32, g.y * TILE);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), half>();
    op.run(mA, mW, c);
    #pragma clang loop unroll(full)
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); float z = float(c[i]) + b[H1 + g.x * 32 + at[0]]; c[i] = half(ACT(z)); }
    c.store(mO);
#endif
}
// tiles of the last layer, 24 numbers wide: a2 x w3 and the bias; THREE_R x 3 a group, one a SIMD group
kernel void third(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a2 [[buffer(28)]], device float* out [[buffer(29)]], FRESH, constant uint& value [[buffer(30)]], uint p [[threadgroup_position_in_grid]], uint s [[simdgroup_index_in_threadgroup]], uint m [[thread_index_in_simdgroup]]) {
    uint part = s % THREE_K, t = s / THREE_K;
    uint2 g = {t % 3, p * THREE_R + t / 3};
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
#if THREE_K > 1
    threadgroup float some[THREE_R * 3 * THREE_K * TILE * 24];
    sum_part<H2 / THREE_K, 24>(a2, w + W3, H2, OUT, part, g, some + s * TILE * 24);
    threadgroup_barrier(mem_flags::mem_threadgroup);
    for (uint e = part * 32 + m; e < TILE * 24; e += THREE_K * 32) {
        float z = b[H1 + H2 + g.x * 24 + e % 24];
        for (uint k = 0; k < THREE_K; k++) z += some[(t * THREE_K + k) * TILE * 24 + e];
        out[(g.y * TILE + e / 24) * OUT + g.x * 24 + e % 24] = z;
    }
#else
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 24, INNER(H2), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a2, dextents<int32_t, 2>(H2, NV)), W(w + W3, dextents<int32_t, 2>(OUT, H2));
    tensor<device float, dextents<int32_t, 2>, tensor_inline> O(out, dextents<int32_t, 2>(OUT, NV));
    auto mA = PIECE(A, H2, TILE, 0, g.y * TILE); auto mW = PIECE(W, 24, H2, g.x * 24, 0); auto mO = PIECE(O, 24, TILE, g.x * 24, g.y * TILE);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), float>();
    op.run(mA, mW, c);
    #pragma clang loop unroll(full)
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); c[i] += b[H1 + H2 + g.x * 24 + at[0]]; }
    c.store(mO);
#endif
}
// Layers 2 and 3 for a small batch. The sum over the units before goes one matrix block after the other, so a tile takes as long
// alone as among a hundred. Here FEW_K SIMD groups of a group share that sum of one tile, and put the parts together.
// (a side of a block must be a multiple of 16)
#define FEW_K (H1 >= 128 ? 8 : H1 / 16)
#define FEW_L (H2 >= 128 ? 8 : H2 / 16)
kernel void second_few(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], FRESH, constant uint& value [[buffer(30)]], uint2 g [[threadgroup_position_in_grid]], uint s [[simdgroup_index_in_threadgroup]], uint m [[thread_index_in_simdgroup]]) {
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
    threadgroup float some[FEW_K * TILE * 32];
    sum_part<H1 / FEW_K, 32>(a1, w + W2, H1, H2, s, g, some + s * TILE * 32);
    threadgroup_barrier(mem_flags::mem_threadgroup);
    for (uint e = s * 32 + m; e < TILE * 32; e += FEW_K * 32) {
        float z = b[H1 + g.x * 32 + e % 32];
        for (uint k = 0; k < FEW_K; k++) z += some[k * TILE * 32 + e];
        a2[(g.y * TILE + e / 32) * H2 + g.x * 32 + e % 32] = half(ACT(z));
    }
}
kernel void third_few(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a2 [[buffer(28)]], device float* out [[buffer(29)]], FRESH, constant uint& value [[buffer(30)]], uint2 g [[threadgroup_position_in_grid]], uint s [[simdgroup_index_in_threadgroup]], uint m [[thread_index_in_simdgroup]]) {
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
    threadgroup float some[FEW_L * TILE * 24];
    sum_part<H2 / FEW_L, 24>(a2, w + W3, H2, OUT, s, g, some + s * TILE * 24);
    threadgroup_barrier(mem_flags::mem_threadgroup);
    for (uint e = s * 32 + m; e < TILE * 24; e += FEW_L * 32) {
        float z = b[H1 + H2 + g.x * 24 + e % 24];
        for (uint k = 0; k < FEW_L; k++) z += some[k * TILE * 24 + e];
        out[(g.y * TILE + e / 24) * OUT + g.x * 24 + e % 24] = z;
    }
}
