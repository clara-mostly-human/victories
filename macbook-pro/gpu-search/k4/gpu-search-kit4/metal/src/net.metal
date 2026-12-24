// The network (gpunet's kernels, from the live bot): 643 inputs, H1 and H2 hidden, OUT numbers. Weights in half floats, all
// three layers in one buffer, the biases in another. NV: the most views of a batch, a multiple of 32. ROWS: the first
// layer's inputs, with the groups of `Tables::rows` after the network's own.
#define ACT(z) ((z) / (1.0f + abs(z)))
#define W2 (ROWS * H1)
#define W3 (W2 + H1 * H2)
#define TABLES constant GRules& rules [[buffer(0)]], device const uchar* walls [[buffer(1)]], device const uchar* blocked [[buffer(2)]], device const uchar* los [[buffer(3)]], device const ulong* near7 [[buffer(4)]], device const GSweep* sweeps [[buffer(5)]], device const GDir* dirs [[buffer(6)]], device const schar* reach [[buffer(7)]], device const schar* bounce [[buffer(8)]]
#define WORLD World c; c.R = &rules; c.walls = walls; c.blocked = blocked; c.los = los; c.near7 = near7; c.sweeps = sweeps; c.dirs = dirs; c.reach = reach; c.bounce = bounce; c.sums = true

// first layer: only the inputs that are not zero; its result for all views in half floats
kernel void first(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]],
                  device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], uint2 p [[thread_position_in_grid]]) {
    int v = p.y, at = p.x * 4;
    float4 z = float4(*(device const packed_float4*)(b + at));
    int n = cnt[v];
    for (int k = 0; k < n; k++) z += val[v * CAPIN + k] * float4(*(device const packed_half4*)(w + idx[v * CAPIN + k] * H1 + at));
    *(device packed_half4*)(a1 + v * H1 + at) = packed_half4(half4(ACT(z)));
}
// a tile of V views by 32 units: a1 x w2, bias and curve in place. Tiles of fewer views are done sooner while there are cores
// left over, so small batches take those
template <int V> void second_of(device half* w, device const float* b, device half* a1, device half* a2, uint2 g) {
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(V, 32, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a1, dextents<int32_t, 2>(H1, NV)), W(w + W2, dextents<int32_t, 2>(H2, H1)), O(a2, dextents<int32_t, 2>(H2, NV));
    auto mA = A.slice(0, g.y * V); auto mW = W.slice(g.x * 32, 0); auto mO = O.slice(g.x * 32, g.y * V);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), half>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); float z = float(c[i]) + b[H1 + g.x * 32 + at[0]]; c[i] = half(ACT(z)); }
    c.store(mO);
}
template <int V> void third_of(device half* w, device const float* b, device half* a2, device float* out, uint2 g) {
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(V, 24, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a2, dextents<int32_t, 2>(H2, NV)), W(w + W3, dextents<int32_t, 2>(OUT, H2));
    tensor<device float, dextents<int32_t, 2>, tensor_inline> O(out, dextents<int32_t, 2>(OUT, NV));
    auto mA = A.slice(0, g.y * V); auto mW = W.slice(g.x * 24, 0); auto mO = O.slice(g.x * 24, g.y * V);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), float>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); c[i] += b[H1 + H2 + g.x * 24 + at[0]]; }
    c.store(mO);
}
#define LAYERS(two, three, V) \
    kernel void two(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], uint2 g [[threadgroup_position_in_grid]]) { second_of<V>(w, b, a1, a2, g); } \
    kernel void three(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a2 [[buffer(28)]], device float* out [[buffer(29)]], uint2 g [[threadgroup_position_in_grid]]) { third_of<V>(w, b, a2, out, g); }
LAYERS(second, third, 32)
LAYERS(second16, third16, 16)
// (no `third8`: a tile of 8 views by 24 outputs has no side that is a multiple of 16, which the matrix unit wants)
kernel void second8(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], uint2 g [[threadgroup_position_in_grid]]) { second_of<8>(w, b, a1, a2, g); }
