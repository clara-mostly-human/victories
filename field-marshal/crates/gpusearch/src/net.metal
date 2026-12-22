// The network (as gpunet's kernels): 643 inputs, H1 and H2 hidden, OUT numbers. Weights in half floats, all
// three layers in one buffer, the biases in another. NV: the most views of a batch, a multiple of 32. ROWS: the first
// layer's inputs, with the groups of `Tables::rows` after the network's own.
#define ACT(z) ((z) / (1.0f + abs(z)))
#define W2 (ROWS * H1)
#define W3 (W2 + H1 * H2)
#define TILE 16   // views of a tile of the layers
#define TABLES constant GRules& rules [[buffer(0)]], device const uchar* walls [[buffer(1)]], device const uchar* blocked [[buffer(2)]], device const uchar* los [[buffer(3)]], device const ulong* near7 [[buffer(4)]], device const GSweep* sweeps [[buffer(5)]], device const GDir* dirs [[buffer(6)]], device const schar* reach [[buffer(7)]], device const schar* bounce [[buffer(8)]]
#define WORLD World c; c.R = &rules; c.walls = walls; c.blocked = blocked; c.los = los; c.near7 = near7; c.sweeps = sweeps; c.dirs = dirs; c.reach = reach; c.bounce = bounce; c.sums = true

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
#define SIMDS 8       // of a group, which does TILE views, 32 units at a time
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
    threadgroup float4 sums[SIMDS * TILE * 8];
    threadgroup float* rest = (threadgroup float*)sums;
    // a SIMD group a view: its hot inputs to their places, the others one after the other
    for (uint q = s; q < TILE; q += SIMDS) {
        for (uint i = m; i < HOT; i += 32) x[q * HOT + i] = 0.0h;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        uint v = row + q < rows ? seen[row + q].view : 0, n = row + q < rows ? (uint)cnt[v] : 0, c = 0;
        for (uint k0 = 0; k0 < n; k0 += 32) {
            uint k = k0 + m, i = 0, at = HOT;
            half y = 0.0h;
            if (k < n) {
                i = idx[v * CAPIN + k];
                y = (half)val[v * CAPIN + k];
                at = place[i];
                if (at < HOT) x[q * HOT + at] = y;
            }
            uint is = k < n && at >= HOT ? 1 : 0, to = c + simd_prefix_exclusive_sum(is);
            if (is != 0 && to < COLD) {
                cold[q * COLD + to] = (ushort)i;
                much[q * COLD + to] = y;
            }
            c += simd_sum(is);
        }
        if (m == 0) colds[q] = (ushort)c;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    constexpr auto d = matmul2d_descriptor(TILE, 32, HOT, false, false, false, matmul2d_descriptor::mode::multiply_accumulate);
    matmul2d<d, execution_simdgroup> op;
    tensor<threadgroup half, extents<int32_t, HOT, TILE>, tensor_inline> A(x, extents<int32_t, HOT, TILE>());
    tensor<device half, dextents<int32_t, 2>, tensor_inline> W((device half*)hot, dextents<int32_t, 2>(H1, HOT)), O(a1, dextents<int32_t, 2>(H1, NV));
    tensor<threadgroup float, extents<int32_t, 32, TILE>, tensor_inline> R(rest + s * TILE * 32, extents<int32_t, 32, TILE>());
    uint q = m % 16, v = row + q < rows ? seen[row + q].view : 0, n = colds[q];
    for (uint u = s * 32; u < H1; u += SIMDS * 32) {
        // the others, 16 units of one view a thread
        uint at = u + m / 16 * 16;
        float4x4 z;
        for (int i = 0; i < 4; i++) z[i] = float4(((device const packed_float4*)(b + at))[i]);
        if (n <= COLD) {
            for (uint k = 0; k < n; k++) {
                device const packed_half4* p = (device const packed_half4*)(w + (uint)cold[q * COLD + k] * H1 + at);
                float y = much[q * COLD + k];
                for (int i = 0; i < 4; i++) z[i] += y * float4(p[i]);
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
        for (int i = 0; i < 4; i++) sums[(s * TILE + q) * 8 + m / 16 * 4 + i] = z[i];
        simdgroup_barrier(mem_flags::mem_threadgroup);
        auto mW = W.template slice<32, HOT>(u, 0); auto mO = O.template slice<32, TILE>(u, row);
        auto c = op.template get_destination_cooperative_tensor<decltype(A), decltype(mW), float>();
        auto a = op.template get_destination_cooperative_tensor<decltype(A), decltype(mW), half>();
        c.load(R);
        op.run(A, mW, c);
        #pragma clang loop unroll(full)
        for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) a[i] = half(ACT(c[i]));
        a.store(mO);
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
}
// the same with nothing shared; a thread does as many units as 32 threads leave it (16 of 512)
#define FOURS (H1 / 128)
kernel void first_alone(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]],
                  device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], FRESH, constant uint& value [[buffer(30)]], uint2 p [[thread_position_in_grid]]) {
    if (p.y >= NEW_ROWS(fresh[PLACE])) return;
    int v = seen[p.y].view, at = p.x * 4 * FOURS;
    float4 z[FOURS];
    for (int i = 0; i < FOURS; i++) z[i] = float4(((device const packed_float4*)(b + at))[i]);
    int n = cnt[v];
    idx += v * CAPIN;
    val += v * CAPIN;
    for (int k = 0; k < n; k++) {
        device const packed_half4* row = (device const packed_half4*)(w + idx[k] * H1 + at);
        float x = val[k];
        for (int i = 0; i < FOURS; i++) z[i] += x * float4(row[i]);
    }
    for (int i = 0; i < FOURS; i++) ((device packed_half4*)(a1 + p.y * H1 + at))[i] = packed_half4(half4(ACT(z[i])));
}
// a tile of `TILE` views by 32 units: a1 x w2, bias and curve in place. (Tiles of 32 views take twice as long, and a small
// batch does not fill the GPU's cores with them; a side must be a multiple of 16)
kernel void second(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], FRESH, constant uint& value [[buffer(30)]], uint2 g [[threadgroup_position_in_grid]]) {
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 32, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a1, dextents<int32_t, 2>(H1, NV)), W(w + W2, dextents<int32_t, 2>(H2, H1)), O(a2, dextents<int32_t, 2>(H2, NV));
    auto mA = A.slice(0, g.y * TILE); auto mW = W.slice(g.x * 32, 0); auto mO = O.slice(g.x * 32, g.y * TILE);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), half>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); float z = float(c[i]) + b[H1 + g.x * 32 + at[0]]; c[i] = half(ACT(z)); }
    c.store(mO);
}
// a tile of the last layer, 24 numbers wide: a2 x w3 and the bias
kernel void third(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a2 [[buffer(28)]], device float* out [[buffer(29)]], FRESH, constant uint& value [[buffer(30)]], uint2 g [[threadgroup_position_in_grid]]) {
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 24, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a2, dextents<int32_t, 2>(H2, NV)), W(w + W3, dextents<int32_t, 2>(OUT, H2));
    tensor<device float, dextents<int32_t, 2>, tensor_inline> O(out, dextents<int32_t, 2>(OUT, NV));
    auto mA = A.slice(0, g.y * TILE); auto mW = W.slice(g.x * 24, 0); auto mO = O.slice(g.x * 24, g.y * TILE);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), float>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); c[i] += b[H1 + H2 + g.x * 24 + at[0]]; }
    c.store(mO);
}
