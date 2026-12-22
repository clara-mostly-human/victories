// A thin C face on Metal for the Rust side: compile the kernel from source, keep shared
// (CPU and GPU see the same memory) buffers per slot, and run one batch per slot at a time.
// Several slots let the CPU fill one batch while the GPU works through another.

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <string.h>

#define NSLOTS 8
#define NBUF 13
// buffers shared by every slot: the world tables (0-3) and the shot sweeps (11)
static inline int shared_buf(int w) { return w < 4 || w == 11; }

@interface VGpu : NSObject
@property(strong) id<MTLDevice> dev;
@property(strong) id<MTLCommandQueue> queue;
@property(strong) id<MTLComputePipelineState> pso;
@end

@implementation VGpu {
  @public
    id<MTLBuffer> bufs[NSLOTS][NBUF];
    id<MTLCommandBuffer> pending[NSLOTS];
    uint32_t tg;
}
@end

static void put_err(char* err, size_t len, NSString* s) {
    if (!err || len == 0) return;
    const char* c = [s UTF8String];
    strncpy(err, c ? c : "?", len - 1);
    err[len - 1] = 0;
}

void* vgpu_open(const char* src, const char* entry, uint32_t tg, char* err, size_t errlen) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        if (!dev) {
            put_err(err, errlen, @"no Metal device");
            return NULL;
        }
        NSError* e = nil;
        MTLCompileOptions* opts = [MTLCompileOptions new];
        opts.mathMode = MTLMathModeSafe;
        id<MTLLibrary> lib = [dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:opts error:&e];
        if (!lib) {
            put_err(err, errlen, e ? [e description] : @"compile failed");
            return NULL;
        }
        id<MTLFunction> fn = [lib newFunctionWithName:[NSString stringWithUTF8String:entry]];
        if (!fn) {
            put_err(err, errlen, @"kernel not found");
            return NULL;
        }
        id<MTLComputePipelineState> pso = [dev newComputePipelineStateWithFunction:fn error:&e];
        if (!pso) {
            put_err(err, errlen, e ? [e description] : @"pipeline failed");
            return NULL;
        }
        VGpu* g = [VGpu new];
        g.dev = dev;
        g.queue = [dev newCommandQueue];
        g.pso = pso;
        uint32_t maxt = (uint32_t)pso.maxTotalThreadsPerThreadgroup;
        g->tg = tg == 0 ? 64 : tg;
        if (g->tg > maxt) g->tg = maxt;
        return (__bridge_retained void*)g;
    }
}

void vgpu_close(void* p) {
    if (!p) return;
    VGpu* g = (__bridge_transfer VGpu*)p;
    for (int s = 0; s < NSLOTS; s++) {
        if (g->pending[s]) [g->pending[s] waitUntilCompleted];
    }
    g = nil;
}

// name of the device, threadgroup size in use, the most the kernel allows, and its execution width
void vgpu_info(void* p, char* name, size_t len, uint32_t* info) {
    VGpu* g = (__bridge VGpu*)p;
    put_err(name, len, g.dev.name);
    info[0] = g->tg;
    info[1] = (uint32_t)g.pso.maxTotalThreadsPerThreadgroup;
    info[2] = (uint32_t)g.pso.threadExecutionWidth;
    info[3] = (uint32_t)g.pso.staticThreadgroupMemoryLength;
}

// The buffer `which` of `slot`, at least `bytes` long; its old content is kept when it grows.
// Buffers 0 to 3 (rules, walls, blocked steps, sight) are shared by every slot.
void* vgpu_buf(void* p, int slot, int which, size_t bytes) {
    VGpu* g = (__bridge VGpu*)p;
    if (slot < 0 || slot >= NSLOTS || which < 0 || which >= NBUF) return NULL;
    if (shared_buf(which)) slot = 0;
    if (bytes < 16) bytes = 16;
    id<MTLBuffer> b = g->bufs[slot][which];
    if (!b || b.length < bytes) {
        size_t cap = b ? b.length : 0;
        size_t want = cap * 2 > bytes ? cap * 2 : bytes;
        id<MTLBuffer> nb = [g.dev newBufferWithLength:want options:MTLResourceStorageModeShared];
        if (!nb) return NULL;
        if (b) memcpy(nb.contents, b.contents, b.length);
        g->bufs[slot][which] = nb;
        b = nb;
    }
    return b.contents;
}

int vgpu_commit(void* p, int slot, uint32_t n, uint32_t mode) {
    VGpu* g = (__bridge VGpu*)p;
    if (slot < 0 || slot >= NSLOTS || g->pending[slot]) return -1;
    if (n == 0) return 0;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g.queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
        [enc setComputePipelineState:g.pso];
        for (int w = 0; w < NBUF; w++) {
            if (w == 9 || w == 10) continue;
            int s = shared_buf(w) ? 0 : slot;
            id<MTLBuffer> b = g->bufs[s][w];
            if (!b) {
                vgpu_buf(p, slot, w, 16);
                b = g->bufs[s][w];
            }
            [enc setBuffer:b offset:0 atIndex:w];
        }
        [enc setBytes:&n length:4 atIndex:9];
        [enc setBytes:&mode length:4 atIndex:10];
        [enc dispatchThreads:MTLSizeMake(n, 1, 1) threadsPerThreadgroup:MTLSizeMake(g->tg, 1, 1)];
        [enc endEncoding];
        [cb commit];
        g->pending[slot] = cb;
    }
    return 0;
}

// 1 when the slot has no batch on the GPU or its batch has ended (no waiting).
int vgpu_ready(void* p, int slot) {
    VGpu* g = (__bridge VGpu*)p;
    if (slot < 0 || slot >= NSLOTS) return 1;
    id<MTLCommandBuffer> cb = g->pending[slot];
    if (!cb) return 1;
    MTLCommandBufferStatus st = cb.status;
    return st == MTLCommandBufferStatusCompleted || st == MTLCommandBufferStatusError;
}

// Waits for the slot's batch. Returns 0 when it ran, else an error; gpu_ms is the GPU's own time.
int vgpu_wait(void* p, int slot, double* gpu_ms) {
    VGpu* g = (__bridge VGpu*)p;
    if (slot < 0 || slot >= NSLOTS) return -1;
    id<MTLCommandBuffer> cb = g->pending[slot];
    if (!cb) {
        if (gpu_ms) *gpu_ms = 0;
        return 0;
    }
    [cb waitUntilCompleted];
    g->pending[slot] = nil;
    if (gpu_ms) *gpu_ms = (cb.GPUEndTime - cb.GPUStartTime) * 1000.0;
    return cb.status == MTLCommandBufferStatusCompleted ? 0 : (int)cb.status + 100;
}
