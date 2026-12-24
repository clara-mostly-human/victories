// Other ways to do the first and the second layer (`net.metal`), for timing: same inputs, same places, same numbers.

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
