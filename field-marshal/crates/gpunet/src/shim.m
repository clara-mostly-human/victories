// The network on the GPU for many views at once. "small": every layer on the ordinary shader
// cores. "first", "second", "third" (a wide network): the inputs that are not zero on the shader
// cores, the two dense products with Metal 4's tensor operations, which the M5's Neural
// Accelerators carry out and the shader cores of earlier chips do.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <stdatomic.h>
static NSString* SRC = @
"#include <metal_stdlib>\n"
"#ifdef WIDE\n#include <metal_tensor>\n#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>\nusing namespace mpp; using namespace mpp::tensor_ops;\n#endif\n"
"using namespace metal;\n"
"#define ACT(z) ((z) / (1.0f + abs(z)))\n"
// one simdgroup (32 threads) a view: H1 and H2 multiples of 32, outputs padded to 96 (3 a thread)
"kernel void small(device const ushort* idx [[buffer(0)]], device const float* val [[buffer(1)]], device const ushort* cnt [[buffer(2)]],\n"
"  device const float* w1 [[buffer(3)]], device const float* b1 [[buffer(4)]], device const float* w2 [[buffer(5)]], device const float* b2 [[buffer(6)]],\n"
"  device const float* w3 [[buffer(7)]], device const float* b3 [[buffer(8)]], device float* out [[buffer(9)]],\n"
"  threadgroup float* a1 [[threadgroup(0)]], threadgroup float* a2 [[threadgroup(1)]],\n"
"  uint v [[threadgroup_position_in_grid]], uint t [[thread_position_in_threadgroup]]) {\n"
"  constexpr int Q1 = (H1 + 127) / 128; int n = cnt[v]; device const ushort* ix = idx + v * PAD; device const float* vx = val + v * PAD;\n"
"  for (int q = 0; q < Q1; q++) { int at = (q * 32 + t) * 4; float4 z = float4(*(device const packed_float4*)(b1 + at));\n"
"    device const float* w = w1 + at; for (int k = 0; k < n; k++) z += vx[k] * float4(*(device const packed_float4*)(w + int(ix[k]) * H1));\n"
"    ((threadgroup float4*)a1)[q * 32 + t] = ACT(z); }\n"
"  simdgroup_barrier(mem_flags::mem_threadgroup);\n"
// second layer: 16 threads a row of 64 units, each half of the inputs
"  constexpr int R = H2 / 64; float4 y[R]; int u = t & 15, h = t >> 4;\n"
"  for (int r = 0; r < R; r++) { float4 s = 0; device const float* w = w2 + (r * 16 + u) * 4 + h * (H1 / 2) * H2; threadgroup const float* a = a1 + h * (H1 / 2);\n"
"    for (int i = 0; i < H1 / 2; i++) s += a[i] * float4(*(device const packed_float4*)(w + i * H2)); y[r] = s; }\n"
"  for (int r = 0; r < R; r++) { float4 o = simd_shuffle_xor(y[r], ushort(16)); if (h == 0) { float4 z = y[r] + o + float4(*(device const packed_float4*)(b2 + (r * 16 + u) * 4)); ((threadgroup float4*)a2)[r * 16 + u] = ACT(z); } }\n"
"  simdgroup_barrier(mem_flags::mem_threadgroup);\n"
"  int o = t * 3; if (o < OUT) { float3 s = float3(*(device const packed_float3*)(b3 + o)); for (int i = 0; i < H2; i++) s += a2[i] * float3(*(device const packed_float3*)(w3 + i * OUT + o)); *(device packed_float3*)(out + v * OUT + o) = packed_float3(s); } }\n"
"#ifdef WIDE\n"
// first layer: only the inputs that are not zero, on the shader cores; its result for all views in half floats
"kernel void first(device const ushort* idx [[buffer(0)]], device const float* val [[buffer(1)]], device const ushort* cnt [[buffer(2)]],\n"
"  device const half* w1 [[buffer(3)]], device const float* b1 [[buffer(4)]], device half* a1 [[buffer(10)]], uint2 p [[thread_position_in_grid]]) {\n"
"  int v = p.y, at = p.x * 4; float4 z = *(device const packed_float4*)(b1 + at); int n = cnt[v];\n"
"  for (int k = 0; k < n; k++) z += val[v * PAD + k] * float4(*(device const packed_half4*)(w1 + idx[v * PAD + k] * H1 + at));\n"
"  *(device packed_half4*)(a1 + v * H1 + at) = packed_half4(half4(ACT(z))); }\n"
// a tile of 32 views by 32 units: a1 x w2 on the accelerators, bias and curve in place
"kernel void second(device half* a1 [[buffer(10)]], device half* w2 [[buffer(5)]], device const float* b2 [[buffer(6)]], device half* a2 [[buffer(11)]], constant int& V [[buffer(12)]], uint2 g [[threadgroup_position_in_grid]]) {\n"
"  constexpr auto d = matmul2d_descriptor(32, 32, static_cast<int>(dynamic_extent), false, false, false); matmul2d<d, execution_simdgroup> op;\n"
"  tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a1, dextents<int32_t, 2>(H1, V)), W(w2, dextents<int32_t, 2>(H2, H1)), O(a2, dextents<int32_t, 2>(H2, V));\n"
"  auto mA = A.slice(0, g.y * 32); auto mW = W.slice(g.x * 32, 0); auto mO = O.slice(g.x * 32, g.y * 32);\n"
"  auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), half>();\n"
"  op.run(mA, mW, c);\n"
"  for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); float z = float(c[i]) + b2[g.x * 32 + at[0]]; c[i] = half(ACT(z)); }\n"
"  c.store(mO); }\n"
"kernel void third(device half* a2 [[buffer(11)]], device half* w3 [[buffer(7)]], device const float* b3 [[buffer(8)]], device float* out [[buffer(9)]], constant int& V [[buffer(12)]], uint2 g [[threadgroup_position_in_grid]]) {\n"
"  constexpr auto d = matmul2d_descriptor(32, 24, static_cast<int>(dynamic_extent), false, false, false); matmul2d<d, execution_simdgroup> op;\n"
"  tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a2, dextents<int32_t, 2>(H2, V)), W(w3, dextents<int32_t, 2>(OUT, H2));\n"
"  tensor<device float, dextents<int32_t, 2>, tensor_inline> O(out, dextents<int32_t, 2>(OUT, V));\n"
"  auto mA = A.slice(0, g.y * 32); auto mW = W.slice(g.x * 24, 0); auto mO = O.slice(g.x * 24, g.y * 32);\n"
"  auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), float>();\n"
"  op.run(mA, mW, c);\n"
"  for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); c[i] += b3[g.x * 24 + at[0]]; }\n"
"  c.store(mO); }\n"
"#endif\n";
@interface Net : NSObject { @public id<MTLDevice> dev; id<MTLCommandQueue> q; id<MTLComputePipelineState> ps[4]; id<MTLBuffer> w[6]; int h1, h2, out, pad, wide; _Atomic long busy; } @end
@implementation Net @end
@interface Slot : NSObject { @public id<MTLBuffer> b[6]; id<MTLCommandBuffer> cb; id<MTLSharedEvent> back; uint64_t want; int cap; _Atomic int broken; } @end
@implementation Slot @end
void* gpunet_open(int h1, int h2, int out, int pad, int wide, const float** w, const size_t* n) {
    @autoreleasepool {
        Net* g = [Net new]; g->dev = MTLCreateSystemDefaultDevice(); if (!g->dev) return NULL; g->q = [g->dev newCommandQueueWithMaxCommandBufferCount:256];
        g->h1 = h1; g->h2 = h2; g->out = out; g->pad = pad; g->wide = wide;
        MTLCompileOptions* o = [MTLCompileOptions new]; o.languageVersion = MTLLanguageVersion4_0;
        NSMutableDictionary* m = [@{@"H1": @(h1), @"H2": @(h2), @"OUT": @(out), @"PAD": @(pad)} mutableCopy]; if (wide) m[@"WIDE"] = @1; o.preprocessorMacros = m;
        NSError* e = nil; id<MTLLibrary> l = [g->dev newLibraryWithSource:SRC options:o error:&e];
        if (!l) { fprintf(stderr, "%s\n", e.description.UTF8String); return NULL; }
        NSArray* names = wide ? @[@"small", @"first", @"second", @"third"] : @[@"small"];
        for (NSUInteger i = 0; i < names.count; i++) { g->ps[i] = [g->dev newComputePipelineStateWithFunction:[l newFunctionWithName:names[i]] error:&e]; if (!g->ps[i]) { fprintf(stderr, "%s\n", e.description.UTF8String); return NULL; } }
        for (int i = 0; i < 6; i++) {
            BOOL half = wide && i % 2 == 0; g->w[i] = [g->dev newBufferWithLength:n[i] * (half ? 2 : 4) + 64 options:MTLResourceStorageModeShared];
            if (half) { __fp16* p = g->w[i].contents; for (size_t k = 0; k < n[i]; k++) p[k] = w[i][k]; } else memcpy(g->w[i].contents, w[i], n[i] * 4);
        }
        return (__bridge_retained void*)g;
    }
}
void* gpunet_slot(void* np, int cap, void** ptrs) {
    Net* g = (__bridge Net*)np; Slot* s = [Slot new]; s->cap = cap; s->back = [g->dev newSharedEvent]; if (!s->back) return NULL;
    size_t z[6] = {(size_t)cap * g->pad * 2, (size_t)cap * g->pad * 4, (size_t)cap * 2, (size_t)cap * g->out * 4, (size_t)cap * g->h1 * 2, (size_t)cap * g->h2 * 2};
    for (int i = 0; i < 6; i++) s->b[i] = [g->dev newBufferWithLength:z[i] options:i > 3 ? MTLResourceStorageModePrivate : MTLResourceStorageModeShared];
    for (int i = 0; i < 4; i++) ptrs[i] = s->b[i].contents;
    return (__bridge_retained void*)s;
}
void gpunet_go(void* np, void* sp, int n) {
    Net* g = (__bridge Net*)np; Slot* s = (__bridge Slot*)sp;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g->q commandBufferWithUnretainedReferences]; id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
        for (int i = 0; i < 3; i++) [e setBuffer:s->b[i] offset:0 atIndex:i];
        for (int i = 0; i < 6; i++) [e setBuffer:g->w[i] offset:0 atIndex:3 + i];
        [e setBuffer:s->b[3] offset:0 atIndex:9];
        if (!g->wide) {
            [e setComputePipelineState:g->ps[0]]; [e setThreadgroupMemoryLength:g->h1 * 4 atIndex:0]; [e setThreadgroupMemoryLength:g->h2 * 4 atIndex:1];
            [e dispatchThreadgroups:MTLSizeMake(n, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
        } else {
            int V = (n + 31) / 32 * 32; if (V > s->cap) V = s->cap;
            [e setBuffer:s->b[4] offset:0 atIndex:10]; [e setBuffer:s->b[5] offset:0 atIndex:11]; [e setBytes:&V length:4 atIndex:12];
            [e setComputePipelineState:g->ps[1]]; [e dispatchThreads:MTLSizeMake(g->h1 / 4, n, 1) threadsPerThreadgroup:MTLSizeMake(32, 4, 1)];
            [e setComputePipelineState:g->ps[2]]; [e dispatchThreadgroups:MTLSizeMake(g->h2 / 32, V / 32, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
            [e setComputePipelineState:g->ps[3]]; [e dispatchThreadgroups:MTLSizeMake(g->out / 24, V / 32, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
        }
        [e endEncoding]; [cb encodeSignalEvent:s->back value:++s->want];
        // (the handler runs on a thread that has to get a core first: on a busy machine the answers were in long before it)
        [cb addCompletedHandler:^(id<MTLCommandBuffer> c) { if (c.status != MTLCommandBufferStatusCompleted) atomic_store(&s->broken, 1); else atomic_fetch_add(&g->busy, (long)((c.GPUEndTime - c.GPUStartTime) * 1e9)); }]; [cb commit]; s->cb = cb;
    }
}
// 0: on its way, 1: back, -1: the GPU gave it up
int gpunet_state(void* sp) { Slot* s = (__bridge Slot*)sp; return atomic_load(&s->broken) ? -1 : s->back.signaledValue >= s->want; }
void gpunet_clear(void* sp) { Slot* s = (__bridge Slot*)sp; atomic_store(&s->broken, 0); s->want = s->back.signaledValue; }
// nanoseconds its batches have run on the GPU so far
long gpunet_busy(void* np) { return atomic_load(&((__bridge Net*)np)->busy); }
