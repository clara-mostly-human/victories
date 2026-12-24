// w SECONDS: armed batches wait that long for the core's word; then what a look costs
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <objc/message.h>
#include <stdio.h>
#include <unistd.h>
extern int thread_selfcounts(uint32_t kind, uint64_t* to, size_t size);
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }
static uint64_t cyc(void) { uint64_t b[2]; thread_selfcounts(1, b, 16); return b[1]; }
int main(int argc, char** argv) { @autoreleasepool {
    double wait = atof(argv[1]); NSError* e = nil;
    id<MTLDevice> dev = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> q = [dev newCommandQueue];
    id<MTLLibrary> lib = [dev newLibraryWithSource:@"kernel void k(device uint* a [[buffer(0)]], uint i [[thread_position_in_grid]]) { a[i]++; }" options:nil error:&e];
    id<MTLComputePipelineState> K = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"k"] error:&e];
    id<MTLBuffer> b = [dev newBufferWithLength:4096 options:MTLResourceStorageModeShared]; uint32_t* did = b.contents;
    id<MTLSharedEvent> go = [dev newSharedEvent], done = [dev newSharedEvent];
    id<MTLCommandBuffer> cb[8];
    for (int r = 1; r <= 8; r++) { cb[r - 1] = [q commandBufferWithUnretainedReferences]; [cb[r - 1] encodeWaitForEvent:go value:r]; id<MTLComputeCommandEncoder> c = [cb[r - 1] computeCommandEncoder]; [c setBuffer:b offset:0 atIndex:0]; [c setComputePipelineState:K]; [c dispatchThreadgroups:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; [c endEncoding]; [cb[r - 1] encodeSignalEvent:done value:r]; [cb[r - 1] commit]; }
    double t9 = now(); while (now() - t9 < wait && cb[0].status != MTLCommandBufferStatusError) usleep(1000); printf("the first broke after %.2f s: %d\n", now() - t9, cb[0].status == MTLCommandBufferStatusError); double t8 = now(); while (now() - t8 < 12 && cb[0].status == MTLCommandBufferStatusError && cb[1].status != MTLCommandBufferStatusError) usleep(1000); printf("the second %.2f s later\n", now() - t8);
    for (int r = 1; r <= 8; r++) {
        double t = now(); go.signaledValue = r;
        while (done.signaledValue < r && now() - t < 3) {}
        printf("after %.0f s, batch %d: %s, %.0f us, status %d %s\n", wait, r, did[0] == r ? "done" : "NOT DONE", (now() - t) * 1e6, (int)cb[r - 1].status, cb[r - 1].error ? cb[r - 1].error.description.UTF8String : "");
    }
    volatile uint64_t s = 0; uint64_t a = cyc();
    for (int i = 0; i < 1000000; i++) s += done.signaledValue;
    uint64_t c = cyc(); for (int i = 0; i < 1000000; i++) @autoreleasepool { s += done.signaledValue; }
    uint64_t d = cyc(); SEL sel = @selector(signaledValue); uint64_t (*f)(id, SEL) = (uint64_t (*)(id, SEL))[(NSObject*)done methodForSelector:sel];
    for (int i = 0; i < 1000000; i++) s += f(done, sel);
    uint64_t g = cyc(); for (int i = 0; i < 1000000; i++) s += (uint64_t)now();
    uint64_t h = cyc();
    printf("cycles: a look %.0f, with a pool %.0f, called straight %.0f; the clock %.0f\n", (c - a) / 1e6, (d - c) / 1e6, (g - d) / 1e6, (h - g) / 1e6);
    return 0;
} }
