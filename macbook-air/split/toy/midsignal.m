// midsignal: when does the processor see an event that the GPU raises in the middle of a command buffer? Ways: one buffer with two encoders and a signal between them;
// two buffers handed over at once, a signal at the end of the first; and the same with the kernel itself writing a flag into shared memory at the end of the first part.
#import <Metal/Metal.h>
#include <mach/mach_time.h>
#include <time.h>
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }
static NSString* src = @"#include <metal_stdlib>\nusing namespace metal;\n"
"kernel void work(device float* a [[buffer(0)]], constant uint& n [[buffer(1)]], uint i [[thread_position_in_grid]]) { float x = a[i]; for (uint k = 0; k < n; k++) x = fract(x * 1.7f + 0.3f); a[i] = x; }\n"
"kernel void flag(device atomic_uint* f [[buffer(0)]], constant uint& v [[buffer(1)]]) { atomic_store_explicit(f, v, memory_order_relaxed); }\n";
int main(void) { @autoreleasepool {
    id<MTLDevice> d = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> q = [d newCommandQueue]; NSError* e = nil;
    id<MTLLibrary> l = [d newLibraryWithSource:src options:nil error:&e]; if (!l) { NSLog(@"%@", e); return 1; }
    id<MTLComputePipelineState> w = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"work"] error:&e], fl = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"flag"] error:&e];
    id<MTLBuffer> a = [d newBufferWithLength:4 * 65536 options:MTLResourceStorageModeShared], f = [d newBufferWithLength:64 options:MTLResourceStorageModeShared];
    volatile uint32_t* seen = f.contents; id<MTLSharedEvent> mid = [d newSharedEvent], end = [d newSharedEvent]; uint64_t v = 0;
    void (^part)(id<MTLCommandBuffer>, uint32_t, uint32_t) = ^(id<MTLCommandBuffer> c, uint32_t n, uint32_t mark) {
        id<MTLComputeCommandEncoder> k = [c computeCommandEncoder]; [k setComputePipelineState:w]; [k setBuffer:a offset:0 atIndex:0]; [k setBytes:&n length:4 atIndex:1];
        [k dispatchThreads:MTLSizeMake(65536, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)];
        if (mark) { [k memoryBarrierWithScope:MTLBarrierScopeBuffers]; [k setComputePipelineState:fl]; [k setBuffer:f offset:0 atIndex:0]; [k setBytes:&mark length:4 atIndex:1]; [k dispatchThreads:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)]; }
        [k endEncoding]; };
    const char* names[] = {"one buffer, signal between encoders", "two buffers, signal at the first's end", "one buffer, one encoder with a flag in memory", "one buffer, nothing in the middle"};
    for (int round = 0; round < 2; round++) for (int way = 0; way < 4; way++) {
        double s[5] = {0}; int R = 200;
        for (int r = 0; r < R; r++) @autoreleasepool {
            v++; uint32_t n = 900; id<MTLCommandBuffer> c = [q commandBufferWithUnretainedReferences], c2 = c; double t0 = now();
            if (way == 0) { part(c, n, 0); [c encodeSignalEvent:mid value:v]; part(c, n, 0); }
            if (way == 1) { part(c, n, 0); [c encodeSignalEvent:mid value:v]; [c commit]; c2 = [q commandBufferWithUnretainedReferences]; part(c2, n, 0); }
            if (way == 2) { part(c, n, (uint32_t)v); part(c, n, 0); }
            if (way == 3) { part(c, n, 0); part(c, n, 0); }
            [c2 encodeSignalEvent:end value:v]; [c2 commit]; double t1 = now();
            if (way < 2) while (mid.signaledValue < v) __asm__ volatile("yield");
            if (way == 2) while (seen[0] != (uint32_t)v) __asm__ volatile("yield");
            double tm = now(); while (end.signaledValue < v) __asm__ volatile("yield"); double te = now(); [c2 waitUntilCompleted];
            s[0] += t1 - t0; s[1] += c.GPUStartTime - t1; s[2] += tm - c.GPUStartTime; s[3] += te - c.GPUStartTime; s[4] += c2.GPUEndTime - c.GPUStartTime;
        }
        printf("%-46s hand-over %4.0f us, GPU begins %4.0f after it; middle seen at %4.0f, end seen at %4.0f, GPU's own end %4.0f\n", names[way], s[0] / R * 1e6, s[1] / R * 1e6, s[2] / R * 1e6, s[3] / R * 1e6, s[4] / R * 1e6);
    }
} return 0; }
