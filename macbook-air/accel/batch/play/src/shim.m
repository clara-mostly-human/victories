// The network on the GPU for many views at once. Small layers on the ordinary shader cores;
// for wide networks the two dense products on the Neural Accelerators (Metal 4 tensor ops).
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <stdatomic.h>
#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>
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
@interface Net : NSObject { @public id<MTLDevice> dev; id<MTLCommandQueue> q; id<MTLComputePipelineState> ps[4]; id<MTLBuffer> w[6]; int h1, h2, out, pad, wide; } @end
@implementation Net @end
@interface Slot : NSObject { @public id<MTLBuffer> b[6]; id<MTLCommandBuffer> cb; int cap; _Atomic int done; } @end
@implementation Slot @end
void* net_open(int h1, int h2, int out, int pad, int wide, const float** w, const size_t* n) {
    @autoreleasepool {
        Net* g = [Net new]; g->dev = MTLCreateSystemDefaultDevice(); g->q = [g->dev newCommandQueueWithMaxCommandBufferCount:256];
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
void* slot_open(void* np, int cap, void** ptrs) {
    Net* g = (__bridge Net*)np; Slot* s = [Slot new]; s->cap = cap;
    size_t z[6] = {(size_t)cap * g->pad * 2, (size_t)cap * g->pad * 4, (size_t)cap * 2, (size_t)cap * g->out * 4, (size_t)cap * g->h1 * 2, (size_t)cap * g->h2 * 2};
    for (int i = 0; i < 6; i++) s->b[i] = [g->dev newBufferWithLength:z[i] options:i > 3 ? MTLResourceStorageModePrivate : MTLResourceStorageModeShared];
    for (int i = 0; i < 4; i++) ptrs[i] = s->b[i].contents;
    return (__bridge_retained void*)s;
}
void slot_go(void* np, void* sp, int n) {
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
        [e endEncoding]; atomic_store(&s->done, 0); [cb addCompletedHandler:^(id<MTLCommandBuffer> c) { atomic_store(&s->done, c.status == MTLCommandBufferStatusCompleted ? 1 : -1); }]; [cb commit]; s->cb = cb;
    }
}
double slot_wait(void* sp) {
    Slot* s = (__bridge Slot*)sp; if (!s->cb) return 0; [s->cb waitUntilCompleted];
    if (s->cb.status != MTLCommandBufferStatusCompleted) { fprintf(stderr, "GPU: %s\n", s->cb.error.description.UTF8String); exit(3); }
    double t = s->cb.GPUEndTime - s->cb.GPUStartTime; s->cb = nil; return t;
}

int slot_done(void* sp) { Slot* s = (__bridge Slot*)sp; int d = atomic_load(&s->done); if (d < 0) { fprintf(stderr, "GPU failed\n"); exit(3); } return d; }

// The network on the Neural Engine, through Core ML: compiled models of fixed batch sizes, 16-bit in and out.
@interface Ane : NSObject { @public NSMutableArray<MLModel*>* m; int size[8]; int in, out; } @end
@implementation Ane @end
@interface AneSlot : NSObject { @public CVPixelBufferRef xb[8], yb[8]; id<MLFeatureProvider> x[8]; MLPredictionOptions* o[8]; __fp16 *xp[8], *yp[8]; int xs[8], ys[8]; int used; _Atomic int done; } @end
@implementation AneSlot @end
void* ane_open(const char* dir, const int* sizes, int k, int in, int out, int units) {
    @autoreleasepool {
        Ane* a = [Ane new]; a->m = [NSMutableArray new]; a->in = in; a->out = out;
        for (int i = 0; i < k; i++) {
            MLModelConfiguration* c = [MLModelConfiguration new];
            c.computeUnits = units == 0 ? MLComputeUnitsCPUAndNeuralEngine : units == 1 ? MLComputeUnitsCPUAndGPU : MLComputeUnitsCPUOnly;
            NSError* e = nil;
            MLModel* m = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:[NSString stringWithFormat:@"%s.v%d.mlmodelc", dir, sizes[i]]] configuration:c error:&e];
            if (!m) { fprintf(stderr, "%s\n", e.description.UTF8String); return NULL; }
            [a->m addObject:m]; a->size[i] = sizes[i];
        }
        return (__bridge_retained void*)a;
    }
}
static CVPixelBufferRef plane(int w, int h) {
    CVPixelBufferRef b = NULL; NSDictionary* o = @{(id)kCVPixelBufferIOSurfacePropertiesKey: @{}};
    if (CVPixelBufferCreate(NULL, w, h, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)o, &b)) { fprintf(stderr, "no pixel buffer\n"); exit(3); }
    CVPixelBufferLockBaseAddress(b, 0); return b;
}
void* ane_slot(void* ap) {
    @autoreleasepool {
        Ane* a = (__bridge Ane*)ap; AneSlot* s = [AneSlot new];
        for (int i = 0; i < (int)a->m.count; i++) {
            NSArray *xsh = @[@(a->size[i]), @(a->in)], *ysh = @[@(a->size[i]), @(a->out)]; NSError* e = nil;
            s->xb[i] = plane(a->in, a->size[i]); s->yb[i] = plane(a->out, a->size[i]);
            s->xp[i] = CVPixelBufferGetBaseAddress(s->xb[i]); s->yp[i] = CVPixelBufferGetBaseAddress(s->yb[i]);
            s->xs[i] = (int)CVPixelBufferGetBytesPerRow(s->xb[i]) / 2; s->ys[i] = (int)CVPixelBufferGetBytesPerRow(s->yb[i]) / 2;
            memset(s->xp[i], 0, (size_t)s->xs[i] * 2 * a->size[i]);
            MLMultiArray* x = [[MLMultiArray alloc] initWithPixelBuffer:s->xb[i] shape:xsh]; MLMultiArray* y = [[MLMultiArray alloc] initWithPixelBuffer:s->yb[i] shape:ysh];
            s->x[i] = [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{@"x": x} error:&e];
            s->o[i] = [MLPredictionOptions new]; s->o[i].outputBackings = @{@"out": y};
        }
        return (__bridge_retained void*)s;
    }
}
// rows of the inputs that are not zero, written out in full into the smallest model that holds `views`
void ane_go(void* ap, void* sp, int views, const uint16_t* idx, const float* val, const uint16_t* cnt, int pad) {
    @autoreleasepool {
        Ane* a = (__bridge Ane*)ap; AneSlot* s = (__bridge AneSlot*)sp; int i = 0; while (i + 1 < (int)a->m.count && a->size[i] < views) i++;
        s->used = i; atomic_store(&s->done, 0);
        for (int v = 0; v < views; v++) { __fp16* r = s->xp[i] + (size_t)v * s->xs[i]; memset(r, 0, a->in * 2); for (int k = 0; k < cnt[v]; k++) r[idx[v * pad + k]] = val[v * pad + k]; }
        [a->m[i] predictionFromFeatures:s->x[i] options:s->o[i] completionHandler:^(id<MLFeatureProvider> r, NSError* e) { if (!r) fprintf(stderr, "%s\n", e.description.UTF8String); atomic_store(&s->done, r ? 1 : -1); }];
    }
}
int ane_done(void* sp) { AneSlot* s = (__bridge AneSlot*)sp; int d = atomic_load(&s->done); if (d < 0) exit(3); return d; }
void ane_out(void* sp, int v, int n, float* to) { AneSlot* s = (__bridge AneSlot*)sp; __fp16* r = s->yp[s->used] + (size_t)v * s->ys[s->used]; for (int k = 0; k < n; k++) to[k] = r[k]; }

// Batches made of several searches' views: rows laid down from `at` on for a batch of `total` views, then sent.
int ane_pick(void* ap, void* sp, int total) { Ane* a = (__bridge Ane*)ap; AneSlot* s = (__bridge AneSlot*)sp; int i = 0; while (i + 1 < (int)a->m.count && a->size[i] < total) i++; s->used = i; atomic_store(&s->done, 0); return a->size[i]; }
void ane_lay(void* ap, void* sp, int at, int views, const uint16_t* idx, const float* val, const uint16_t* cnt, int pad) {
    Ane* a = (__bridge Ane*)ap; AneSlot* s = (__bridge AneSlot*)sp; int i = s->used;
    for (int v = 0; v < views; v++) { __fp16* r = s->xp[i] + (size_t)(at + v) * s->xs[i]; memset(r, 0, a->in * 2); for (int k = 0; k < cnt[v]; k++) r[idx[v * pad + k]] = val[v * pad + k]; }
}
void ane_fire(void* ap, void* sp) {
    @autoreleasepool {
        Ane* a = (__bridge Ane*)ap; AneSlot* s = (__bridge AneSlot*)sp; int i = s->used;
        [a->m[i] predictionFromFeatures:s->x[i] options:s->o[i] completionHandler:^(id<MLFeatureProvider> r, NSError* e) { if (!r) fprintf(stderr, "%s\n", e.description.UTF8String); atomic_store(&s->done, r ? 1 : -1); }];
    }
}
