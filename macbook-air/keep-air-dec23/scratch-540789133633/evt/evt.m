// What becomes of the "done" signal when a command buffer breaks: here one that waits 5 seconds for a word that never comes,
// with others behind it as in the search. One process, about 12 seconds, next to no GPU work.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }
int main(void) { @autoreleasepool {
    id<MTLDevice> d = MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> q = [d newCommandQueue];
    NSError* e = nil;
    id<MTLLibrary> l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal;\nkernel void add(device atomic_uint* a [[buffer(0)]], constant uint& r [[buffer(1)]]) { atomic_store_explicit(a + r, r, memory_order_relaxed); }" options:nil error:&e];
    id<MTLComputePipelineState> p = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"add"] error:&e];
    id<MTLBuffer> b = [d newBufferWithLength:4096 options:MTLResourceStorageModeShared];
    uint32_t* mark = b.contents;
    id<MTLSharedEvent> word = [d newSharedEvent], done = [d newSharedEvent];
    id<MTLCommandBuffer> ring[64] = {0};
    uint32_t made = 0;
    id<MTLCommandBuffer> (^write)(uint32_t) = ^(uint32_t r) {
        id<MTLCommandBuffer> cb = [q commandBufferWithUnretainedReferences];
        [cb encodeWaitForEvent:word value:r];
        id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder];
        [c setComputePipelineState:p]; [c setBuffer:b offset:0 atIndex:0]; [c setBytes:&r length:4 atIndex:1];
        [c dispatchThreadgroups:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)];
        [c endEncoding];
        [cb encodeSignalEvent:done value:r];
        [cb commit];
        return cb;
    };
    double t0 = now();
    for (int k = 0; k < 6; k++) { made++; ring[made] = write(made); }
    word.signaledValue = 1;                      // the first may run, the others wait for ever
    uint64_t seen = 0;
    while (now() < t0 + 7) {
        uint64_t v = done.signaledValue;
        if (v != seen) {
            printf("%.3f s: done says %llu; ", now() - t0, v);
            for (uint32_t r = seen + 1; r <= v && r < 64; r++) printf("[%u status %ld mark %u] ", r, (long)ring[r].status, mark[r]);
            printf("\n");
            seen = v;
        }
    }
    for (uint32_t r = 1; r <= made; r++) printf("later: %u status %ld mark %u gpu %.1f us, %s\n", r, (long)ring[r].status, mark[r], (ring[r].GPUEndTime - ring[r].GPUStartTime) * 1e6, ring[r].error ? ring[r].error.localizedDescription.UTF8String : "no error");
    // and what is written down after that, with the word given at once
    for (int k = 0; k < 8; k++) {
        made++; ring[made] = write(made); word.signaledValue = made;
        double t = now(); while (done.signaledValue < made && now() < t + 0.5) ;
        printf("after: %u done after %.0f us, status then %ld, mark %u; ", made, (now() - t) * 1e6, (long)ring[made].status, mark[made]);
        [ring[made] waitUntilCompleted];
        printf("in the end %ld mark %u %s\n", (long)ring[made].status, mark[made], ring[made].error ? ring[made].error.localizedDescription.UTF8String : "no error");
    }
} return 0; }
