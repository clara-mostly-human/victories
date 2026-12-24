// units: the M5 GPU's matrix units asked directly (Metal 4 tensor ops), without any library.
//  1. How fast is N x N x N for each number type, and against the same product on the ordinary
//     shader cores (a plain int32 loop kernel).
//  2. Is it exact? int8 x int8 -> int32 against the CPU's sum, half and float against the exact sum.
//  3. The solver's shape: many small whole-number pay-off tables, each times its own whole-number
//     mixes, on the matrix units against one CPU core.
//  clang -O3 -fobjc-arc -framework Foundation -framework Metal units.m -o units
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <arm_neon.h>
#include <math.h>
#include <mach/mach_time.h>

static double now(void) {
    static mach_timebase_info_data_t t;
    if (!t.denom) mach_timebase_info(&t);
    return mach_absolute_time() * (double)t.numer / t.denom * 1e-9;
}
static uint64_t rs = 88172645463325252ull;
static uint32_t rnd(void) { rs ^= rs << 13; rs ^= rs >> 7; rs ^= rs << 17; return (uint32_t)(rs >> 20); }

static NSString* src = @
"#include <metal_stdlib>\n#include <metal_tensor>\n#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>\n"
"using namespace metal; using namespace mpp; using namespace mpp::tensor_ops;\n"
"#define MM(NAME, TA, TB, TC, RELAX) \\\n"
"kernel void NAME(device TA* a [[buffer(0)]], device TB* b [[buffer(1)]], device TC* c [[buffer(2)]], constant int& n [[buffer(3)]], uint2 g [[threadgroup_position_in_grid]]) { \\\n"
"  constexpr auto d = matmul2d_descriptor(64, 64, static_cast<int>(dynamic_extent), false, false, RELAX); \\\n"
"  matmul2d<d, execution_simdgroups<4>> op; \\\n"
"  tensor<device TA, dextents<int32_t, 2>, tensor_inline> A(a, dextents<int32_t, 2>(n, n)); \\\n"
"  tensor<device TB, dextents<int32_t, 2>, tensor_inline> B(b, dextents<int32_t, 2>(n, n)); \\\n"
"  tensor<device TC, dextents<int32_t, 2>, tensor_inline> C(c, dextents<int32_t, 2>(n, n)); \\\n"
"  auto mA = A.slice(0, g.y * 64); auto mB = B.slice(g.x * 64, 0); auto mC = C.slice(g.x * 64, g.y * 64); \\\n"
"  op.run(mA, mB, mC); }\n"
"MM(mm_i8, int8_t, int8_t, int32_t, false)\n"
"MM(mm_f16, half, half, float, false)\n"
"MM(mm_f32, float, float, float, false)\n"
"MM(mm_f32r, float, float, float, true)\n"
// the same whole-number product on the ordinary shader cores
"kernel void sh_i8(device const char* a [[buffer(0)]], device const char* b [[buffer(1)]], device int* c [[buffer(2)]], constant int& n [[buffer(3)]], uint2 p [[thread_position_in_grid]]) {\n"
"  int4 s = 0; for (int k = 0; k < n; k++) { s += int(a[p.y * n + k]) * int4(*(device const packed_char4*)(b + k * n + p.x * 4)); }\n"
"  *(device packed_int4*)(c + p.y * n + p.x * 4) = packed_int4(s); }\n"
// many tables: table t is S x S, its mixes S x K; one threadgroup a table
"kernel void many(device int8_t* m [[buffer(0)]], device int8_t* y [[buffer(1)]], device int32_t* c [[buffer(2)]], uint t [[threadgroup_position_in_grid]]) {\n"
"  constexpr auto d = matmul2d_descriptor(S, K, S, false, false, false);\n"
"  matmul2d<d, execution_simdgroup> op;\n"
"  tensor<device int8_t, extents<int32_t, S, S>, tensor_inline> M(m + t * S * S, extents<int32_t, S, S>());\n"
"  tensor<device int8_t, extents<int32_t, K, S>, tensor_inline> Y(y + t * S * K, extents<int32_t, K, S>());\n"
"  tensor<device int32_t, extents<int32_t, K, S>, tensor_inline> C(c + t * S * K, extents<int32_t, K, S>());\n"
"  op.run(M, Y, C); }\n";

static id<MTLDevice> dev;
static id<MTLCommandQueue> queue;
static id<MTLComputePipelineState> pipe_of(id<MTLLibrary> lib, NSString* name) {
    NSError* e = nil;
    id<MTLFunction> f = [lib newFunctionWithName:name];
    id<MTLComputePipelineState> p = [dev newComputePipelineStateWithFunction:f error:&e];
    if (!p) printf("%s: %s\n", name.UTF8String, e.description.UTF8String);
    return p;
}
static id<MTLLibrary> lib_of(int S, int K) {
    NSError* e = nil;
    MTLCompileOptions* o = [MTLCompileOptions new];
    o.languageVersion = MTLLanguageVersion4_0;
    o.preprocessorMacros = @{@"S": @(S), @"K": @(K)};
    id<MTLLibrary> l = [dev newLibraryWithSource:src options:o error:&e];
    if (!l) { printf("compile: %s\n", e.description.UTF8String); exit(1); }
    return l;
}
static double run(id<MTLComputePipelineState> p, NSArray<id<MTLBuffer>>* bs, int n, MTLSize grid, MTLSize tg, BOOL threads, int reps, double* wall) {
    double best = 1e9, bw = 1e9;
    for (int r = 0; r < reps; r++) {
        double t0 = now();
        id<MTLCommandBuffer> cb = [queue commandBuffer];
        id<MTLComputeCommandEncoder> en = [cb computeCommandEncoder];
        [en setComputePipelineState:p];
        for (NSUInteger i = 0; i < bs.count; i++) [en setBuffer:bs[i] offset:0 atIndex:i];
        [en setBytes:&n length:4 atIndex:3];
        if (threads) [en dispatchThreads:grid threadsPerThreadgroup:tg]; else [en dispatchThreadgroups:grid threadsPerThreadgroup:tg];
        [en endEncoding]; [cb commit]; [cb waitUntilCompleted];
        double w = now() - t0, g = cb.GPUEndTime - cb.GPUStartTime;
        if (cb.status != MTLCommandBufferStatusCompleted) { printf("failed: %s\n", cb.error.description.UTF8String); return -1; }
        if (g < best) best = g;
        if (w < bw) bw = w;
    }
    if (wall) *wall = bw;
    return best;
}
static id<MTLBuffer> buf(size_t n) { return [dev newBufferWithLength:n options:MTLResourceStorageModeShared]; }

int main(int argc, char** argv) {
    @autoreleasepool {
        dev = MTLCreateSystemDefaultDevice(); queue = [dev newCommandQueue];
        printf("%s, %s\n", dev.name.UTF8String, dev.architecture.name.UTF8String);
        id<MTLLibrary> lib = lib_of(32, 32);
        if (argc > 1) { for (NSString* k in lib.functionNames) printf("%s %s\n", k.UTF8String, pipe_of(lib, k) ? "ok" : "bad"); return 0; }
        // ---- 1 and 2: big products
        for (int n = 512; n <= (getenv("TABLES") ? 0 : 2048); n *= 2) {
            size_t nn = (size_t)n * n;
            id<MTLBuffer> ai = buf(nn), bi = buf(nn), ci = buf(nn * 4);
            int8_t *a = ai.contents, *b = bi.contents;
            for (size_t i = 0; i < nn; i++) { a[i] = (int8_t)(rnd() % 255 - 127); b[i] = (int8_t)(rnd() % 255 - 127); }
            struct { const char* k; int sz; BOOL sh; } v[] = {{"mm_i8", 1, NO}, {"sh_i8", 1, YES}, {"mm_f16", 2, NO}, {"mm_f32", 4, NO}, {"mm_f32r", 4, NO}};
            for (int q = 0; q < 5; q++) {
                id<MTLBuffer> A = ai, B = bi;
                if (v[q].sz == 2) { A = buf(nn * 2); B = buf(nn * 2); __fp16 *x = A.contents, *y = B.contents; for (size_t i = 0; i < nn; i++) { x[i] = a[i]; y[i] = b[i]; } }
                if (v[q].sz == 4) { A = buf(nn * 4); B = buf(nn * 4); float *x = A.contents, *y = B.contents; for (size_t i = 0; i < nn; i++) { x[i] = a[i] + (float)(rnd() % 4096) / 4096; y[i] = b[i] + (float)(rnd() % 4096) / 4096; } }
                id<MTLComputePipelineState> p = pipe_of(lib, @(v[q].k));
                if (!p) continue;
                memset(ci.contents, 0, nn * 4);
                double s = v[q].sh ? run(p, @[A, B, ci], n, MTLSizeMake(n / 4, n, 1), MTLSizeMake(16, 16, 1), YES, 8, NULL)
                                   : run(p, @[A, B, ci], n, MTLSizeMake(n / 64, n / 64, 1), MTLSizeMake(p.threadExecutionWidth * 4, 1, 1), NO, 8, NULL);
                // check 2000 cells against the exact sum (long double for float)
                double worst = 0, big = 0; long wrong = 0;
                for (int c = 0; c < 2000; c++) {
                    int i = rnd() % n, j = rnd() % n;
                    double want = 0, got;
                    if (v[q].sz == 4) { float *x = A.contents, *y = B.contents; for (int k = 0; k < n; k++) want += (double)x[(size_t)i * n + k] * y[(size_t)k * n + j]; got = ((float*)ci.contents)[(size_t)i * n + j]; }
                    else { int64_t w = 0; for (int k = 0; k < n; k++) w += (int)a[(size_t)i * n + k] * b[(size_t)k * n + j]; want = (double)w; got = v[q].sz == 2 ? ((float*)ci.contents)[(size_t)i * n + j] : ((int*)ci.contents)[(size_t)i * n + j]; }
                    double d = fabs(got - want); if (d > 0) wrong++; if (d > worst) worst = d; if (fabs(want) > big) big = fabs(want);
                }
                printf("n %4d %-8s %7.3f ms  %7.2f T mult-adds/s  wrong cells %ld of 2000, largest miss %.3g (largest cell %.3g)\n", n, v[q].k, s * 1e3, (double)n * n * n / s / 1e12, wrong, worst, big);
            }
        }
        // ---- 3: many small tables times whole-number mixes
        int Ss[] = {16, 32, 64}, Ks[] = {8, 16, 32};
        for (int si = 0; si < 3; si++) for (int ki = 0; ki < 3; ki++) {
            int S = Ss[si], K = Ks[ki], T = 16384;
            id<MTLLibrary> l = lib_of(S, K);
            id<MTLComputePipelineState> p = pipe_of(l, @"many");
            if (!p) continue;
            id<MTLBuffer> M = buf((size_t)T * S * S), Y = buf((size_t)T * S * K), C = buf((size_t)T * S * K * 4);
            int8_t *m = M.contents, *y = Y.contents;
            for (size_t i = 0; i < M.length; i++) m[i] = (int8_t)(rnd() % 121 - 60);
            for (size_t i = 0; i < Y.length; i++) y[i] = (int8_t)(rnd() % 32);
            double wall, s = run(p, @[M, Y, C], S, MTLSizeMake(T, 1, 1), MTLSizeMake(p.threadExecutionWidth, 1, 1), NO, 8, &wall);
            // one CPU core, plain C the compiler vectorizes (column of the mix at a time)
            int32_t* o = calloc((size_t)T * S * K, 4);
            double t0 = now();
            for (int t = 0; t < T; t++) for (int i = 0; i < S; i++) {
                int32_t* r = o + (size_t)t * S * K + i * K; const int8_t* row = m + (size_t)t * S * S + i * S; const int8_t* yy = y + (size_t)t * S * K;
                if (K == 1) { int32x4_t z = vdupq_n_s32(0); for (int k = 0; k < S; k += 16) z = vdotq_s32(z, vld1q_s8(row + k), vld1q_s8(yy + k)); r[0] = vaddvq_s32(z); }
                else for (int k = 0; k < S; k++) { int v = row[k]; const int8_t* q = yy + k * K; for (int j = 0; j < K; j++) r[j] += v * q[j]; }
            }
            double cpu = now() - t0;
            long wrong = 0; int32_t* g = C.contents;
            for (size_t i = 0; i < (size_t)T * S * K; i++) wrong += g[i] != o[i];
            printf("tables %2dx%-2d x %2d mixes, %d at once: matrix units %7.3f ms (with the trip %7.3f ms) = %7.1f ns a table; one CPU core %7.1f ns a table; wrong %ld\n", S, S, K, T, s * 1e3, wall * 1e3, wall / T * 1e9, cpu / T * 1e9, wrong);
            free(o);
        }
        // the smallest trip to the GPU and back
        id<MTLLibrary> l = lib_of(16, 8); id<MTLComputePipelineState> p = pipe_of(l, @"many");
        id<MTLBuffer> M = buf(4096), Y = buf(4096), C = buf(4096); double wall;
        run(p, @[M, Y, C], 16, MTLSizeMake(1, 1, 1), MTLSizeMake(p.threadExecutionWidth, 1, 1), NO, 300, &wall);
        printf("shortest trip to the GPU and back, one table: %.1f us\n", wall * 1e6);
    }
    return 0;
}
