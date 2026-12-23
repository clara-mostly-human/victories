// The network (as gpunet's kernels): 663 inputs, H1 and H2 hidden, OUT numbers. Weights in half floats, all
// three layers in one buffer, the biases in another, network after network (`WEIGHTS`, `BIASES` each). NV: the most views of a batch, a multiple of 32. ROWS: the first
// layer's inputs, with the groups of `Tables::rows` after the network's own.
#define ACT(z) ((z) / (1.0f + abs(z)))
#define W2 (ROWS * H1)
#define W3 (W2 + H1 * H2)
#define WEIGHTS (W3 + H2 * OUT)
#define BIASES (H1 + H2 + OUT)
#define TABLES constant GRules& rules [[buffer(0)]], device const uchar* walls [[buffer(1)]], device const uint* free [[buffer(2)]], device const uchar* los [[buffer(3)]], device const ulong* near7 [[buffer(4)]], device const GSweep* sweeps [[buffer(5)]], device const GDir* dirs [[buffer(6)]], device const schar* reach [[buffer(7)]], device const schar* bounce [[buffer(8)]]
#define WORLD World c; c.R = &rules; c.walls = walls; c.free = free; c.los = los; c.near7 = near7; c.sweeps = sweeps; c.dirs = dirs; c.reach = reach; c.bounce = bounce; c.sums = true

// Many boards are asked about more than once: positions that differ in what the network is not told, and the same positions in the
// trees of a game's two sides. So the numbers of the last boards are kept, each found by the name of its inputs (`f_read`), and only
// the ones that are new have a row in the layers between.
struct GFresh {     // of a batch
    uint now;       // its number, never 0
    uint had;       // views that are known
    uint n[NETS];   // views that are new, by network
    uint from[NETS];// and where their rows begin (`FAsk::from`)
};
struct GSeen {      // of a view
    uint a, b;      // the name of its inputs
    uint row;
    uint view;      // (of a row) the view that has it
};
#define FRESH device GFresh* fresh [[buffer(12)]], device GSeen* seen [[buffer(13)]]
#define PLACE 0
// The new rows of a batch in groups of 1 << `bits`, no group with rows of two networks: the network that group `g` is for, and its first row.
inline bool rows_of(device const GFresh& f, uint g, uint bits, thread uint& net, thread uint& row) {
    for (net = 0; net < NETS; net++) {
        uint has = (f.n[net] + (1u << bits) - 1) >> bits;
        if (g < has) {
            row = f.from[net] + (g << bits);
            return true;
        }
        g -= has;
    }
    return false;
}

// first layer: only the inputs that are not zero; its result for all views in half floats. A thread does as many units as 32
// threads leave it (16 of 512) and reads each input's number and value once for all of them.
#define FOURS (H1 / 128)
kernel void first(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]],
                  device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], FRESH, uint2 p [[thread_position_in_grid]]) {
    uint net, r;
    if (!rows_of(fresh[PLACE], p.y >> 2, 2, net, r)) return;
    r += p.y & 3;
    if (r >= fresh[PLACE].from[net] + fresh[PLACE].n[net]) return;
    w += net * WEIGHTS;
    b += net * BIASES;
    int v = seen[r].view, at = p.x * 4 * FOURS;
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
    for (int i = 0; i < FOURS; i++) ((device packed_half4*)(a1 + r * H1 + at))[i] = packed_half4(half4(ACT(z[i])));
}
// a tile of `TILE` views by 32 units: a1 x w2, bias and curve in place. (Tiles of 32 views take twice as long, and a small
// batch does not fill the GPU's cores with them; a side must be a multiple of 16)
#define TILE 16  /* (4 bits, for `rows_of`) */
kernel void second(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], FRESH, uint2 g [[threadgroup_position_in_grid]]) {
    uint net, r;
    if (!rows_of(fresh[PLACE], g.y, 4, net, r)) return;
    w += net * WEIGHTS;
    b += net * BIASES;
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 32, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a1, dextents<int32_t, 2>(H1, NV)), W(w + W2, dextents<int32_t, 2>(H2, H1)), O(a2, dextents<int32_t, 2>(H2, NV));
    auto mA = A.slice(0, r); auto mW = W.slice(g.x * 32, 0); auto mO = O.slice(g.x * 32, r);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), half>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); float z = float(c[i]) + b[H1 + g.x * 32 + at[0]]; c[i] = half(ACT(z)); }
    c.store(mO);
}
// a tile of the last layer, 24 numbers wide: a2 x w3 and the bias
kernel void third(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a2 [[buffer(28)]], device float* out [[buffer(29)]], FRESH, uint2 g [[threadgroup_position_in_grid]]) {
    uint net, r;
    if (!rows_of(fresh[PLACE], g.y, 4, net, r)) return;
    w += net * WEIGHTS;
    b += net * BIASES;
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 24, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a2, dextents<int32_t, 2>(H2, NV)), W(w + W3, dextents<int32_t, 2>(OUT, H2));
    tensor<device float, dextents<int32_t, 2>, tensor_inline> O(out, dextents<int32_t, 2>(OUT, NV));
    auto mA = A.slice(0, r); auto mW = W.slice(g.x * 24, 0); auto mO = O.slice(g.x * 24, r);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), float>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); c[i] += b[H1 + H2 + g.x * 24 + at[0]]; }
    c.store(mO);
}
