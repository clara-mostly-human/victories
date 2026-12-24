// What the GPU can do when it does not wait for a processor core between batches. About 12 seconds in all, or one part of 4 to 5 seconds: ./ceiling 1, ./ceiling 2, ./ceiling 3
//   clang -fobjc-arc -O2 ceiling.m -framework Metal -framework Foundation -o ceiling && ./ceiling
// The network kernels are gpunet's (512x256, 60 inputs on a view); the weights are made up, the work is the same.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
static NSString* SRC = @
"#include <metal_stdlib>\n#include <metal_tensor>\n#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>\nusing namespace mpp; using namespace mpp::tensor_ops;\nusing namespace metal;\n"
"#define ACT(z) ((z) / (1.0f + abs(z)))\n"
"kernel void first(device const ushort* idx [[buffer(0)]], device const float* val [[buffer(1)]], device const ushort* cnt [[buffer(2)]],\n"
"  device const half* w1 [[buffer(3)]], device const float* b1 [[buffer(4)]], device half* a1 [[buffer(10)]], uint2 p [[thread_position_in_grid]]) {\n"
"  int v = p.y, at = p.x * 4; float4 z = *(device const packed_float4*)(b1 + at); int n = cnt[v];\n"
"  for (int k = 0; k < n; k++) z += val[v * PAD + k] * float4(*(device const packed_half4*)(w1 + idx[v * PAD + k] * H1 + at));\n"
"  *(device packed_half4*)(a1 + v * H1 + at) = packed_half4(half4(ACT(z))); }\n"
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

// a line's walk down a tree: LEVELS positions, at each the better of 16 turns for both fighters, then the child by table
"struct A { uint code; float prior; uint n; float w; };\n"
"kernel void walk(device const A* acts [[buffer(0)]], device const uint2* table [[buffer(1)]], device uint* out [[buffer(2)]], constant uint& salt [[buffer(3)]], uint v [[thread_position_in_grid]]) {\n"
"  uint node = (v * 2654435761u ^ salt) % NODES, sum = 0;\n"
"  for (int l = 0; l < 7; l++) { uint pick[2]; for (int f = 0; f < 2; f++) { float top = -1e9f; uint at = 0; device const A* a = acts + node * 32 + f * 16;\n"
"      for (uint i = 0; i < 16; i++) { A t = a[i]; float q = t.n > 0 ? t.w / float(t.n) : -0.2f; float u = q + 1.5f * t.prior * 30.0f / (1.0f + float(t.n)); if (u > top) { top = u; at = i; } } pick[f] = at; }\n"
"    uint h = (node * 32 + pick[0] * 16 + pick[1]) * 2654435761u; h ^= h >> 15; uint2 e = table[h % SLOTS]; if (e.x == 0xffffffffu) e = table[(h + 1) % SLOTS]; node = (e.y ^ sum) % NODES; sum += node; }\n"
"  out[v] = sum; }\n"
"kernel void nothing(device uint* out [[buffer(2)]], uint v [[thread_position_in_grid]]) { out[v] = v; }\n";
#define NODES 300000
#define SLOTS 1048576
#define PAD 192
enum { H1 = 512, H2 = 256, OUTN = 72 };
static double now(void) { return [[NSProcessInfo processInfo] systemUptime]; }
static id<MTLComputePipelineState> ps[5]; static id<MTLBuffer> w[6], b[3][6];
static void net(id<MTLComputeCommandEncoder> c, int s, int V) {
    for (int i = 0; i < 3; i++) [c setBuffer:b[s][i] offset:0 atIndex:i];
    for (int i = 0; i < 6; i++) [c setBuffer:w[i] offset:0 atIndex:3 + i];
    [c setBuffer:b[s][3] offset:0 atIndex:9]; [c setBuffer:b[s][4] offset:0 atIndex:10]; [c setBuffer:b[s][5] offset:0 atIndex:11]; [c setBytes:&V length:4 atIndex:12];
    [c setComputePipelineState:ps[0]]; [c dispatchThreads:MTLSizeMake(H1 / 4, V, 1) threadsPerThreadgroup:MTLSizeMake(32, 4, 1)];
    [c setComputePipelineState:ps[1]]; [c dispatchThreadgroups:MTLSizeMake(H2 / 32, V / 32, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
    [c setComputePipelineState:ps[2]]; [c dispatchThreadgroups:MTLSizeMake(OUTN / 24, V / 32, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
}
int main(int argc, char** argv) { @autoreleasepool { int part = argc > 1 ? atoi(argv[1]) : 0;
    id<MTLDevice> dev = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> q = [dev newCommandQueue]; NSError* e = nil;
    MTLCompileOptions* o = [MTLCompileOptions new]; o.languageVersion = MTLLanguageVersion4_0;
    o.preprocessorMacros = @{@"H1": @(H1), @"H2": @(H2), @"OUT": @(OUTN), @"PAD": @(PAD), @"NODES": @"300000u", @"SLOTS": @"1048576u"};
    id<MTLLibrary> l = [dev newLibraryWithSource:SRC options:o error:&e]; if (!l) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
    NSArray* names = @[@"first", @"second", @"third", @"walk", @"nothing"];
    for (int i = 0; i < 5; i++) { ps[i] = [dev newComputePipelineStateWithFunction:[l newFunctionWithName:names[i]] error:&e]; if (!ps[i]) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; } }
    printf("%s\n", dev.name.UTF8String);
    int cap = 4096; MTLResourceOptions S = MTLResourceStorageModeShared, P = MTLResourceStorageModePrivate;
    size_t wn[6] = {643 * H1, H1, H1 * H2, H2, H2 * OUTN, OUTN};
    for (int i = 0; i < 6; i++) { int half = i % 2 == 0; w[i] = [dev newBufferWithLength:wn[i] * (half ? 2 : 4) + 64 options:S]; for (size_t k = 0; k < wn[i]; k++) { float r = ((float)(arc4random() % 2001) - 1000) / 20000; if (half) ((__fp16*)w[i].contents)[k] = r; else ((float*)w[i].contents)[k] = r; } }
    for (int s = 0; s < 3; s++) { size_t z[6] = {(size_t)cap * PAD * 2, (size_t)cap * PAD * 4, (size_t)cap * 2, (size_t)cap * OUTN * 4, (size_t)cap * H1 * 2, (size_t)cap * H2 * 2};
        for (int i = 0; i < 6; i++) b[s][i] = [dev newBufferWithLength:z[i] options:i > 3 ? P : S];
        for (int v = 0; v < cap; v++) { ((uint16_t*)b[s][2].contents)[v] = 60; for (int k = 0; k < 60; k++) { ((uint16_t*)b[s][0].contents)[v * PAD + k] = k * 10 + arc4random() % 10; ((float*)b[s][1].contents)[v * PAD + k] = 1; } } }
    printf("network 512x256, positions a second (two views each)\n");
    if (part < 3) for (int each = part == 2 ? 40 : 1; each <= (part == 1 ? 1 : 40); each *= 40) for (int n = 128; n <= 2048; n *= 2) {
        // `each` batches in one hand-over to the GPU, two hand-overs out at once, for 0.7 seconds
        dispatch_semaphore_t two = dispatch_semaphore_create(2); __block double gpu = 0; double t0 = now(); long done = 0; int s = 0; id<MTLCommandBuffer> last = nil;
        while (now() - t0 < 0.7) { dispatch_semaphore_wait(two, DISPATCH_TIME_FOREVER); id<MTLCommandBuffer> cb = [q commandBuffer]; id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder];
            for (int k = 0; k < each; k++) net(c, s, 2 * n); [c endEncoding]; s = (s + 1) % 3; done += (long)each * n;
            [cb addCompletedHandler:^(id<MTLCommandBuffer> x) { gpu += x.GPUEndTime - x.GPUStartTime; dispatch_semaphore_signal(two); }]; [cb commit]; last = cb; }
        [last waitUntilCompleted]; double t = now() - t0;
        printf("  %4d positions a batch, %2d batches a hand-over: %6.0fk a second, %.0f us a batch, GPU busy %.0f%%\n", n, each, done / t / 1e3, t / (done / n) * 1e6, 100 * gpu / t);
    }
    if (part == 1 || part == 2) return 0;
    size_t an = (size_t)NODES * 32 * 16; id<MTLBuffer> acts = [dev newBufferWithLength:an options:S], table = [dev newBufferWithLength:SLOTS * 8 options:S], out = [dev newBufferWithLength:65536 * 4 options:S];
    uint32_t r = 12345; uint32_t* a = acts.contents; for (size_t i = 0; i < an / 4; i += 4) { r = r * 1664525 + 1013904223; a[i] = i; ((float*)a)[i + 1] = (r >> 16) / 65536.0f / 16; a[i + 2] = (r >> 8) & 15; ((float*)a)[i + 3] = ((int)((r >> 4) & 31) - 16) / 16.0f; }
    uint32_t* tb = table.contents; for (size_t i = 0; i < SLOTS; i++) { r = r * 1664525 + 1013904223; tb[2 * i] = i % 4 == 0 ? 0xffffffffu : i; tb[2 * i + 1] = r; }
    printf("walk down a tree of 300,000 positions, 7 long, 32 turns a position; and an empty step (the wait between two steps)\n");
    for (int kind = 3; kind < 5; kind++) for (int n = 256; n <= 4096; n *= 2) {
        double t0 = now(), gpu = 0; long steps = 0;
        while (now() - t0 < 0.4) { id<MTLCommandBuffer> cb = [q commandBuffer]; id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder]; [c setComputePipelineState:ps[kind]]; [c setBuffer:acts offset:0 atIndex:0]; [c setBuffer:table offset:0 atIndex:1]; [c setBuffer:out offset:0 atIndex:2];
            for (int k = 0; k < 200; k++) { uint32_t salt = arc4random(); [c setBytes:&salt length:4 atIndex:3]; [c dispatchThreads:MTLSizeMake(n, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; }
            [c endEncoding]; [cb commit]; [cb waitUntilCompleted]; gpu += cb.GPUEndTime - cb.GPUStartTime; steps += 200; }
        printf("  %s, %4d lines at once: %.1f us a step, %.0f ns a line\n", kind == 3 ? "walk " : "empty", n, gpu / steps * 1e6, gpu / steps / n * 1e9);
    }
} }
