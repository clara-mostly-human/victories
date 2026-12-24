// A thin layer over Metal: compiles the kernels from source, holds the buffers, and hands the GPU a list of steps in one
// command buffer. Every kernel sees the same table of buffers, so a list needs them set once.
// Metal sees that all hand-overs touch the same buffers, and runs them one after another: with two out the second one is
// there when the first ends. With `side` Metal does not look, and two that are out run side by side (that they do not disturb
// each other is the caller's part: each has a place of its own in the buffers it writes). A GPU that stands still now and then
// is run at a lower clock, stands still less for it, and stays there: on an M1 Max that took more than half of the lines side
// by side with two out (222k a move v 550k), and nothing with three. (Other work beside the batches does not help: the GPU
// takes turns between the two.)
// Writing a hand-over down costs a core some 40,000 cycles, whatever is in it. So a thread of its own does that ahead of time
// (`gm_arm`): the GPU has the next ones already, each waits for the core's word, and how much there is to do lies in memory.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <math.h>
#include <os/lock.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define PLACES 8
#define RING 32            /* hand-overs written down and not done, at most */
#define STEPS_MOST 8
#define WORDS 256          /* bytes of `Words`, and room behind them */

typedef struct {
    int kernel;
    uint32_t groups[3], threads[3], value;
} Cmd;
// what the core says of a hand-over that waits: the value its kernels see, and the groups of each step
typedef struct {
    uint32_t value, spare[3], groups[STEPS_MOST][3];
} Words;

@interface Search : NSObject {
@public
    id<MTLDevice> dev;
    int side;
    id<MTLCommandQueue> queue;
    id<MTLResidencySet> set;                      // all the buffers: what the GPU is to have at hand
    NSMutableArray<id<MTLComputePipelineState>>* kernels;
    NSMutableArray<id<MTLBuffer>>* buffers;
    int bound[30];                                // the buffer in each slot, -1 none
    size_t stride[30];                            // the bytes from one place's part of it to the next's
    NSMutableArray<id<MTLCommandBuffer>>* out;    // handed over and not seen back yet, the oldest first
    int places[PLACES];                           // theirs
    id<MTLCommandBuffer> seen;                    // the last one that came back
    NSMutableArray<id<MTLCommandBuffer>>* past;   // back since `gm_worked` was last asked, nil until it is (a search never does)
    id<MTLSharedEvent> events[PLACES];            // raised by the GPU itself after each hand-over, which is seen sooner than
    uint64_t sent[PLACES];                        // the command buffer's own word; what it is raised to by the last
    double last;
    // batches that the Neural Engine has a part in (`gm_split`): the second parts' queue, the first parts of those that are out, the
    // GPU's word that a first part is done and the Neural Engine's that the network is
    id<MTLCommandQueue> after;
    id<MTLCommandBuffer> first[PLACES];
    id<MTLSharedEvent> asked[PLACES], read[PLACES];
    uint64_t halves[PLACES];
    NSMutableArray<id<MTLCommandBuffer>>* begun;  // those of `gm_early`, until they are done
    id<MTLCommandQueue> beside;                   // for `gm_beat`: its last hand-over, and when that was
    id<MTLBuffer> waste;
    id<MTLCommandBuffer> beat;
    double beaten;
    // The hand-overs that wait for the core's word, numbered from 1 on; number r is ring[r % RING].
    int ahead;                                    // so many are to wait during a search, 0: each is written down when it is wanted
    Cmd plan[STEPS_MOST];                         // the steps of each (their groups and value: as `said` has it)
    int steps;
    id<MTLCommandBuffer> ring[RING];
    id<MTLBuffer> said;                           // RING times `Words`
    id<MTLSharedEvent> word, done[4];             // the number of the last one that may start; that of number r says when it is done
    _Atomic uint64_t made, given;                 // written down so far; begun so far
    uint64_t mine[PLACES];                        // those out that the core handed over, the oldest first
    int many;
    os_unfair_lock pen, voice;                    // held while one is written down; while the word is given
    double spoken;                                // when the core did last, and whether the thread that writes sleeps since then
    bool idle;
    dispatch_semaphore_t want;                    // there is room for more
    pthread_t clerk;
    _Atomic int over;
}
@end
@implementation Search
@end

static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }

// For measuring: what happened when, while somebody wants to know (`notes.rs`, which says what the numbers are). A hand-over's command buffer is kept
// until all are written out, and only then asked when the GPU worked on it: nobody waits for that meanwhile.
typedef struct {
    int32_t what, n[4], pad;
    double from, to, there, done;
} Note;
#define NOTES (1 << 16)
static Note notes[NOTES];
static id<MTLCommandBuffer> noted_by[NOTES];
static _Atomic unsigned noted = NOTES;            // so many are there; NOTES: nobody wants any
double gm_noting(void) { return atomic_load_explicit(&noted, memory_order_relaxed) < NOTES ? now() : 0; }
static Note* note(int what, int a, int b, int c, int d, double from, id<MTLCommandBuffer> cb) {
    if (from == 0 || atomic_load_explicit(&noted, memory_order_relaxed) >= NOTES) return NULL;
    unsigned k = atomic_fetch_add(&noted, 1);
    if (k >= NOTES) return NULL;
    notes[k] = (Note){what, {a, b, c, d}, 0, from, now(), 0, 0};
    noted_by[k] = cb;
    return &notes[k];
}
void gm_note(int what, const int32_t* n, double from) { note(what, n[0], n[1], n[2], n[3], from, nil); }
// From now on they are written down, or, with nothing out, all that are there go to the end of the file `path`: microseconds since the first.
int gm_notes(const char* path) {
    if (!path) {
        atomic_store(&noted, 0);
        return 0;
    }
    unsigned n = atomic_exchange(&noted, NOTES);
    if (n > NOTES) n = NOTES;
    FILE* f = fopen(path, "a");
    double first = n > 0 ? notes[0].from : 0;
    for (unsigned k = 0; k < n; k++) @autoreleasepool {
        Note* a = &notes[k];
        if (noted_by[k]) {
            [noted_by[k] waitUntilCompleted];
            a->there = noted_by[k].GPUStartTime;
            a->done = noted_by[k].GPUEndTime;
            noted_by[k] = nil;
        }
        if (f) fprintf(f, "%d %d %d %d %d %.1f %.1f %.1f %.1f\n", a->what, a->n[0], a->n[1], a->n[2], a->n[3], (a->from - first) * 1e6, (a->to - first) * 1e6, a->there == 0 ? 0 : (a->there - first) * 1e6, a->done == 0 ? 0 : (a->done - first) * 1e6);
    }
    if (f) fclose(f);
    return f ? (int)n : -1;
}

// whether there is a GPU at all
int gm_there(void) { @autoreleasepool { return MTLCreateSystemDefaultDevice() != nil; } }
// `side`: see above
void* gm_open(const char* src, const char** names, int n, int side) {
    @autoreleasepool {
        Search* g = [Search new];
        g->side = side;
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
        g->after = [g->dev newCommandQueue];
        [g->after addResidencySet:g->set];
        g->waste = [g->dev newBufferWithLength:256 options:MTLResourceStorageModePrivate | MTLResourceHazardTrackingModeUntracked];
        [g->set addAllocation:g->waste];
        for (int i = 0; i < PLACES; i++) {
            g->events[i] = [g->dev newSharedEvent];
            g->asked[i] = [g->dev newSharedEvent];
            g->read[i] = [g->dev newSharedEvent];
        }
        g->kernels = [NSMutableArray new];
        g->buffers = [NSMutableArray new];
        g->out = [NSMutableArray new];
        g->begun = [NSMutableArray new];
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
// the next hand-over is written down and goes to the GPU, where it waits for the word (with `pen` held)
static void write_down(Search* g) {
    @autoreleasepool {
        uint64_t r = atomic_load(&g->made) + 1;
        size_t at = r % RING * WORDS;
        id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
        [cb encodeWaitForEvent:g->word value:r];
        id<MTLComputeCommandEncoder> e = [cb computeCommandEncoder];
        // (its own part of the buffers between the steps, which with `side` those out at once need)
        for (int i = 0; i < 30; i++)
            if (g->bound[i] >= 0) [e setBuffer:g->buffers[g->bound[i]] offset:g->stride[i] * (r % 4) atIndex:i];
        [e setBuffer:g->said offset:at atIndex:30];
        for (int i = 0; i < g->steps; i++) {
            const uint32_t* t = g->plan[i].threads;
            [e setComputePipelineState:g->kernels[g->plan[i].kernel]];
            [e dispatchThreadgroupsWithIndirectBuffer:g->said indirectBufferOffset:at + offsetof(Words, groups) + 12 * i threadsPerThreadgroup:MTLSizeMake(t[0], t[1], t[2])];
        }
        [e endEncoding];
        [cb encodeSignalEvent:g->done[r % 4] value:r];
        [cb commit];
        g->ring[r % RING] = cb;
        atomic_store(&g->made, r);
    }
}
// those that wait have nothing to do (with `voice` held)
static void let_go(Search* g) {
    uint64_t last = atomic_load(&g->made);
    if (atomic_load(&g->given) == last) return;
    for (uint64_t r = atomic_load(&g->given) + 1; r <= last; r++) {
        Words* w = (Words*)((char*)g->said.contents + r % RING * WORDS);
        w->value = 0;
        for (int i = 0; i < g->steps; i++) w->groups[i][0] = w->groups[i][1] = w->groups[i][2] = 1;
    }
    atomic_store(&g->given, last);
    g->word.signaledValue = last;
}
// Metal breaks off what has waited for five seconds. So a second after the core's last word none is left waiting, and the next
// ones are written down when it speaks again.
#define IDLE 1.0
static void* clerk(void* p) {
    Search* g = (__bridge Search*)p;
    pthread_setname_np("gpu search: hand-overs");
    // (at a lower one it hardly runs on a busy machine: at load 27 the core had to write down 9 in 10 itself)
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0);
    bool idle = true;
    while (!atomic_load(&g->over)) {
        if (dispatch_semaphore_wait(g->want, idle ? DISPATCH_TIME_FOREVER : dispatch_time(DISPATCH_TIME_NOW, (int64_t)(IDLE / 2 * NSEC_PER_SEC)))) {
            os_unfair_lock_lock(&g->voice);
            if (now() - g->spoken > IDLE) {
                let_go(g);
                g->idle = idle = true;
            }
            os_unfair_lock_unlock(&g->voice);
            continue;
        }
        idle = false;
        for (bool more = true; more && !atomic_load(&g->over);) {
            os_unfair_lock_lock(&g->pen);
            more = atomic_load(&g->made) < atomic_load(&g->given) + g->ahead;
            if (more) write_down(g);
            os_unfair_lock_unlock(&g->pen);
        }
    }
    return NULL;
}
// From now on up to `ahead` hand-overs with the steps `c` wait for the core's word. Once, when all the buffers are bound.
void gm_arm(void* p, const Cmd* c, int n, int ahead) {
    Search* g = (__bridge Search*)p;
    if (n > STEPS_MOST || ahead <= 0) return;
    memcpy(g->plan, c, n * sizeof(Cmd));
    g->steps = n;
    g->said = [g->dev newBufferWithLength:RING * WORDS options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked];
    [g->set addAllocation:g->said];
    [g->set commit];
    g->word = [g->dev newSharedEvent];
    for (int i = 0; i < 4; i++) g->done[i] = [g->dev newSharedEvent];
    g->want = dispatch_semaphore_create(0);
    g->pen = g->voice = OS_UNFAIR_LOCK_INIT;
    g->idle = true;
    g->ahead = ahead < RING - PLACES ? ahead : RING - PLACES;
    if (pthread_create(&g->clerk, NULL, clerk, p)) g->ahead = 0;
}
// the word for the next one that waits
static void say(Search* g, const Cmd* c, int n) {
    double from = gm_noting();
    os_unfair_lock_lock(&g->voice);
    uint64_t r = atomic_load(&g->given) + 1, made = atomic_load(&g->made);
    if (made < r) {  // (the other thread has not come to it)
        os_unfair_lock_lock(&g->pen);
        if (atomic_load(&g->made) < r) write_down(g);
        os_unfair_lock_unlock(&g->pen);
    }
    Words* w = (Words*)((char*)g->said.contents + r % RING * WORDS);
    w->value = c[0].value;
    for (int i = 0; i < n; i++) memcpy(w->groups[i], c[i].groups, 12);
    atomic_store(&g->given, r);
    g->word.signaledValue = r;
    g->mine[g->many++] = r;
    note(1, (int)(r % 4), 0, 0, 0, from, g->ring[r % RING]);
    g->spoken = now();
    // (half of them at a time: waking a thread costs a core something too)
    bool wake = g->idle || made == r + g->ahead / 2 || made < r + 2;
    g->idle = false;
    os_unfair_lock_unlock(&g->voice);
    if (wake) dispatch_semaphore_signal(g->want);
}

// lets everything go, once all that was handed over is done
void gm_close(void* p) {
    Search* g = (__bridge_transfer Search*)p;
    if (g->ahead) {
        atomic_store(&g->over, 1);
        dispatch_semaphore_signal(g->want);
        pthread_join(g->clerk, NULL);
        let_go(g);
        [g->ring[atomic_load(&g->made) % RING] waitUntilCompleted];
    }
    for (id<MTLCommandBuffer> cb in g->out) [cb waitUntilCompleted];
    for (id<MTLCommandBuffer> cb in g->begun) [cb waitUntilCompleted];
    [g->beat waitUntilCompleted];
    g = nil;
}
// a buffer of `len` bytes, all zero, that only the GPU sees when `hidden`; returns its number, -1 when there is no room
int gm_buffer(void* p, size_t len, int hidden) {
    Search* g = (__bridge Search*)p;
    id<MTLBuffer> b = [g->dev newBufferWithLength:len ? len : 16 options:(hidden ? MTLResourceStorageModePrivate : MTLResourceStorageModeShared) | (g->side ? MTLResourceHazardTrackingModeUntracked : MTLResourceHazardTrackingModeTracked)];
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
        id<MTLCommandBuffer> cb = [g->beside commandBufferWithUnretainedReferences];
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
// For measuring, with nothing out: any steps, waited for. Seconds the GPU worked, below 0 when it broke.
double gm_time(void* p, const Cmd* c, int n) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g->beside commandBufferWithUnretainedReferences];
        encode(g, cb, c, n, 0);
        [cb commit];
        [cb waitUntilCompleted];
        return cb.status == MTLCommandBufferStatusCompleted ? cb.GPUEndTime - cb.GPUStartTime : -1;
    }
}
// hands the steps over, one after another; nothing else is out in that place
void gm_go(void* p, const Cmd* c, int n, int place) {
    Search* g = (__bridge Search*)p;
    if (g->ahead) {
        say(g, c, n);
        return;
    }
    double from = gm_noting();
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
        encode(g, cb, c, n, place);
        [cb encodeSignalEvent:g->events[place] value:++g->sent[place]];
        [cb commit];
        note(1, place, 0, 0, 0, from, cb);
        g->places[g->out.count] = place;
        [g->out addObject:cb];
    }
}
// A wave (ocean.rs): its steps one after another in one encoder, but those with `with` at the same time as the one before them. A step's number of thread groups is in buffer `counts` at `args`,
// where the steps before it wrote it, or, with `args` below 0, in `groups`. Every kernel sees `ask` in slot 30, with the step's level
// in it at `level_at`; with several waves there is an `ask` for each, one after another.
typedef struct {
    int32_t kernel, args;
    uint32_t level, wave, groups[3], threads[3], with;
} Step;
static void wave_steps(Search* g, id<MTLCommandBuffer> cb, const void* ask, size_t len, size_t level_at, const Step* s, int n, int counts) {
    bool beside = false;
    for (int i = 0; i < n; i++) beside = beside || s[i].with != 0;
    id<MTLComputeCommandEncoder> e = beside ? [cb computeCommandEncoderWithDispatchType:MTLDispatchTypeConcurrent] : [cb computeCommandEncoder];
    char said[512];
    for (int i = 0; i < 30; i++)
        if (g->bound[i] >= 0) [e setBuffer:g->buffers[g->bound[i]] offset:0 atIndex:i];
    for (int i = 0; i < n; i++) {
        if (beside && i > 0 && s[i].with == 0) [e memoryBarrierWithScope:MTLBarrierScopeBuffers];
        if (i == 0 || s[i].level != s[i - 1].level || s[i].wave != s[i - 1].wave) {
            memcpy(said, (const char*)ask + len * s[i].wave, len);
            memcpy(said + level_at, &s[i].level, 4);
            [e setBytes:said length:len atIndex:30];
        }
        if (i == 0 || s[i].kernel != s[i - 1].kernel) [e setComputePipelineState:g->kernels[s[i].kernel]];
        MTLSize each = MTLSizeMake(s[i].threads[0], s[i].threads[1], s[i].threads[2]);
        if (s[i].args >= 0) [e dispatchThreadgroupsWithIndirectBuffer:g->buffers[counts] indirectBufferOffset:s[i].args threadsPerThreadgroup:each];
        else [e dispatchThreadgroups:MTLSizeMake(s[i].groups[0], s[i].groups[1], s[i].groups[2]) threadsPerThreadgroup:each];
    }
    [e endEncoding];
}
void gm_wave(void* p, const void* ask, size_t len, size_t level_at, const Step* s, int n, int counts, int place) {
    Search* g = (__bridge Search*)p;
    double from = gm_noting();
    @autoreleasepool {
        id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
        wave_steps(g, cb, ask, len, level_at, s, n, counts);
        [cb encodeSignalEvent:g->events[place] value:++g->sent[place]];
        [cb commit];
        note(3, place, n, 0, 0, from, cb);
        g->places[g->out.count] = place;
        [g->out addObject:cb];
    }
}
// For measuring, with nothing out: the same, each step in a command buffer of its own, together with those that run beside it. t: the
// seconds the GPU worked on each of these. 0: one broke.
int gm_wave_time(void* p, const void* ask, size_t len, size_t level_at, const Step* s, int n, int counts, double* t) {
    Search* g = (__bridge Search*)p;
    @autoreleasepool {
        NSMutableArray<id<MTLCommandBuffer>>* all = [NSMutableArray new];
        for (int i = 0, k; i < n; i += k) {
            for (k = 1; i + k < n && s[i + k].with != 0;) k++;
            id<MTLCommandBuffer> cb = [g->queue commandBufferWithUnretainedReferences];
            wave_steps(g, cb, ask, len, level_at, s + i, k, counts);
            [cb commit];
            [all addObject:cb];
        }
        [all.lastObject waitUntilCompleted];
        for (int i = 0; i < (int)all.count; i++) {
            if (all[i].status != MTLCommandBufferStatusCompleted) {
                fprintf(stderr, "gpu search: step %d: %s\n", i, all[i].error.description.UTF8String);
                return 0;
            }
            t[i] = all[i].GPUEndTime - all[i].GPUStartTime;
        }
        return 1;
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
// how many are out, and the one that has been longest
static int out(Search* g) { return g->ahead ? g->many : (int)g->out.count; }
static id<MTLCommandBuffer> oldest(Search* g) { return g->ahead ? g->ring[g->mine[0] % RING] : g->out[0]; }
static void taken(Search* g) {
    g->many--;
    for (int i = 0; i < g->many; i++) g->mine[i] = g->mine[i + 1];
}
// the oldest is out no longer; 1, or -1 when it broke
static int back(Search* g) {
    id<MTLCommandBuffer> cb = oldest(g), first = nil;
    if (g->ahead) {
        taken(g);
    } else {
        first = g->first[0];
        [g->out removeObjectAtIndex:0];
        for (NSUInteger i = 0; i < g->out.count; i++) {
            g->places[i] = g->places[i + 1];
            g->first[i] = g->first[i + 1];
        }
        g->first[g->out.count] = nil;
    }
    id<MTLCommandBuffer> bad = first.status == MTLCommandBufferStatusError ? first : cb.status == MTLCommandBufferStatusError ? cb : nil;
    if (bad) {
        fprintf(stderr, "gpu search: %s\n", bad.error.description.UTF8String);
        return -1;
    }
    g->seen = cb;
    if (first) [g->past addObject:first];
    [g->past addObject:cb];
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
        if (out(g) || g->begun.count) return 0;
        id<MTLCommandQueue> queue = [g->dev newCommandQueue], beside = [g->dev newCommandQueue], after = [g->dev newCommandQueue];
        if (!queue || !beside || !after) return 0;
        [queue addResidencySet:g->set];
        [after addResidencySet:g->set];
        g->after = after;
        [beside addResidencySet:g->set];
        [g->set requestResidency];
        if (g->ahead) {  // (none is left waiting in the old one, and none is written down meanwhile)
            os_unfair_lock_lock(&g->voice);
            os_unfair_lock_lock(&g->pen);
            let_go(g);
            id<MTLCommandBuffer> last = g->ring[atomic_load(&g->made) % RING];
            for (double from = now(); last.status < MTLCommandBufferStatusCompleted && last && now() < from + 0.02;) __asm__ volatile("yield");
            g->queue = queue;
            os_unfair_lock_unlock(&g->pen);
            os_unfair_lock_unlock(&g->voice);
        } else {
            g->queue = queue;
        }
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
    if (!out(g)) return 0;
    if (g->ahead && !g->past) {  // (the usual case, and the cheapest look)
        if (g->done[g->mine[0] % 4].signaledValue >= g->mine[0]) {
            g->seen = g->ring[g->mine[0] % RING];
            taken(g);
            return 1;
        }
        if (wait <= 0) return 0;
    }
    @autoreleasepool {
        double from = 0, came = 0;
        id<MTLSharedEvent> event = g->ahead ? g->done[g->mine[0] % 4] : g->events[g->places[0]];
        uint64_t want = g->ahead ? g->mine[0] : g->sent[g->places[0]];
        for (unsigned k = 1;; k++) {
            // The clock first, then how the batch stands, and its event last: another program may hold this thread up at any point, and a batch
            // that ended meanwhile is not lost. One that is done counts as such even if its event never says so.
            bool look = k % 4096 == 0;
            double t = look ? now() : 0;
            MTLCommandBufferStatus s = look ? oldest(g).status : MTLCommandBufferStatusNotEnqueued;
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
        while (out(g) && oldest(g).status >= MTLCommandBufferStatusCompleted) back(g);
        while (g->begun.count && g->begun[0].status >= MTLCommandBufferStatusCompleted) [g->begun removeObjectAtIndex:0];
        [g->past removeAllObjects];
        return out(g) + (int)g->begun.count;
    }
}
// seconds the GPU worked on the hand-overs that came back since the last call; the first call only begins to count
static double worked(Search* g, bool wait, int* n) {
    double sum = 0;
    *n = 0;
    @autoreleasepool {
        if (!g->past) g->past = [NSMutableArray new];
        for (id<MTLCommandBuffer> cb in g->past) {
            if (wait) [cb waitUntilCompleted];
            else if (cb.status < MTLCommandBufferStatusCompleted) break;
            ++*n;
            double from = cb.GPUStartTime > g->last ? cb.GPUStartTime : g->last;
            if (cb.GPUEndTime <= from) continue;
            sum += cb.GPUEndTime - from;
            g->last = cb.GPUEndTime;
        }
        for (int i = 0; i < *n; i++) [g->past removeObjectAtIndex:0];
    }
    return sum;
}
double gm_worked(void* p) {
    int n;
    return worked((__bridge Search*)p, true, &n);
}
// The same without a wait (a hand-over's event is raised some time before its command buffer says it is done, and only then are
// its times known): the first `n` of them, as many as are done.
double gm_spent(void* p, int* n) { return worked((__bridge Search*)p, false, n); }

#include "nine.m"
