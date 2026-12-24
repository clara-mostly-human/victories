// Does a hand-over on one queue wait for an earlier one on another queue that touches the same tracked buffer, while that one waits for an event?
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }
int main(void) {
    id<MTLDevice> d = MTLCreateSystemDefaultDevice();
    NSError* e = nil;
    id<MTLLibrary> l = [d newLibraryWithSource:@"kernel void add(device atomic_uint* a [[buffer(0)]]) { atomic_fetch_add_explicit(a, 1, metal::memory_order_relaxed); }" options:nil error:&e];
    if (!l) l = [d newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal; kernel void add(device atomic_uint* a [[buffer(0)]]) { atomic_fetch_add_explicit(a, 1, memory_order_relaxed); }" options:nil error:&e];
    id<MTLComputePipelineState> k = [d newComputePipelineStateWithFunction:[l newFunctionWithName:@"add"] error:&e];
    for (int tracked = 1; tracked >= 0; tracked--) for (int round = 0; round < 3; round++) @autoreleasepool {
        id<MTLCommandQueue> q1 = [d newCommandQueue], q2 = [d newCommandQueue];
        id<MTLBuffer> b = [d newBufferWithLength:4096 options:tracked ? MTLResourceHazardTrackingModeTracked : MTLResourceHazardTrackingModeUntracked];
        id<MTLSharedEvent> ev = [d newSharedEvent];
        id<MTLCommandBuffer> (^make)(id<MTLCommandQueue>, bool) = ^(id<MTLCommandQueue> q, bool wait) {
            id<MTLCommandBuffer> c = [q commandBufferWithUnretainedReferences];
            if (wait) [c encodeWaitForEvent:ev value:1];
            id<MTLComputeCommandEncoder> en = [c computeCommandEncoder];
            [en setComputePipelineState:k];
            [en setBuffer:b offset:0 atIndex:0];
            [en dispatchThreadgroups:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)];
            [en endEncoding];
            [c commit];
            return c;
        };
        id<MTLCommandBuffer> late = make(q2, true);
        double t = now();
        id<MTLCommandBuffer> next = make(q1, false);
        while (next.status < MTLCommandBufferStatusCompleted && now() - t < 0.4) usleep(500);
        double took = now() - t;
        bool done = next.status >= MTLCommandBufferStatusCompleted;
        ev.signaledValue = 1;
        [late waitUntilCompleted];
        [next waitUntilCompleted];
        printf("%s: the hand-over behind the waiting one %s (%.1f ms)\n", tracked ? "tracked" : "untracked", done ? "ran at once" : "WAITED until the event", took * 1e3);
    }
}
