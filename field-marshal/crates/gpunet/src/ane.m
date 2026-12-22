// The network on the Neural Engine, through Core ML: compiled models of one fixed batch size, 16-bit in and out.
// The inputs are written straight into the memory the Neural Engine reads (a row of all inputs a view).
#import <Foundation/Foundation.h>
#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>
#include <arm_neon.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
@class AneSlot;
@interface Ane : NSObject { @public MLModel* m; int size, in, out, pad; dispatch_semaphore_t some; pthread_mutex_t lock; AneSlot* line[64]; unsigned head, tail; } @end
@implementation Ane @end
@interface AneSlot : NSObject { @public CVPixelBufferRef xb, yb; id<MLFeatureProvider> x; MLPredictionOptions* o; __fp16 *xp, *yp; int xs, ys; uint16_t *was, *had; _Atomic int state; } @end
@implementation AneSlot @end
static void* serve(void* ap) {
    Ane* a = (__bridge Ane*)ap; pthread_setname_np("ane"); pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    for (;;) @autoreleasepool {
        dispatch_semaphore_wait(a->some, DISPATCH_TIME_FOREVER);
        pthread_mutex_lock(&a->lock); AneSlot* s = a->line[a->tail++ % 64]; pthread_mutex_unlock(&a->lock);
        NSError* e = nil; id<MLFeatureProvider> r = [a->m predictionFromFeatures:s->x options:s->o error:&e];
        if (!r) fprintf(stderr, "ane: %s\n", e.description.UTF8String);
        atomic_store(&s->state, r ? 1 : -1);
    }
}
// threads: how many of their own wait on the model; 0: Core ML's own completion call
void* anenet_open(const char* path, int size, int in, int out, int pad, int threads) {
    @autoreleasepool {
        Ane* a = [Ane new]; a->size = size; a->in = in; a->out = out; a->pad = pad; pthread_mutex_init(&a->lock, NULL);
        MLModelConfiguration* c = [MLModelConfiguration new]; c.computeUnits = MLComputeUnitsCPUAndNeuralEngine; NSError* e = nil;
        a->m = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:@(path)] configuration:c error:&e];
        if (!a->m) { fprintf(stderr, "ane: %s\n", e.description.UTF8String); return NULL; }
        void* p = (__bridge_retained void*)a;
        if (threads > 0) { a->some = dispatch_semaphore_create(0); for (int i = 0; i < threads; i++) { pthread_t t; if (pthread_create(&t, NULL, serve, p)) return NULL; pthread_detach(t); } }
        return p;
    }
}
static CVPixelBufferRef plane(int w, int h) {
    CVPixelBufferRef b = NULL; NSDictionary* o = @{(id)kCVPixelBufferIOSurfacePropertiesKey: @{}};
    if (CVPixelBufferCreate(NULL, w, h, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)o, &b)) return NULL;
    CVPixelBufferLockBaseAddress(b, 0); return b;
}
void* anenet_slot(void* ap) {
    @autoreleasepool {
        Ane* a = (__bridge Ane*)ap; AneSlot* s = [AneSlot new]; NSError* e = nil;
        s->xb = plane(a->in, a->size); s->yb = plane(a->out, a->size); if (!s->xb || !s->yb) return NULL;
        s->xp = CVPixelBufferGetBaseAddress(s->xb); s->yp = CVPixelBufferGetBaseAddress(s->yb);
        s->xs = (int)CVPixelBufferGetBytesPerRow(s->xb) / 2; s->ys = (int)CVPixelBufferGetBytesPerRow(s->yb) / 2;
        memset(s->xp, 0, (size_t)s->xs * 2 * a->size); s->was = calloc((size_t)a->size * a->pad, 2); s->had = calloc(a->size, 2);
        MLMultiArray* x = [[MLMultiArray alloc] initWithPixelBuffer:s->xb shape:@[@(a->size), @(a->in)]]; MLMultiArray* y = [[MLMultiArray alloc] initWithPixelBuffer:s->yb shape:@[@(a->size), @(a->out)]];
        s->x = [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{@"x": x} error:&e]; if (!s->x) return NULL;
        s->o = [MLPredictionOptions new]; s->o.outputBackings = @{@"out": y}; atomic_store(&s->state, 1);
        return (__bridge_retained void*)s;
    }
}
// a view's inputs into its row; what the row held before is taken out one by one
void anenet_put(void* ap, void* sp, int v, const uint16_t* idx, const float* val, int n) {
    Ane* a = (__bridge Ane*)ap; AneSlot* s = (__bridge AneSlot*)sp; __fp16* r = s->xp + (size_t)v * s->xs; uint16_t* was = s->was + (size_t)v * a->pad;
    for (int k = 0, had = s->had[v]; k < had; k++) r[was[k]] = 0;
    for (int k = 0; k < n; k++) r[idx[k]] = val[k];
    memcpy(was, idx, (size_t)n * 2); s->had[v] = n;
}
void anenet_go(void* ap, void* sp) {
    Ane* a = (__bridge Ane*)ap; AneSlot* s = (__bridge AneSlot*)sp; atomic_store(&s->state, 0);
    if (a->some) { pthread_mutex_lock(&a->lock); a->line[a->head++ % 64] = s; pthread_mutex_unlock(&a->lock); dispatch_semaphore_signal(a->some); return; }
    @autoreleasepool {
        [a->m predictionFromFeatures:s->x options:s->o completionHandler:^(id<MLFeatureProvider> r, NSError* e) { if (!r) fprintf(stderr, "ane: %s\n", e.description.UTF8String); atomic_store(&s->state, r ? 1 : -1); }];
    }
}
int anenet_state(void* sp) { return atomic_load(&((__bridge AneSlot*)sp)->state); }
void anenet_clear(void* sp) { atomic_store(&((__bridge AneSlot*)sp)->state, 1); }
void anenet_out(void* sp, int v, int n, float* to) { AneSlot* s = (__bridge AneSlot*)sp; const __fp16* r = s->yp + (size_t)v * s->ys; for (int k = 0; k < n; k++) to[k] = r[k]; }
