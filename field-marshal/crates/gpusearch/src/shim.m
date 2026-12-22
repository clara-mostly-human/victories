// A thin layer over Metal: compiles the kernels from source, holds the buffers, and hands the GPU a list of steps in one
// command buffer. Every kernel sees the same table of buffers, so a list needs them set once.
// Metal sees that all hand-overs touch the same buffers, and runs them one after another: with two out the second one is
// there when the first ends, and the GPU never stands still. With GPUSEARCH_SIDE set Metal does not look, and two that are out
// run side by side (that they do not disturb each other is the caller's part: each has a place of its own in the buffers it
// writes). They then end together too, and the GPU stands still until the core has dealt with both: on an M1 Max that took more
// than half of the lines with two out (236k a move v 656k), and nothing with three.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#define PLACES 8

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
    NSMutableArray<id<MTLCommandBuffer>>* past;   // back since `gm_worked` was last asked
    id<MTLSharedEvent> events[PLACES];            // raised by the GPU itself after each hand-over, which is seen sooner than
    uint64_t sent[PLACES];                        // the command buffer's own word; what it is raised to by the last
    double last;
    id<MTLCommandQueue> beside;                   // for `gm_spin`: its hand-overs still out, and rounds for the next one
    NSMutableArray<id<MTLCommandBuffer>>* spins;
    id<MTLBuffer> waste;
    uint32_t rounds;
    id<MTLCommandBuffer> beat;                    // the last one of `gm_beat`, and when it was handed over
    double beaten;
}
@end
@implementation Search
@end

typedef struct {
    int kernel;
    uint32_t groups[3], threads[3], value;
} Cmd;

static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }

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
        g->spins = [NSMutableArray new];
        g->rounds = 100000;
        for (int i = 0; i < PLACES; i++) g->events[i] = [g->dev newSharedEvent];
        g->kernels = [NSMutableArray new];
        g->buffers = [NSMutableArray new];
        g->out = [NSMutableArray new];
        g->past = [NSMutableArray new];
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
    for (id<MTLCommandBuffer> cb in g->spins) [cb waitUntilCompleted];
    [g->beat waitUntilCompleted];
    g = nil;
}
// a buffer of `len` bytes, all zero, that only the GPU sees when `hidden`; returns its number, -1 when there is no room
int gm_buffer(void* p, size_t len, int hidden) {
    Search* g = (__bridge Search*)p;
    id<MTLBuffer> b = [g->dev newBufferWithLength:len ? len : 16 options:(hidden ? MTLResourceStorageModePrivate : MTLResourceStorageModeShared) | (getenv("GPUSEARCH_SIDE") ? MTLResourceHazardTrackingModeUntracked : MTLResourceHazardTrackingModeTracked)];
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
// For measuring, with nothing out: the steps handed over in place 0 and waited for. t: seconds to write the hand-over down, to
// commit it, from there to its start on the GPU, its work, from its end until the core knows; and from the core's word to
// knowing. With `armed` the GPU has the hand-over 0.3 ms before and waits for the core's word.
int gm_trip(void* p, const Cmd* c, int n, int armed, double* t) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        id<MTLSharedEvent> go = g->events[PLACES - 1], done = g->events[0];
        double t0 = now();
        id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
        if (armed) [cb encodeWaitForEvent:go value:++g->sent[PLACES - 1]];
        encode(g, cb, c, n, 0);
        [cb encodeSignalEvent:done value:++g->sent[0]];
        double t1 = now();
        [cb commit];
        double t2 = now(), said = t0;
        if (armed) {
            while (now() < t2 + 3e-4) __asm__ volatile("yield");
            said = now();
            go.signaledValue = g->sent[PLACES - 1];
        }
        while (done.signaledValue < g->sent[0]) {
            if (now() > said + 1) return -1;
            __asm__ volatile("yield");
        }
        double seen = now();
        [cb waitUntilCompleted];
        t[0] = t1 - t0;
        t[1] = t2 - t1;
        t[2] = cb.GPUStartTime - (armed ? said : t2);
        t[3] = cb.GPUEndTime - cb.GPUStartTime;
        t[4] = seen - cb.GPUEndTime;
        t[5] = seen - said;
        return 1;
    }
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
// a piece of work of `rounds` for the queue beside the batches'
static id<MTLCommandBuffer> spin(Search* g, int kernel, uint32_t rounds) {
    id<MTLCommandBuffer> cb = [g->beside commandBufferWithUnretainedReferences];
    id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
    [e setComputePipelineState:g->kernels[kernel]];
    [e setBuffer:g->waste offset:0 atIndex:0];
    [e setBytes:&rounds length:4 atIndex:30];
    [e dispatchThreadgroups:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
    [e endEncoding];
    [cb commit];
    return cb;
}
// To be called now and then while nothing else is asked of the GPU: next to no work, but it needs all the buffers at hand, as
// the batches do. It is not waited for. Returns how long the last one took to come to the GPU, in seconds, 0 when it still is
// not there.
double gm_beat(void* p, int kernel) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        if (g->beat && g->beat.status < MTLCommandBufferStatusCompleted) return 0;
        double took = g->beat ? g->beat.GPUStartTime - g->beaten : 0;
        g->beaten = now();
        g->beat = spin(g, kernel, 1);
        return took;
    }
}
// Keeps one SIMD group of the GPU at work beside the batches, to be called at every hand-over. macOS gives a GPU that is asked
// for short pieces of work with gaps between them a low clock, and one that always has something running the full one. A spin
// lasts 2 ms and no more than two are out, so it ends by itself within 4 ms of the last hand-over, whatever became of the caller.
void gm_spin(void* p, int kernel) {
    Search* g = (__bridge Search*)p;
    const double want = 0.002;
    @autoreleasepool {
        while (g->spins.count && g->spins[0].status >= MTLCommandBufferStatusCompleted) {
            double took = g->spins[0].GPUEndTime - g->spins[0].GPUStartTime;
            if (took > 0) g->rounds = (uint32_t)fmin(fmax(g->rounds * fmin(fmax(want / took, 0.25), 4.0), 1000.0), 1e8);
            [g->spins removeObjectAtIndex:0];
        }
        while (g->spins.count < 2) [g->spins addObject:spin(g, kernel, g->rounds)];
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
    [g->past addObject:cb];
    return 1;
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
            if (event.signaledValue >= want) {
                double t = from == 0 ? 0 : now() - from;
                if (t > 0.02) fprintf(stderr, "gpu search: a batch took %.0f ms, %.0f of them before it was with the GPU\n", t * 1e3, came * 1e3);
                return back(g);
            }
            if (wait <= 0) return 0;
            if (k % 4096 == 0) {
                MTLCommandBufferStatus s = g->out[0].status;
                if (s == MTLCommandBufferStatusError) return back(g);
                double t = now();
                if (from == 0) from = t;
                bool there = s >= MTLCommandBufferStatusScheduled;
                if (!there) came = t - from;
                if (t - from > (there ? came + wait : fmax(wait, cold))) {
                    fprintf(stderr, "gpu search: no answer in %.0f ms; %s\n", (t - from) * 1e3,
                            s < MTLCommandBufferStatusScheduled ? "the batch is not with the GPU yet (its memory is being made ready)"
                            : s == MTLCommandBufferStatusScheduled ? "the batch is with the GPU, which works on it or on others' work" : "the batch is done, but nobody said so");
                    return -2;
                }
            }
            __asm__ volatile("yield");
        }
    }
}
// how many hand-overs are still out, after a loss: the ones that ended since then, well or not, are dropped
int gm_out(void* p) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        while (g->out.count && g->out[0].status >= MTLCommandBufferStatusCompleted) back(g);
        [g->past removeAllObjects];
        return (int)g->out.count;
    }
}
// seconds the GPU worked on the hand-overs that came back since the last call
double gm_worked(void* p) {
    Search* g = (__bridge Search*)p;
    double sum = 0;
    @autoreleasepool {
        for (id<MTLCommandBuffer> cb in g->past) {
            [cb waitUntilCompleted];
            double from = cb.GPUStartTime > g->last ? cb.GPUStartTime : g->last;
            if (cb.GPUEndTime <= from) continue;
            sum += cb.GPUEndTime - from;
            g->last = cb.GPUEndTime;
        }
        [g->past removeAllObjects];
    }
    return sum;
}
