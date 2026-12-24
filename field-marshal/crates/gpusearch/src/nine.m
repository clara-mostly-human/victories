// The Neural Engine's part of the search in waves (ocean.rs, wave.h). Part of shim.m.
//
// It has a queue of its own: places of `views` boards each, in memory that both chips see. The GPU writes the inputs of a wave's
// boards into the places the wave was given, as its last word but the network; when the wave is over a thread here has the Neural
// Engine read them, one place after another; a later wave takes the answers in. Nobody waits for anybody: the core looks at
// `gm_nine_state` when it hands a wave over, and gives it the places that are done and the ones that are free. While the core only
// waits for the GPU it takes places out of the same queue (`gm_nine_take`) and works them out itself (corenet.c).
//
// The core's own batches (gpu.rs) can have a queue like it (`gm_split`): the GPU has a batch in two parts, and the Neural Engine runs
// the network between them.
#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>

#define NINE_MOST 32
#define NINE_LINE 64       /* tasks that wait, at most: more than there are places */

@interface Nine : NSObject {
@public
    NSMutableArray<MLModel*>* models;             // a map each
    int places, views;
    CVPixelBufferRef xb[NINE_MOST], yb[NINE_MOST];
    id<MTLBuffer> x[NINE_MOST], y[NINE_MOST];
    uint32_t row[2];                              // half floats from one board to the next, in and out
    id<MLFeatureProvider> in[NINE_MOST];
    MLPredictionOptions* o[NINE_MOST];
    const volatile uint32_t* filled;              // boards in each place, by the GPU's count
    _Atomic int state[NINE_MOST];
    // the tasks: `boards` boards from place `place` on, once the GPU has said `value` in `said`; then `next`, if there is one, is told `value` too
    struct { int map, place; uint64_t value; unsigned round; const volatile uint32_t* boards; } line[NINE_LINE];
    id<MTLSharedEvent> said[NINE_LINE], next[NINE_LINE];
    unsigned head, tail;
    pthread_mutex_t lock;
    dispatch_semaphore_t some;
    _Atomic unsigned round;                       // what was asked for before the last `gm_nine_drop` is not done any more
    _Atomic int broken;
    _Atomic uint64_t runs, boards, ns, cpu;       // for measuring: predictions, boards, the time in Core ML, and how long the threads were on a processor
}
@end
@implementation Nine
@end
enum { NINE_FREE, NINE_SENT, NINE_DONE };
// how much the threads that begin from now on leave to the machine's other bots (`rank.rs`)
static _Atomic uint32_t nine_spare;
void gm_nine_spare(uint32_t leaves) { atomic_store(&nine_spare, leaves); }

static void* nine_serve(void* p) {
    Nine* a = (__bridge Nine*)p;
    pthread_setname_np("neural engine");
    const uint32_t leaves = atomic_load(&nine_spare);
    pthread_set_qos_class_self_np(leaves == 0 ? QOS_CLASS_USER_INTERACTIVE : leaves == 1 ? QOS_CLASS_UTILITY : QOS_CLASS_BACKGROUND, 0);
    uint64_t was = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);
    for (;;) @autoreleasepool {
        dispatch_semaphore_wait(a->some, DISPATCH_TIME_FOREVER);
        pthread_mutex_lock(&a->lock);
        unsigned k = a->tail++ % NINE_LINE, round = a->line[k].round;
        int map = a->line[k].map, place = a->line[k].place;
        uint64_t value = a->line[k].value;
        const volatile uint32_t* boards = a->line[k].boards;
        id<MTLSharedEvent> e = a->said[k], next = a->next[k];
        a->said[k] = a->next[k] = nil;
        pthread_mutex_unlock(&a->lock);
        double took = gm_noting();
        while (e.signaledValue < value && atomic_load(&a->round) == round) [e waitUntilSignaledValue:value timeoutMS:20];
        double woke = gm_noting();
        uint32_t n = *boards, views = (uint32_t)a->views;
        for (uint32_t i = 0; i * views < n && place + (int)i < a->places && atomic_load(&a->round) == round; i++) {
            NSError* err = nil;
            uint64_t t = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
            id<MLFeatureProvider> r = [a->models[map] predictionFromFeatures:a->in[place + i] options:a->o[place + i] error:&err];
            atomic_fetch_add(&a->ns, clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - t);
            Note* seen = woke > 0 ? note(4, place, (int)i, (int)n, 0, (double)t * 1e-9, nil) : NULL;
            if (seen) seen->there = took, seen->done = woke;
            atomic_fetch_add(&a->runs, 1);
            atomic_fetch_add(&a->boards, n - i * views < views ? n - i * views : views);
            if (!r) {
                fprintf(stderr, "neural engine: %s\n", err.description.UTF8String);
                atomic_store(&a->broken, 1);
            }
        }
        atomic_store(&a->state[place], NINE_DONE);
        if (next) next.signaledValue = value;
        uint64_t cpu = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);
        atomic_fetch_add(&a->cpu, cpu - was);
        was = cpu;
    }
}
static CVPixelBufferRef nine_plane(int w, int h) {
    CVPixelBufferRef b = NULL;
    NSDictionary* o = @{(id)kCVPixelBufferIOSurfacePropertiesKey : @{}};
    if (CVPixelBufferCreate(NULL, w, h, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)o, &b)) return NULL;
    CVPixelBufferLockBaseAddress(b, 0);
    return b;
}
static id<MTLBuffer> nine_shared(id<MTLDevice> dev, CVPixelBufferRef b) {
    size_t page = (size_t)getpagesize(), len = CVPixelBufferGetBytesPerRow(b) * CVPixelBufferGetHeight(b);
    void* at = CVPixelBufferGetBaseAddress(b);
    if ((uintptr_t)at % page) return nil;
    return [dev newBufferWithBytesNoCopy:at length:(len + page - 1) / page * page options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked deallocator:nil];
}
// `paths`: a compiled model for each of the maps `gs`, with one input `x` (views x in) and one output `out` (views x out) in half
// floats. Without `threads` the Neural Engine is left alone, and `paths` may be NULL. `filled`: where the GPU counts the boards of
// each place. NULL when something is not to be had; the reason is on stderr.
void* gm_nine(void** gs, const char** paths, int maps, int in, int out, int views, int places, int threads, const uint32_t* filled) {
    @autoreleasepool {
        Nine* a = [Nine new];
        a->places = places < NINE_MOST ? places : NINE_MOST;
        a->views = views;
        a->filled = filled;
        a->models = [NSMutableArray new];
        pthread_mutex_init(&a->lock, NULL);
        a->some = dispatch_semaphore_create(0);
        MLModelConfiguration* c = [MLModelConfiguration new];
        c.computeUnits = MLComputeUnitsCPUAndNeuralEngine;
        NSError* e = nil;
        for (int k = 0; k < maps && threads > 0; k++) {
            MLModel* m = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:@(paths[k])] configuration:c error:&e];
            if (!m) {
                fprintf(stderr, "neural engine: %s: %s\n", paths[k], e.description.UTF8String);
                return NULL;
            }
            [a->models addObject:m];
        }
        id<MTLDevice> dev = ((__bridge Search*)gs[0])->dev;
        for (int i = 0; i < a->places; i++) {
            a->xb[i] = nine_plane(in, views);
            a->yb[i] = nine_plane(out, views);
            if (!a->xb[i] || !a->yb[i] || !(a->x[i] = nine_shared(dev, a->xb[i])) || !(a->y[i] = nine_shared(dev, a->yb[i]))) {
                fprintf(stderr, "neural engine: no memory that both chips see\n");
                return NULL;
            }
            a->row[0] = (uint32_t)CVPixelBufferGetBytesPerRow(a->xb[i]) / 2;
            a->row[1] = (uint32_t)CVPixelBufferGetBytesPerRow(a->yb[i]) / 2;
            MLMultiArray* x = [[MLMultiArray alloc] initWithPixelBuffer:a->xb[i] shape:@[ @(views), @(in) ]];
            MLMultiArray* y = [[MLMultiArray alloc] initWithPixelBuffer:a->yb[i] shape:@[ @(views), @(out) ]];
            a->in[i] = [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{@"x" : x} error:&e];
            a->o[i] = [MLPredictionOptions new];
            a->o[i].outputBackings = @{@"out" : y};
            for (int k = 0; k < maps; k++) {
                [((__bridge Search*)gs[k])->set addAllocation:a->x[i]];
                [((__bridge Search*)gs[k])->set addAllocation:a->y[i]];
            }
        }
        for (int k = 0; k < maps; k++) {
            [((__bridge Search*)gs[k])->set commit];
            [((__bridge Search*)gs[k])->set requestResidency];
        }
        // (the first run of a model takes long)
        for (int k = 0; k < maps && threads > 0; k++)
            for (int i = 0; i < 4; i++)
                if (![a->models[k] predictionFromFeatures:a->in[i % a->places] options:a->o[i % a->places] error:&e]) {
                    fprintf(stderr, "neural engine: %s: %s\n", paths[k], e.description.UTF8String);
                    return NULL;
                }
        void* q = (__bridge_retained void*)a;
        for (int i = 0; i < threads; i++) {
            pthread_t t;
            if (pthread_create(&t, NULL, nine_serve, q)) return NULL;
            pthread_detach(t);
        }
        return q;
    }
}
// where the GPU finds a place's memory, in or out; half floats from one board to the next there
uint64_t gm_nine_at(void* q, int place, int side) { return (side ? ((__bridge Nine*)q)->y[place] : ((__bridge Nine*)q)->x[place]).gpuAddress; }
int gm_nine_row(void* q, int side) { return (int)((__bridge Nine*)q)->row[side]; }
static void nine_ask(Nine* a, int map, int place, const volatile uint32_t* boards, id<MTLSharedEvent> said, uint64_t value, id<MTLSharedEvent> next) {
    atomic_store(&a->state[place], NINE_SENT);
    pthread_mutex_lock(&a->lock);
    unsigned k = a->head++ % NINE_LINE;
    a->line[k].map = map;
    a->line[k].place = place;
    a->line[k].value = value;
    a->line[k].round = atomic_load(&a->round);
    a->line[k].boards = boards;
    a->said[k] = said;
    a->next[k] = next;
    pthread_mutex_unlock(&a->lock);
    dispatch_semaphore_signal(a->some);
}
// The place is to be read once the wave that `p` handed over last, with event `at`, is over.
void gm_nine_put(void* q, void* p, int map, int at, int place) {
    Search* g = (__bridge Search*)p;
    nine_ask((__bridge Nine*)q, map, place, &((__bridge Nine*)q)->filled[place], g->events[at], g->sent[at], nil);
}
// A batch of the core's, in place `place` of the GPU's: its first `half` steps on the GPU, then the Neural Engine reads the `boards`
// boards (as the GPU has counted them by then) from its place `from` on, then the GPU does the other steps. Several may be out: a
// batch's second part waits for the Neural Engine alone, and the next batch's first part for nothing.
void gm_split(void* p, const Cmd* c, int n, int half, int place, void* q, int map, int from, const uint32_t* boards) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        uint64_t value = ++g->halves[place];
        id<MTLCommandBuffer> a = [g->queue commandBufferWithUnretainedReferences];
        encode(g, a, c, half, place);
        [a encodeSignalEvent:g->asked[place] value:value];
        [a commit];
        nine_ask((__bridge Nine*)q, map, from, boards, g->asked[place], value, g->read[place]);
        id<MTLCommandBuffer> b = [g->after commandBufferWithUnretainedReferences];
        [b encodeWaitForEvent:g->read[place] value:value];
        encode(g, b, c + half, n - half, place);
        [b encodeSignalEvent:g->events[place] value:++g->sent[place]];
        [b commit];
        g->places[g->out.count] = place;
        g->first[g->out.count] = a;
        [g->out addObject:b];
    }
}
// The same in another order, so that nobody waits twice behind what else the GPU has to do: the core reads the values where the Neural Engine
// writes them (`gm_nine_ptr`) as soon as it is done (`gm_nine_state`), and the last steps of the batches in the places `of`, `each` steps for
// each of the `many`, go with the first `n` steps of the batch in `place`. `n` 0: they go alone. `gm_poll` tells when the last steps are done.
void gm_early(void* p, const Cmd* last, int each, const int* of, int many, const Cmd* c, int n, int place, void* q, int map, int from, const uint32_t* boards) {
    Search* g = (__bridge Search*)p;
    if (many + n == 0) return;
    double wrote = gm_noting();
    @autoreleasepool {
        while (g->begun.count && g->begun[0].status >= MTLCommandBufferStatusCompleted) [g->begun removeObjectAtIndex:0];
        id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
        for (int k = 0; k < many; k++) encode(g, cb, last + k * each, each, of[k]);
        if (n > 0) {
            encode(g, cb, c, n, place);
            [cb encodeSignalEvent:g->asked[place] value:++g->halves[place]];
        }
        for (int k = 0; k < many; k++) [cb encodeSignalEvent:g->events[of[k]] value:++g->sent[of[k]]];
        [cb commit];
        note(2, n > 0 ? place : -1, many, 0, 0, wrote, cb);
        [g->begun addObject:cb];
        for (int k = 0; k < many; k++) {
            g->places[g->out.count] = of[k];
            [g->out addObject:cb];
        }
        if (n > 0) nine_ask((__bridge Nine*)q, map, from, boards, g->asked[place], g->halves[place], nil);
    }
}
// For the core: the place that waits longest, if its wave is over; whoever takes it says `gm_nine_done`. -1: none does. `map`, `n`: whose
// network, and the boards in it.
int gm_nine_take(void* q, int* map, int* n) {
    Nine* a = (__bridge Nine*)q;
    if (dispatch_semaphore_wait(a->some, DISPATCH_TIME_NOW) != 0) return -1;
    int place = -1;
    pthread_mutex_lock(&a->lock);
    unsigned k = a->tail % NINE_LINE;
    if (a->said[k].signaledValue >= a->line[k].value) {
        a->tail++;
        a->said[k] = nil;
        place = a->line[k].place;
        *map = a->line[k].map;
        *n = (int)*a->line[k].boards;
    }
    pthread_mutex_unlock(&a->lock);
    if (place < 0) dispatch_semaphore_signal(a->some);
    return place;
}
void gm_nine_done(void* q, int place) { atomic_store(&((__bridge Nine*)q)->state[place], NINE_DONE); }
// the same memory as `gm_nine_at`, for the core
void* gm_nine_ptr(void* q, int place, int side) { return CVPixelBufferGetBaseAddress(side ? ((__bridge Nine*)q)->yb[place] : ((__bridge Nine*)q)->xb[place]); }
// 0: the place is free, 1: it is with the Neural Engine, 2: its answers are there. -1: the Neural Engine failed.
int gm_nine_state(void* q, int place) {
    Nine* a = (__bridge Nine*)q;
    return atomic_load(&a->broken) ? -1 : atomic_load(&a->state[place]);
}
void gm_nine_free(void* q, int place) { atomic_store(&((__bridge Nine*)q)->state[place], NINE_FREE); }
// After a loss, with no wave out: nothing that was asked for is wanted. 1 once the Neural Engine has let go of all of it.
int gm_nine_drop(void* q) {
    Nine* a = (__bridge Nine*)q;
    atomic_fetch_add(&a->round, 1);
    while (dispatch_semaphore_wait(a->some, DISPATCH_TIME_NOW) == 0) {
        pthread_mutex_lock(&a->lock);
        unsigned k = a->tail++ % NINE_LINE;
        // (a batch's second part waits for it on the GPU)
        if (a->next[k]) a->next[k].signaledValue = a->line[k].value;
        a->said[k] = a->next[k] = nil;
        atomic_store(&a->state[a->line[k].place], NINE_DONE);
        pthread_mutex_unlock(&a->lock);
    }
    for (double from = now(); now() < from + 0.05;) {
        int busy = 0;
        for (int i = 0; i < a->places; i++) busy += atomic_load(&a->state[i]) == NINE_SENT;
        if (busy == 0) {
            for (int i = 0; i < a->places; i++) atomic_store(&a->state[i], NINE_FREE);
            atomic_store(&a->broken, 0);
            return 1;
        }
        __asm__ volatile("yield");
    }
    return 0;
}
// For measuring, since the last call: predictions, boards in them, the seconds in Core ML for them all, and those that its threads were on a processor.
void gm_nine_did(void* q, double* t) {
    Nine* a = (__bridge Nine*)q;
    t[0] = (double)atomic_exchange(&a->runs, 0);
    t[1] = (double)atomic_exchange(&a->boards, 0);
    t[2] = (double)atomic_exchange(&a->ns, 0) * 1e-9;
    t[3] = (double)atomic_exchange(&a->cpu, 0) * 1e-9;
}

// The Neural Engine alone, for batches that the processor's cores make (cores.rs): the same planes, in memory of its own that no graphics
// chip knows of. Whoever asks waits for the answer, off the core.
@interface Rows : NSObject {
@public
    NSMutableArray<MLModel*>* models;             // a map each
    int places;
    CVPixelBufferRef x[NINE_MOST], y[NINE_MOST];
    id<MLFeatureProvider> in[NINE_MOST];
    MLPredictionOptions* o[NINE_MOST];
}
@end
@implementation Rows
@end
// `paths`: a compiled model for each map, as for `gm_nine`. NULL when something is not to be had; the reason is on stderr.
void* gm_rows(const char** paths, int maps, int in, int out, int views, int places) {
    @autoreleasepool {
        Rows* a = [Rows new];
        a->places = places < NINE_MOST ? places : NINE_MOST;
        a->models = [NSMutableArray new];
        MLModelConfiguration* c = [MLModelConfiguration new];
        c.computeUnits = MLComputeUnitsCPUAndNeuralEngine;
        NSError* e = nil;
        for (int k = 0; k < maps; k++) {
            MLModel* m = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:@(paths[k])] configuration:c error:&e];
            if (!m) {
                fprintf(stderr, "neural engine: %s: %s\n", paths[k], e.description.UTF8String);
                return NULL;
            }
            [a->models addObject:m];
        }
        for (int i = 0; i < a->places; i++) {
            a->x[i] = nine_plane(in, views);
            a->y[i] = nine_plane(out, views);
            if (!a->x[i] || !a->y[i]) {
                fprintf(stderr, "neural engine: no memory for its boards\n");
                return NULL;
            }
            MLMultiArray* x = [[MLMultiArray alloc] initWithPixelBuffer:a->x[i] shape:@[ @(views), @(in) ]];
            MLMultiArray* y = [[MLMultiArray alloc] initWithPixelBuffer:a->y[i] shape:@[ @(views), @(out) ]];
            a->in[i] = [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{@"x" : x} error:&e];
            a->o[i] = [MLPredictionOptions new];
            a->o[i].outputBackings = @{@"out" : y};
        }
        // (the first run of a model takes long)
        for (int k = 0; k < maps; k++)
            for (int i = 0; i < a->places; i++)
                if (![a->models[k] predictionFromFeatures:a->in[i] options:a->o[i] error:&e]) {
                    fprintf(stderr, "neural engine: %s: %s\n", paths[k], e.description.UTF8String);
                    return NULL;
                }
        return (__bridge_retained void*)a;
    }
}
void gm_rows_close(void* q) { Rows* a = (__bridge_transfer Rows*)q; a = nil; }
// a place's memory, in or out, and the half floats from one board to the next there
void* gm_rows_ptr(void* q, int place, int side) { Rows* a = (__bridge Rows*)q; return CVPixelBufferGetBaseAddress(side ? a->y[place] : a->x[place]); }
int gm_rows_row(void* q, int side) { Rows* a = (__bridge Rows*)q; return (int)(CVPixelBufferGetBytesPerRow(side ? a->y[0] : a->x[0]) / 2); }
// The network of map `map` reads place `place`. 0: it could not.
int gm_rows_run(void* q, int map, int place) {
    Rows* a = (__bridge Rows*)q;
    @autoreleasepool {
        NSError* e = nil;
        if ([a->models[map] predictionFromFeatures:a->in[place] options:a->o[place] error:&e]) return 1;
        fprintf(stderr, "neural engine: %s\n", e.description.UTF8String);
        return 0;
    }
}
