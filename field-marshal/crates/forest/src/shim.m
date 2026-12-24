// A thin layer over Metal for `metal.rs`: the kernels, compiled from source, the buffers, and a queue for each stream.
// Metal looks after nothing that streams share: no two of them touch the same tree. A stream's own memory it does look after, and
// so runs the hand-overs of one stream one after another, while those of two streams overlap.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define SLOTS 31

@interface Chip : NSObject {
@public
    id<MTLDevice> dev;
    id<MTLResidencySet> set;  // all the buffers: what the GPU is to have at hand
    NSMutableArray<id<MTLComputePipelineState>>* kernels;
    NSMutableArray<id<MTLBuffer>>* buffers;
}
@end
@implementation Chip
@end

@interface Line : NSObject {
@public
    Chip* chip;
    id<MTLCommandQueue> queue;
    int bound[SLOTS];                           // the buffer in each slot, -1 none
    size_t from[SLOTS];                         // and where in it the kernels begin
    NSMutableArray<id<MTLCommandBuffer>>* out;  // handed over and not seen back yet, the oldest first
    double worked, last;                        // seconds that the GPU was busy with them, and when that ended
}
@end
@implementation Line
@end

void* fm_open(const char* src, const char** names, int n) {
    @autoreleasepool {
        Chip* g = [Chip new];
        g->dev = MTLCreateSystemDefaultDevice();
        if (!g->dev) return NULL;
        NSError* e = nil;
        g->set = [g->dev newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e];
        g->kernels = [NSMutableArray new];
        g->buffers = [NSMutableArray new];
        MTLCompileOptions* o = [MTLCompileOptions new];
        o.languageVersion = MTLLanguageVersion4_0;
        id<MTLLibrary> l = g->set ? [g->dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:o error:&e] : nil;
        if (!l) {
            fprintf(stderr, "forest: %s\n", e.description.UTF8String);
            return NULL;
        }
        for (int i = 0; i < n; i++) {
            id<MTLFunction> f = [l newFunctionWithName:[NSString stringWithUTF8String:names[i]]];
            id<MTLComputePipelineState> p = f ? [g->dev newComputePipelineStateWithFunction:f error:&e] : nil;
            if (!p || p.threadExecutionWidth != 32) {
                fprintf(stderr, "forest: %s: %s\n", names[i], !f ? "not there" : !p ? e.description.UTF8String : "its SIMD groups are not 32 wide");
                return NULL;
            }
            [g->kernels addObject:p];
        }
        return (__bridge_retained void*)g;
    }
}
// a buffer of `len` bytes, that only the GPU sees when `hidden`; `one`: only one stream uses it. Returns its number, -1 when there is no room
int fm_buffer(void* p, size_t len, int hidden, int one) {
    Chip* g = (__bridge Chip*)p;
    id<MTLBuffer> b = [g->dev newBufferWithLength:len ? len : 16 options:(hidden ? MTLResourceStorageModePrivate : MTLResourceStorageModeShared) | (one ? MTLResourceHazardTrackingModeTracked : MTLResourceHazardTrackingModeUntracked)];
    if (!b) return -1;
    [g->set addAllocation:b];
    [g->buffers addObject:b];
    return (int)g->buffers.count - 1;
}
void* fm_ptr(void* p, int b) { return ((__bridge Chip*)p)->buffers[b].contents; }
// All the buffers there are now are made ready for the GPU.
void fm_ready(void* p) {
    Chip* g = (__bridge Chip*)p;
    [g->set commit];
    [g->set requestResidency];
}
// bytes the GPU is fit to hold at once
uint64_t fm_room(void* p) { return ((__bridge Chip*)p)->dev.recommendedMaxWorkingSetSize; }
void* fm_line(void* p) {
    Line* q = [Line new];
    q->chip = (__bridge Chip*)p;
    q->queue = [q->chip->dev newCommandQueue];
    [q->queue addResidencySet:q->chip->set];
    q->out = [NSMutableArray new];
    for (int i = 0; i < SLOTS; i++) q->bound[i] = -1;
    return (__bridge_retained void*)q;
}
void fm_bind(void* p, int slot, int b, size_t from) {
    Line* q = (__bridge Line*)p;
    q->bound[slot] = b;
    q->from[slot] = from;
}
// The steps one after another in one encoder. A step's number of thread groups is in buffer `counts` at `args`, where the steps before it
// wrote it, or, with `args` below 0, in `groups`. Every kernel sees its wave's `asks` in slot 30.
// Of the buffers in `of_net` it sees what comes `from` bytes further on: a network's own part of what is new and of which views those are, of the weights and the
// biases, and of what each layer makes.
#define OF_NET 7
static const int of_net[OF_NET] = {12, 13, 25, 26, 27, 28, 29};
typedef struct {
    int32_t kernel, args;
    uint32_t wave, groups[3], threads[3], from[OF_NET];
} Step;
static void encode(Line* q, id<MTLCommandBuffer> cb, const void* asks, size_t len, const Step* s, int n, int counts) {
    id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
    for (int i = 0; i < SLOTS - 1; i++)
        if (q->bound[i] >= 0) [e setBuffer:q->chip->buffers[q->bound[i]] offset:q->from[i] atIndex:i];
    uint32_t from[OF_NET] = {0};
    for (int i = 0; i < n; i++) {
        for (int k = 0; k < OF_NET; k++) {
            if (s[i].from[k] == from[k]) continue;
            from[k] = s[i].from[k];
            [e setBufferOffset:q->from[of_net[k]] + from[k] atIndex:of_net[k]];
        }
        if (i == 0 || s[i].wave != s[i - 1].wave) [e setBytes:(const char*)asks + len * s[i].wave length:len atIndex:30];
        [e setComputePipelineState:q->chip->kernels[s[i].kernel]];
        MTLSize each = MTLSizeMake(s[i].threads[0], s[i].threads[1], s[i].threads[2]);
        if (s[i].args >= 0) [e dispatchThreadgroupsWithIndirectBuffer:q->chip->buffers[counts] indirectBufferOffset:s[i].args threadsPerThreadgroup:each];
        else [e dispatchThreadgroups:MTLSizeMake(s[i].groups[0], s[i].groups[1], s[i].groups[2]) threadsPerThreadgroup:each];
    }
    [e endEncoding];
}
void fm_hand(void* p, const void* asks, size_t len, const Step* s, int n, int counts) {
    Line* q = (__bridge Line*)p;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [q->queue commandBufferWithUnretainedReferences];
        encode(q, cb, asks, len, s, n, counts);
        [cb commit];
        [q->out addObject:cb];
    }
}
// the oldest that is out is done: 1, or 0 when it broke
int fm_wait(void* p) {
    Line* q = (__bridge Line*)p;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = q->out[0];
        [cb waitUntilCompleted];
        [q->out removeObjectAtIndex:0];
        if (cb.status != MTLCommandBufferStatusCompleted) {
            fprintf(stderr, "forest: %s\n", cb.error.description.UTF8String);
            return 0;
        }
        double from = cb.GPUStartTime > q->last ? cb.GPUStartTime : q->last;
        if (cb.GPUEndTime > from) q->worked += cb.GPUEndTime - from;
        if (cb.GPUEndTime > q->last) q->last = cb.GPUEndTime;
        return 1;
    }
}
double fm_worked(void* p) { return ((__bridge Line*)p)->worked; }
// For measuring, with nothing out: the same, each step in a command buffer of its own. t: the seconds the GPU worked on each. 0: one broke.
int fm_time(void* p, const void* asks, size_t len, const Step* s, int n, int counts, double* t) {
    Line* q = (__bridge Line*)p;
    @autoreleasepool {
        for (int i = 0; i < n; i++) {
            id<MTLCommandBuffer> cb = [q->queue commandBufferWithUnretainedReferences];
            encode(q, cb, asks, len, s + i, 1, counts);
            [cb commit];
            [cb waitUntilCompleted];
            if (cb.status != MTLCommandBufferStatusCompleted) {
                fprintf(stderr, "forest: step %d: %s\n", i, cb.error.description.UTF8String);
                return 0;
            }
            t[i] = cb.GPUEndTime - cb.GPUStartTime;
        }
        return 1;
    }
}
