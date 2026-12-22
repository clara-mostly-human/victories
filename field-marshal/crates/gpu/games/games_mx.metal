// The same games on the M5's matrix hardware (matmul2d). It can only do "table times mixes", so the games are solved by
// rounds of that: predictive regret matching+, 8 tries a game at once (the hardware takes no fewer columns than 8).
// Whatever comes out, the bounds are worked out from the cells in 32-bit numbers, as in games.metal.
#include <metal_stdlib>
#include <metal_tensor>
#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>
using namespace metal; using namespace mpp; using namespace mpp::tensor_ops;
struct Game { uint at; ushort m, n; float low, top; };
struct Told { float lo, hi; uint steps; uint pad; };
constant float ULP = 5.9604645e-8f;
inline float down(float s, float w, int k, float low) { const float v = s / w * (1.0f - (2 * k + 6) * ULP); return v + low - 2 * ULP * (abs(v) + abs(low)); }
inline float up_to(float s, float w, int k, float low) { const float v = s / w * (1.0f + (2 * k + 6) * ULP); return v + low + 2 * ULP * (abs(v) + abs(low)); }
#define C 8
typedef float2x4 V;     // the 8 tries of a move
inline V fold(V a) { return V(simd_sum(a[0]), simd_sum(a[1])); }
inline V each(V a, V b) { return V(a[0] * b[0], a[1] * b[1]); }
inline V plus0(V a) { return V(max(a[0], 0.0f), max(a[1], 0.0f)); }
inline V part(V a, V s, V other) { return V(select(other[0], a[0] / s[0], s[0] > 0), select(other[1], a[1] / s[1], s[1] > 0)); }
inline void put(threadgroup half* to, uint i, V v) { *(threadgroup half4*)(to + i * C) = half4(v[0]); *(threadgroup half4*)(to + i * C + 4) = half4(v[1]); }
inline V get(threadgroup const float* from, uint i) { return V(*(threadgroup const float4*)(from + i * C), *(threadgroup const float4*)(from + i * C + 4)); }
// the table and its mirror image, S by S, 16-bit, cells between 0 and 1
kernel void lay_out(device const Game* games [[buffer(0)]], device const float* cells [[buffer(1)]], device half* to [[buffer(4)]], uint2 id [[thread_position_in_grid]]) {
    const Game g = games[id.y];
    device half* a = to + id.y * 2 * S * S;
    const uint i = id.x / S, j = id.x % S;
    const half v = i < g.m && j < g.n ? half((cells[g.at + i * g.n + j] - g.low) / (g.top - g.low)) : 0.0h;
    a[i * S + j] = v;
    a[S * S + j * S + i] = v;
}
kernel void by_matrix(device const Game* games [[buffer(0)]], device const float* cells [[buffer(1)]], device Told* told [[buffer(2)]],
                      device half* tables [[buffer(4)]], uint id [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    const Game g = games[id];
    device half* a = tables + id * 2 * S * S;
    threadgroup half x_[S * C], y_[S * C];
    threadgroup float u_[S * C], v_[S * C];
    constexpr auto d = matmul2d_descriptor(S, C, S, false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, extents<int32_t, S, S>, tensor_inline> A(a, extents<int32_t, S, S>()), T(a + S * S, extents<int32_t, S, S>());
    tensor<threadgroup half, extents<int32_t, C, S>, tensor_inline> X(x_, extents<int32_t, C, S>()), Y(y_, extents<int32_t, C, S>());
    tensor<threadgroup float, extents<int32_t, C, S>, tensor_inline> U(u_, extents<int32_t, C, S>()), UT(v_, extents<int32_t, C, S>());
    // (a lane has a row and a column)
    const bool row = lane < g.m, col = lane < g.n;
    const V zero = V(float4(0), float4(0)), one = V(float4(1), float4(1));
    V rx = zero, ry = zero, sx = zero, sy = zero;
    const V ex = row ? one * (1.0f / g.m) : zero, ey = col ? one * (1.0f / g.n) : zero;
    // the tries start from different mixes
    const float4 c0 = float4(0, 1, 2, 3), c1 = c0 + 4;
    V x = ex, y = col ? V(0.05f + fract(c0 * (lane * 0.6180340f + 0.37f)), 0.05f + fract(c1 * (lane * 0.6180340f + 0.37f))) : zero;
    { const V s = fold(y); y = part(y, s, ey); }
    if (lane < S) put(y_, lane, y);
    simdgroup_barrier(mem_flags::mem_threadgroup);
    for (uint t = 1; t <= STEPS; t++) {
        op.run(A, Y, U);
        simdgroup_barrier(mem_flags::mem_threadgroup);
        V u = row ? get(u_, lane) : zero;
        V r = u - fold(each(u, x));
        if (!row) r = zero;
        rx = plus0(rx + r);
        V z = plus0(rx + r);
        if (!row) z = rx = zero;
        x = part(z, fold(z), ex);
        if (lane < S) put(x_, lane, x);
        simdgroup_barrier(mem_flags::mem_threadgroup);
        op.run(T, X, UT);
        simdgroup_barrier(mem_flags::mem_threadgroup);
        V v = col ? get(v_, lane) * -1.0f : zero;
        r = v - fold(each(v, y));
        ry = plus0(ry + r);
        z = plus0(ry + r);
        if (!col) z = ry = zero;
        y = part(z, fold(z), ey);
        if (lane < S) put(y_, lane, y);
        simdgroup_barrier(mem_flags::mem_threadgroup);
        const float w = (float)t * t;
        sx = sx + x * w;
        sy = sy + y * w;
    }
    // of the 8 tries and their averages the ones that promise most, checked in 32-bit numbers
    float lo = -INFINITY, hi = INFINITY;
    threadgroup float xs[S], ys[S];
    for (int kind = 0; kind < 2; kind++) {
        V p = kind ? part(sx, fold(sx), ex) : x, q = kind ? part(sy, fold(sy), ey) : y;
        if (lane < S) { put(x_, lane, p); put(y_, lane, q); }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        op.run(A, Y, U); op.run(T, X, UT);
        simdgroup_barrier(mem_flags::mem_threadgroup);
        const V u = row ? get(u_, lane) : V(float4(-INFINITY), float4(-INFINITY)), v = col ? get(v_, lane) : V(float4(INFINITY), float4(INFINITY));
        float bx = -INFINITY, by = INFINITY; int cx = 0, cy = 0;
        for (int h = 0; h < 2; h++) { const float4 most = simd_max(u[h]), least = simd_min(v[h]); for (int c = 0; c < 4; c++) { if (most[c] < by) { by = most[c]; cy = 4 * h + c; } if (least[c] > bx) { bx = least[c]; cx = 4 * h + c; } } }
        const float xi = p[cx / 4][cx % 4], yj = q[cy / 4][cy % 4];
        if (lane < S) { xs[lane] = row ? xi : 0; ys[lane] = col ? yj : 0; }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        float s = 0, r = 0;
        device const float* f = cells + g.at;
        if (row) for (int j = 0; j < g.n; j++) s = fma(ys[j], f[lane * g.n + j] - g.low, s);
        if (col) for (int i = 0; i < g.m; i++) r = fma(xs[i], f[i * g.n + lane] - g.low, r);
        const float wx = simd_sum(row ? xi : 0.0f), wy = simd_sum(col ? yj : 0.0f);
        lo = max(lo, down(simd_min(col ? r : INFINITY), wx, g.m, g.low));
        hi = min(hi, up_to(simd_max(row ? s : -INFINITY), wy, g.n, g.low));
    }
    if (lane == 0) { device Told& o = told[id]; o.lo = lo; o.hi = hi; o.steps = STEPS; o.pad = 0; }
}
