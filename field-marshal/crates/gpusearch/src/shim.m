// A thin layer over Metal: compiles the kernels from source, holds the buffers, and hands the GPU a list of steps in one command buffer. Every kernel sees the
// same table of buffers, so a list needs them set once. Metal sees that all hand-overs touch the same buffers, and runs them one after another: with two
// out the second one is there when the first ends.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define PLACES 4

typedef struct {
    int kernel;
    uint32_t groups[3], threads[3], value;
} Cmd;
@interface Search : NSObject {
@public
    id<MTLDevice> dev;
    id<MTLCommandQueue> queue;
    id<MTLResidencySet> set;                      // all the buffers: what the GPU is to have at hand
    NSMutableArray<id<MTLComputePipelineState>>* kernels;
    NSMutableArray<id<MTLBuffer>>* buffers;
    int bound[30];                                // the buffer in each slot, -1 none
    size_t stride[30];                            // the bytes from one place's part of it to the next's
    NSMutableArray<id<MTLCommandBuffer>>* out;    // handed over and not seen back yet, the oldest first
    int places[PLACES];                           // theirs
    id<MTLCommandBuffer> seen;                    // the last one that came back
    id<MTLSharedEvent> events[PLACES];            // raised by the GPU itself after each hand-over, which is seen sooner than
    uint64_t sent[PLACES];                        // the command buffer's own word; what it is raised to by the last
    id<MTLCommandQueue> beside;                   // for `gm_beat`: its last hand-over, and when that was
    id<MTLBuffer> waste;
    id<MTLCommandBuffer> beat;
    double beaten;
}
@end
@implementation Search
@end

static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }

// whether there is a GPU at all
int gm_there(void) { @autoreleasepool { return MTLCreateSystemDefaultDevice() != nil; } }
void* gm_open(const char* src, const char** names, int n) {
    @autoreleasepool {
        Search* g = [Search new];
        g->dev = MTLCreateSystemDefaultDevice();
        if (!g->dev) return NULL;
        g->queue = [g->dev newCommandQueue];
        NSError* e = nil;
        g->set = [g->dev newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e];
        if (!g->set) {
            fprintf(stderr, "gpu search: %s\n", e.description.UTF8String);
            return NULL;
        }
        [g->queue addResidencySet:g->set];
        g->beside = [g->dev newCommandQueue];
        [g->beside addResidencySet:g->set];
        g->waste = [g->dev newBufferWithLength:256 options:MTLResourceStorageModePrivate | MTLResourceHazardTrackingModeUntracked];
        [g->set addAllocation:g->waste];
        for (int i = 0; i < PLACES; i++) g->events[i] = [g->dev newSharedEvent];
        g->kernels = [NSMutableArray new];
        g->buffers = [NSMutableArray new];
        g->out = [NSMutableArray new];
        for (int i = 0; i < 30; i++) g->bound[i] = -1;
        MTLCompileOptions* o = [MTLCompileOptions new];
        o.languageVersion = MTLLanguageVersion4_0;
        id<MTLLibrary> l = [g->dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:o error:&e];
        if (!l) {
            fprintf(stderr, "gpu search: %s\n", e.description.UTF8String);
            return NULL;
        }
        for (int i = 0; i < n; i++) {
            id<MTLFunction> f = [l newFunctionWithName:[NSString stringWithUTF8String:names[i]]];
            id<MTLComputePipelineState> p = f ? [g->dev newComputePipelineStateWithFunction:f error:&e] : nil;
            if (!p) {
                fprintf(stderr, "gpu search: %s: %s\n", names[i], f ? e.description.UTF8String : "not there");
                return NULL;
            }
            [g->kernels addObject:p];
        }
        return (__bridge_retained void*)g;
    }
}
// lets everything go, once all that was handed over is done
void gm_close(void* p) {
    Search* g = (__bridge_transfer Search*)p;
    for (id<MTLCommandBuffer> cb in g->out) [cb waitUntilCompleted];
    [g->beat waitUntilCompleted];
    g = nil;
}
// a buffer of `len` bytes, all zero, that only the GPU sees when `hidden`; returns its number, -1 when there is no room
int gm_buffer(void* p, size_t len, int hidden) {
    Search* g = (__bridge Search*)p;
    id<MTLBuffer> b = [g->dev newBufferWithLength:len ? len : 16 options:(hidden ? MTLResourceStorageModePrivate : MTLResourceStorageModeShared) | MTLResourceHazardTrackingModeTracked];
    if (!b) return -1;
    [g->set addAllocation:b];
    [g->buffers addObject:b];
    return (int)g->buffers.count - 1;
}
void* gm_ptr(void* p, int b) { return ((__bridge Search*)p)->buffers[b].contents; }
void gm_bind(void* p, int slot, int b) { ((__bridge Search*)p)->bound[slot] = b; }
// the kernels of place k see the buffer in this slot from `bytes` * k on
void gm_stride(void* p, int slot, size_t bytes) { ((__bridge Search*)p)->stride[slot] = bytes; }
// binds buffer `b` of one to a slot of another
void gm_lend(void* from, int b, void* to, int slot) {
    Search* g = (__bridge Search*)to;
    [g->set addAllocation:((__bridge Search*)from)->buffers[b]];
    [g->buffers addObject:((__bridge Search*)from)->buffers[b]];
    g->bound[slot] = (int)g->buffers.count - 1;
}
// All the buffers are made ready for the GPU, which else happens at the first hand-over and takes long for a large store. They
// do not stay ready by themselves while nothing is handed over: this is to be called again now and then.
void gm_ready(void* p) {
    Search* g = (__bridge Search*)p;
    [g->set commit];
    [g->set requestResidency];
}
// the steps, one after another, as one encoder's work
static void encode(Search* g, id<MTLCommandBuffer> cb, const Cmd* c, int n, int place) {
    id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
    for (int i = 0; i < 30; i++)
        if (g->bound[i] >= 0) [e setBuffer:g->buffers[g->bound[i]] offset:g->stride[i] * place atIndex:i];
    for (int i = 0; i < n; i++) {
        if (i == 0 || c[i].value != c[i - 1].value) [e setBytes:&c[i].value length:4 atIndex:30];
        [e setComputePipelineState:g->kernels[c[i].kernel]];
        [e dispatchThreadgroups:MTLSizeMake(c[i].groups[0], c[i].groups[1], c[i].groups[2]) threadsPerThreadgroup:MTLSizeMake(c[i].threads[0], c[i].threads[1], c[i].threads[2])];
    }
    [e endEncoding];
}
// hands the steps over, one after another; nothing else is out in that place
void gm_go(void* p, const Cmd* c, int n, int place) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
        encode(g, cb, c, n, place);
        [cb encodeSignalEvent:g->events[place] value:++g->sent[place]];
        [cb commit];
        g->places[g->out.count] = place;
        [g->out addObject:cb];
    }
}
// To be called now and then while nothing else is asked of the GPU: next to no work, but it needs all the buffers at hand, as
// the batches do. It is not waited for. Returns how long the last one took to come to the GPU, in seconds, 0 when it still is
// not there, -1 when it broke.
double gm_beat(void* p, int kernel) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        if (g->beat && g->beat.status < MTLCommandBufferStatusCompleted) return 0;
        if (g->beat.status == MTLCommandBufferStatusError) {
            fprintf(stderr, "gpu search: %s\n", g->beat.error.description.UTF8String);
            g->beat = nil;
            return -1;
        }
        double took = g->beat ? g->beat.GPUStartTime - g->beaten : 0;
        g->beaten = now();
        g->beat = [g->beside commandBufferWithUnretainedReferences];
        id<MTLComputeCommandEncoder> e = [g->beat computeCommandEncoder];
        [e setComputePipelineState:g->kernels[kernel]];
        [e setBuffer:g->waste offset:0 atIndex:0];
        [e dispatchThreadgroups:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
        [e endEncoding];
        [g->beat commit];
        return took;
    }
}
// the oldest is out no longer; 1, or -1 when it broke
static int back(Search* g) {
    id<MTLCommandBuffer> cb = g->out[0];
    [g->out removeObjectAtIndex:0];
    for (NSUInteger i = 0; i < g->out.count; i++) g->places[i] = g->places[i + 1];
    if (cb.status == MTLCommandBufferStatusError) {
        fprintf(stderr, "gpu search: %s\n", cb.error.description.UTF8String);
        return -1;
    }
    g->seen = cb;
    return 1;
}
// The last one that came back has `did` of its `of` lists: what Metal says of it, on stderr. (Its event may be seen before its
// state says how it ended.)
void gm_why(void* p, unsigned did, unsigned of) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = g->seen;
        for (double from = now(); cb.status < MTLCommandBufferStatusCompleted && now() < from + 5e-3;) __asm__ volatile("yield");
        fprintf(stderr, "gpu search: a batch came back with %u of its %u lists: state %ld, %.0f us of work, %s\n", did, of, (long)cb.status,
                (cb.GPUEndTime - cb.GPUStartTime) * 1e6, cb.error ? cb.error.description.UTF8String : "no error");
    }
}
// New queues after one that broke, in case Metal takes no more work from the old ones (its error for that: "ignored for causing
// prior errors"). 0: something is still out, or there are none.
int gm_anew(void* p) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        if (g->out.count) return 0;
        id<MTLCommandQueue> queue = [g->dev newCommandQueue], beside = [g->dev newCommandQueue];
        if (!queue || !beside) return 0;
        [queue addResidencySet:g->set];
        [beside addResidencySet:g->set];
        [g->set requestResidency];
        g->queue = queue;
        g->beside = beside;
        g->beat = nil;
        return 1;
    }
}
// 1 when the oldest hand-over still out is done (it is out no longer then), 0 when not yet or when none is out, -1 when it
// broke, -2 when it was not done within `wait` seconds, or within `cold` while it is not with the GPU yet. It spins for that
// long, 0 looks once.
int gm_poll(void* p, double wait, double cold) {
    Search* g = (__bridge Search*)p;
    if (!g->out.count) return 0;
    @autoreleasepool {
        double from = 0, came = 0;
        id<MTLSharedEvent> event = g->events[g->places[0]];
        uint64_t want = g->sent[g->places[0]];
        for (unsigned k = 1;; k++) {
            // The clock first, then how the batch stands, and its event last: another program may hold this thread up at any point, and a batch
            // that ended meanwhile is not lost. One that is done counts as such even if its event never says so.
            bool look = k % 4096 == 0;
            double t = look ? now() : 0;
            MTLCommandBufferStatus s = look ? g->out[0].status : MTLCommandBufferStatusNotEnqueued;
            if (event.signaledValue >= want || s >= MTLCommandBufferStatusCompleted) {
                double took = from == 0 ? 0 : now() - from;
                if (took > 0.02) fprintf(stderr, "gpu search: a batch took %.0f ms, %.0f of them before it was with the GPU\n", took * 1e3, came * 1e3);
                return back(g);
            }
            if (wait <= 0) return 0;
            if (look) {
                if (from == 0) from = t;
                bool there = s >= MTLCommandBufferStatusScheduled;
                if (!there) came = t - from;
                if (t - from > (there ? came + wait : fmax(wait, cold))) {
                    fprintf(stderr, "gpu search: no answer in %.0f ms; %s\n", (t - from) * 1e3,
                            there ? "the batch is with the GPU, which works on it or on others' work" : "the batch is not with the GPU yet (its memory is being made ready)");
                    return -2;
                }
            }
            __asm__ volatile("yield");
        }
    }
}
// For a test: the event of the last hand-over in that place never says that it is done.
void gm_mute(void* p, int place) { ((__bridge Search*)p)->sent[place]++; }
// how many hand-overs are still out, after a loss: the ones that ended since then, well or not, are dropped
int gm_out(void* p) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        while (g->out.count && g->out[0].status >= MTLCommandBufferStatusCompleted) back(g);
        return (int)g->out.count;
    }
}
#include "nine.m"
