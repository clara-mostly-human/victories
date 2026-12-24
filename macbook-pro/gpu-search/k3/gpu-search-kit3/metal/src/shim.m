// A thin layer over Metal: compiles the kernels from source, holds the buffers, and hands the GPU a list of steps in one
// command buffer. Every kernel sees the same table of buffers, so a list needs them set once.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
@interface G : NSObject { @public id<MTLDevice> dev; id<MTLCommandQueue> q; NSMutableArray<id<MTLComputePipelineState>>* ps; NSMutableArray<id<MTLBuffer>>* b; int bound[31]; NSMutableArray<id<MTLCommandBuffer>>* out; id<MTLSharedEvent> ev; uint64_t sent, seen; NSMutableArray<id<MTLCommandBuffer>>* past; double last; } @end
@implementation G @end
typedef struct { int ps, indirect; uint32_t groups[3], threads[3], at, value; } Cmd;
void* gm_open(const char* src, const char** names, int n) {
    @autoreleasepool {
        G* g = [G new]; g->dev = MTLCreateSystemDefaultDevice(); if (!g->dev) { fprintf(stderr, "no GPU\n"); return NULL; }
        g->q = [g->dev newCommandQueue]; g->ps = [NSMutableArray new]; g->b = [NSMutableArray new]; g->out = [NSMutableArray new]; g->past = [NSMutableArray new]; g->ev = [g->dev newSharedEvent]; for (int i = 0; i < 31; i++) g->bound[i] = -1;
        MTLCompileOptions* o = [MTLCompileOptions new]; o.languageVersion = MTLLanguageVersion4_0; NSError* e = nil;
        id<MTLLibrary> l = [g->dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:o error:&e];
        if (!l) { fprintf(stderr, "%s\n", e.description.UTF8String); return NULL; }
        for (int i = 0; i < n; i++) {
            id<MTLFunction> f = [l newFunctionWithName:[NSString stringWithUTF8String:names[i]]]; if (!f) { fprintf(stderr, "no kernel %s\n", names[i]); return NULL; }
            id<MTLComputePipelineState> p = [g->dev newComputePipelineStateWithFunction:f error:&e]; if (!p) { fprintf(stderr, "%s: %s\n", names[i], e.description.UTF8String); return NULL; }
            [g->ps addObject:p];
        }
        return (__bridge_retained void*)g;
    }
}
const char* gm_name(void* p) { return ((__bridge G*)p)->dev.name.UTF8String; }
int gm_threads(void* p, int k) { return (int)((__bridge G*)p)->ps[k].maxTotalThreadsPerThreadgroup; }
// a buffer of `len` bytes, all zero; returns its number, -1 when there is no room
int gm_buffer(void* p, size_t len, int hidden) {
    G* g = (__bridge G*)p; id<MTLBuffer> b = [g->dev newBufferWithLength:len ? len : 16 options:hidden ? MTLResourceStorageModePrivate : MTLResourceStorageModeShared]; if (!b) return -1;
    [g->b addObject:b]; return (int)g->b.count - 1;
}
void* gm_ptr(void* p, int b) { return ((__bridge G*)p)->b[b].contents; }
void gm_bind(void* p, int slot, int b) { ((__bridge G*)p)->bound[slot] = b; }
// `times` times the steps `c`, handed over at once. Slot 30 holds each step's `value`; an indirect step takes its thread groups from buffer `indirect - 1` at `at`.
void gm_go(void* p, const Cmd* c, int n, int times) {
    G* g = (__bridge G*)p;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g->q commandBufferWithUnretainedReferences]; id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
        for (int i = 0; i < 30; i++) if (g->bound[i] >= 0) [e setBuffer:g->b[g->bound[i]] offset:0 atIndex:i];
        uint32_t zero = 0; [e setBytes:&zero length:4 atIndex:30]; int ps = -1; uint32_t value = 0;
        for (int t = 0; t < times; t++) for (int i = 0; i < n; i++) {
            if (c[i].ps != ps) { ps = c[i].ps; [e setComputePipelineState:g->ps[ps]]; }
            if (c[i].value != value) { value = c[i].value; [e setBytes:&value length:4 atIndex:30]; }
            MTLSize s = MTLSizeMake(c[i].threads[0], c[i].threads[1], c[i].threads[2]);
            if (c[i].indirect) [e dispatchThreadgroupsWithIndirectBuffer:g->b[c[i].indirect - 1] indirectBufferOffset:c[i].at threadsPerThreadgroup:s];
            else [e dispatchThreadgroups:MTLSizeMake(c[i].groups[0], c[i].groups[1], c[i].groups[2]) threadsPerThreadgroup:s];
        }
        [e endEncoding]; [cb encodeSignalEvent:g->ev value:++g->sent]; [cb commit]; [g->out addObject:cb];
    }
}
// 1 when the oldest hand-over still out is done (it is out no longer then), 0 when not yet, -1 when it broke. `wait`: spins until
// it is. The chip raises the event itself, which is seen sooner than the command buffer's own word.
int gm_poll(void* p, int wait) {
    G* g = (__bridge G*)p; if (!g->out.count) return 0;
    @autoreleasepool {
        for (unsigned k = 1;; k++) {
            if (g->ev.signaledValue > g->seen) { g->seen++; [g->past addObject:g->out[0]]; [g->out removeObjectAtIndex:0]; return 1; }
            if (k % 65536 == 0 && g->out[0].status == MTLCommandBufferStatusError) { fprintf(stderr, "%s\n", g->out[0].error.description.UTF8String); return -1; }
            if (!wait) return 0;
            __asm__ volatile("yield");
        }
    }
}
// seconds the chip worked on the hand-overs that `gm_poll` found done since the last call
double gm_worked(void* p) {
    G* g = (__bridge G*)p; double sum = 0;
    for (id<MTLCommandBuffer> cb in g->past) { [cb waitUntilCompleted]; double from = cb.GPUStartTime > g->last ? cb.GPUStartTime : g->last; sum += cb.GPUEndTime - from; g->last = cb.GPUEndTime; }
    [g->past removeAllObjects]; return sum;
}
// lets everything go, once all that was handed over is done
void gm_close(void* p) { G* g = (__bridge_transfer G*)p; for (id<MTLCommandBuffer> cb in g->out) [cb waitUntilCompleted]; g = nil; }
// waits for the oldest hand-over still out; when the GPU began it and when it was done (seconds, the machine's clock). -1 when it broke, 0 when none is out
int gm_wait(void* p, double* t) {
    G* g = (__bridge G*)p; if (!g->out.count) return 0; id<MTLCommandBuffer> cb = g->out[0]; [g->out removeObjectAtIndex:0]; [cb waitUntilCompleted]; g->seen++;
    if (cb.status != MTLCommandBufferStatusCompleted) { fprintf(stderr, "%s\n", cb.error.description.UTF8String); return -1; }
    t[0] = cb.GPUStartTime; t[1] = cb.GPUEndTime; return 1;
}
