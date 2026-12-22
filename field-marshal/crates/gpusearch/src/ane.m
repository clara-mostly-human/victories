// The network's part of a batch on the Neural Engine (Core ML), with the GPU before and after it:
//   the GPU plays the turns and writes the network's inputs (or its first layer) straight into memory the Neural Engine reads;
//   a thread that waited for that starts the Neural Engine, which writes into memory the GPU reads;
//   the rest of the batch, handed to a second queue at once, waits for its word there.
// The caller sees one batch like any other. Part of shim.m.
#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>
#include <pthread.h>
#include <stdatomic.h>

#define SIZES 4

@interface AneSlot : NSObject {
@public
    CVPixelBufferRef xb, yb;
    id<MTLBuffer> x, y;
    uint32_t row[2];              // half floats from one view to the next, in and out
    id<MLFeatureProvider> in;
    MLPredictionOptions* o;
}
@end
@implementation AneSlot
@end
@interface Ane : NSObject {
@public
    Search* g;
    MLModel* m[SIZES];
    int views[SIZES], sizes;
    AneSlot* slot[PLACES][SIZES];
    id<MTLCommandQueue> late;
    id<MTLSharedEvent> read[PLACES], told[PLACES];
    uint64_t sent[PLACES];
    double spin;
    struct { int place, size; uint64_t value; } line[64];
    unsigned head, tail;
    pthread_mutex_t lock;
    dispatch_semaphore_t some;
    _Atomic int broken;
    _Atomic uint64_t runs, ns;    // batches, and the time in Core ML
}
@end
@implementation Ane
@end

static void* ane_serve(void* p) {
    Ane* a = (__bridge Ane*)p;
    pthread_setname_np("neural engine");
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    for (;;) @autoreleasepool {
        dispatch_semaphore_wait(a->some, DISPATCH_TIME_FOREVER);
        pthread_mutex_lock(&a->lock);
        unsigned k = a->tail++ % 64;
        int place = a->line[k].place, size = a->line[k].size;
        uint64_t value = a->line[k].value;
        pthread_mutex_unlock(&a->lock);
        id<MTLSharedEvent> e = a->read[place];
        double from = now();
        while (e.signaledValue < value) {
            if (now() - from < a->spin) { for (int i = 0; i < 64; i++) __asm__ volatile("yield"); }
            else [e waitUntilSignaledValue:value timeoutMS:100];
        }
        AneSlot* s = a->slot[place][size];
        NSError* err = nil;
        uint64_t t = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        id<MLFeatureProvider> r = [a->m[size] predictionFromFeatures:s->in options:s->o error:&err];
        atomic_fetch_add(&a->ns, clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - t);
        atomic_fetch_add(&a->runs, 1);
        if (!r) {
            fprintf(stderr, "neural engine: %s\n", err.description.UTF8String);
            atomic_store(&a->broken, 1);
            atomic_store(&a->g->failed[place], 1);    // this batch is not to be used, and no other goes this way
        }
        a->told[place].signaledValue = value;    // (the GPU goes on in any case)
    }
}
static CVPixelBufferRef ane_plane(int w, int h) {
    CVPixelBufferRef b = NULL;
    NSDictionary* o = @{(id)kCVPixelBufferIOSurfacePropertiesKey : @{}};
    if (CVPixelBufferCreate(NULL, w, h, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)o, &b)) return NULL;
    CVPixelBufferLockBaseAddress(b, 0);
    return b;
}
static id<MTLBuffer> ane_shared(Search* g, CVPixelBufferRef b) {
    size_t page = (size_t)getpagesize(), len = CVPixelBufferGetBytesPerRow(b) * CVPixelBufferGetHeight(b);
    void* at = CVPixelBufferGetBaseAddress(b);
    if ((uintptr_t)at % page) return nil;
    return [g->dev newBufferWithBytesNoCopy:at length:(len + page - 1) / page * page options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked deallocator:nil];
}
// `paths`: compiled models with one input `x` (views x in) and one output `out` (views x out) in half floats, the smallest
// batch first. NULL when one does not load; the reason is on stderr.
void* gm_ane(void* p, const char** paths, const int* views, int sizes, int in, int out, int places, int threads, double spin) {
    @autoreleasepool {
        Ane* a = [Ane new];
        a->g = (__bridge Search*)p;
        a->sizes = sizes;
        a->spin = spin;
        a->late = [a->g->dev newCommandQueue];
        [a->late addResidencySet:a->g->set];
        pthread_mutex_init(&a->lock, NULL);
        a->some = dispatch_semaphore_create(0);
        MLModelConfiguration* c = [MLModelConfiguration new];
        c.computeUnits = MLComputeUnitsCPUAndNeuralEngine;
        NSError* e = nil;
        for (int k = 0; k < sizes; k++) {
            a->views[k] = views[k];
            a->m[k] = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:@(paths[k])] configuration:c error:&e];
            if (!a->m[k]) {
                fprintf(stderr, "neural engine: %s\n", e.description.UTF8String);
                return NULL;
            }
        }
        for (int i = 0; i < places; i++) {
            a->read[i] = [a->g->dev newSharedEvent];
            a->told[i] = [a->g->dev newSharedEvent];
            for (int k = 0; k < sizes; k++) {
                AneSlot* s = [AneSlot new];
                s->xb = ane_plane(in, views[k]);
                s->yb = ane_plane(out, views[k]);
                if (!s->xb || !s->yb || !(s->x = ane_shared(a->g, s->xb)) || !(s->y = ane_shared(a->g, s->yb))) {
                    fprintf(stderr, "neural engine: no memory that both chips see\n");
                    return NULL;
                }
                [a->g->set addAllocation:s->x];
                [a->g->set addAllocation:s->y];
                s->row[0] = (uint32_t)CVPixelBufferGetBytesPerRow(s->xb) / 2;
                s->row[1] = (uint32_t)CVPixelBufferGetBytesPerRow(s->yb) / 2;
                MLMultiArray* x = [[MLMultiArray alloc] initWithPixelBuffer:s->xb shape:@[ @(views[k]), @(in) ]];
                MLMultiArray* y = [[MLMultiArray alloc] initWithPixelBuffer:s->yb shape:@[ @(views[k]), @(out) ]];
                s->in = [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{@"x" : x} error:&e];
                s->o = [MLPredictionOptions new];
                s->o.outputBackings = @{@"out" : y};
                a->slot[i][k] = s;
            }
        }
        [a->g->set commit];
        [a->g->set requestResidency];
        void* q = (__bridge_retained void*)a;
        for (int i = 0; i < threads; i++) {
            pthread_t t;
            if (pthread_create(&t, NULL, ane_serve, q)) return NULL;
            pthread_detach(t);
        }
        return q;
    }
}
// half floats from one view to the next, in and out, of the smallest model
int gm_ane_row(void* q, int side) { return (int)((__bridge Ane*)q)->slot[0][0]->row[side]; }
// batches that the Neural Engine did since the last call, and the seconds in Core ML for them all
int gm_ane_did(void* q, double* seconds) {
    Ane* a = (__bridge Ane*)q;
    *seconds = (double)atomic_exchange(&a->ns, 0) * 1e-9;
    return (int)atomic_exchange(&a->runs, 0);
}
static void ane_steps(Search* g, id<MTLCommandBuffer> cb, const Cmd* c, int n, int place, AneSlot* s) {
    id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
    for (int i = 0; i < 30; i++)
        if (g->bound[i] >= 0) [e setBuffer:g->buffers[g->bound[i]] offset:g->stride[i] * place atIndex:i];
    [e setBuffer:s->x offset:0 atIndex:27];
    [e setBuffer:s->y offset:0 atIndex:28];
    [e setBytes:s->row length:8 atIndex:21];
    for (int i = 0; i < n; i++) {
        if (i == 0 || c[i].value != c[i - 1].value) [e setBytes:&c[i].value length:4 atIndex:30];
        [e setComputePipelineState:g->kernels[c[i].kernel]];
        [e dispatchThreadgroups:MTLSizeMake(c[i].groups[0], c[i].groups[1], c[i].groups[2]) threadsPerThreadgroup:MTLSizeMake(c[i].threads[0], c[i].threads[1], c[i].threads[2])];
    }
    [e endEncoding];
}
// as `gm_go`, with `views` views of the network on the Neural Engine between the first `before` steps and the rest. 0 when no
// model is that large, or when the Neural Engine failed before.
int gm_go_ane(void* p, void* q, const Cmd* c, int before, int n, int place, int views) {
    Search* g = (__bridge Search*)p;
    Ane* a = (__bridge Ane*)q;
    int k = 0;
    while (k < a->sizes && a->views[k] < views) k++;
    if (k == a->sizes || atomic_load(&a->broken)) return 0;
    @autoreleasepool {
        AneSlot* s = a->slot[place][k];
        uint64_t value = ++a->sent[place];
        id<MTLCommandBuffer> one = [g->queue commandBufferWithUnretainedReferences], two = [a->late commandBufferWithUnretainedReferences];
        ane_steps(g, one, c, before, place, s);
        [one encodeSignalEvent:a->read[place] value:value];
        [one commit];
        pthread_mutex_lock(&a->lock);
        unsigned at = a->head++ % 64;
        a->line[at].place = place;
        a->line[at].size = k;
        a->line[at].value = value;
        pthread_mutex_unlock(&a->lock);
        dispatch_semaphore_signal(a->some);
        [two encodeWaitForEvent:a->told[place] value:value];
        ane_steps(g, two, c + before, n - before, place, s);
        [two encodeSignalEvent:g->events[place] value:++g->sent[place]];
        [two commit];
        g->places[g->out.count] = place;
        [g->out addObject:two];
    }
    return 1;
}
