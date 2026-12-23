// A thin C face on Metal: kernels compiled from source, buffers that the CPU and the GPU see alike, and a list of runs sent
// to the GPU as one piece, each run after the one before.

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <string.h>

#define NBUF 53
#define NKERNELS 128
#define NARGS 25

typedef struct {
    uint32_t kernel;
    uint32_t bufs[NARGS];   // at index 0.. (0xFFFFFFFF: none)
    uint32_t from[NARGS];   // from which byte on
    uint32_t consts[12];     // at index 30
    uint32_t grid[3];       // threads; with `by` a buffer: how many groups stand there at byte grid[0]
    uint32_t group;         // threads in a group
    uint32_t by;            // 0xFFFFFFFF, or the buffer with the number of groups
    uint32_t alone;         // does not have to wait for the run before
} MgRun;

@interface Mg : NSObject {
  @public
    id<MTLDevice> dev;
    id<MTLCommandQueue> queue;
    id<MTLLibrary> lib;
    id<MTLComputePipelineState> pso[NKERNELS];
    id<MTLBuffer> bufs[NBUF];
    int kernels;
}
@end
@implementation Mg
@end

static void put_err(char* err, size_t len, NSString* s) {
    if (!err || len == 0) return;
    const char* c = [s UTF8String];
    strncpy(err, c ? c : "?", len - 1);
    err[len - 1] = 0;
}

void* mg_open(const char* src, char* err, size_t errlen) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        if (!dev) {
            put_err(err, errlen, @"no Metal device");
            return NULL;
        }
        NSError* e = nil;
        MTLCompileOptions* opts = [MTLCompileOptions new];
        id<MTLLibrary> lib = [dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:opts error:&e];
        if (!lib) {
            put_err(err, errlen, e ? [e description] : @"compile failed");
            return NULL;
        }
        Mg* g = [Mg new];
        g->dev = dev;
        g->queue = [dev newCommandQueue];
        g->lib = lib;
        return (__bridge_retained void*)g;
    }
}

void mg_close(void* p) {
    if (p) (void)(__bridge_transfer Mg*)p;
}

// The kernel `name` with its constants set.
int mg_kernel(void* p, const char* name, uint32_t c0, uint32_t c1, uint32_t c2, char* err, size_t errlen) {
    Mg* g = (__bridge Mg*)p;
    @autoreleasepool {
        MTLFunctionConstantValues* c = [MTLFunctionConstantValues new];
        [c setConstantValue:&c0 type:MTLDataTypeUInt atIndex:0];
        [c setConstantValue:&c1 type:MTLDataTypeUInt atIndex:1];
        const bool on = c2 & 1, pads = c2 >> 1 & 1;
        [c setConstantValue:&on type:MTLDataTypeBool atIndex:2];
        [c setConstantValue:&pads type:MTLDataTypeBool atIndex:3];
        NSError* e = nil;
        id<MTLFunction> fn = [g->lib newFunctionWithName:[NSString stringWithUTF8String:name] constantValues:c error:&e];
        if (!fn || g->kernels == NKERNELS) {
            put_err(err, errlen, e ? [e description] : @"kernel not found");
            return -1;
        }
        id<MTLComputePipelineState> pso = [g->dev newComputePipelineStateWithFunction:fn error:&e];
        if (!pso) {
            put_err(err, errlen, e ? [e description] : @"pipeline failed");
            return -1;
        }
        g->pso[g->kernels] = pso;
        return g->kernels++;
    }
}

// The buffer `which` with `bytes` bytes, new and zeroed when it was not that long.
void* mg_buf(void* p, int which, size_t bytes) {
    Mg* g = (__bridge Mg*)p;
    if (which < 0 || which >= NBUF) return NULL;
    if (bytes < 16) bytes = 16;
    if (!g->bufs[which] || g->bufs[which].length < bytes) {
        g->bufs[which] = [g->dev newBufferWithLength:bytes options:MTLResourceStorageModeShared];
    }
    return g->bufs[which].contents;
}

// 0, and how long the GPU worked on it; else -1 and why.
int mg_run(void* p, const MgRun* runs, int n, double* gpu_ms, char* err, size_t errlen) {
    Mg* g = (__bridge Mg*)p;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
        id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoderWithDispatchType:MTLDispatchTypeConcurrent];
        for (int i = 0; i < n; i++) {
            const MgRun* r = runs + i;
            if (i > 0 && !r->alone) [enc memoryBarrierWithScope:MTLBarrierScopeBuffers];
            id<MTLComputePipelineState> pso = g->pso[r->kernel];
            [enc setComputePipelineState:pso];
            for (int b = 0; b < NARGS; b++) {
                if (r->bufs[b] != 0xFFFFFFFF) [enc setBuffer:g->bufs[r->bufs[b]] offset:r->from[b] atIndex:b];
            }
            [enc setBytes:r->consts length:sizeof r->consts atIndex:30];
            const MTLSize group = MTLSizeMake(r->group, 1, 1);
            if (r->by != 0xFFFFFFFF) {
                [enc dispatchThreadgroupsWithIndirectBuffer:g->bufs[r->by] indirectBufferOffset:r->grid[0] threadsPerThreadgroup:group];
            } else {
                [enc dispatchThreads:MTLSizeMake(r->grid[0], r->grid[1], r->grid[2]) threadsPerThreadgroup:group];
            }
        }
        [enc endEncoding];
        [cb commit];
        [cb waitUntilCompleted];
        if (cb.status != MTLCommandBufferStatusCompleted) {
            put_err(err, errlen, cb.error ? [cb.error description] : @"the GPU did not finish");
            return -1;
        }
        *gpu_ms = (cb.GPUEndTime - cb.GPUStartTime) * 1e3;
        return 0;
    }
}
