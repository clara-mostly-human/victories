// A thin C face on Metal for the Rust side: compile the kernel from source, keep shared
// (CPU and GPU see the same memory) buffers per slot, and run one batch per slot at a time.
// Several slots let the CPU fill one batch while the GPU works through another.

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdint.h>
#include <string.h>
#include <stdlib.h>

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

// ---------------------------------------------------------------- several kernels a batch
// The last-tick games (`last.metal`): each batch runs its kernels one after another over the
// same buffers. The kernels are compiled once for all the queues that use them.

// (31 of them can be bound at a time)
#define NBUF2 184
#define NKERNELS 128
// kept once for a queue, not once a slot: the maps' and rules' tables, the lists of turns, the
// looked-up tables
static inline int shared_buf2(int w) { return w < 4 || w == 5 || w == 8 || w == 9 || w == 16 || w == 17 || (w >= 21 && w <= 25) || (w >= 28 && w <= 31) || w == 46 || w == 47 || (w >= 51 && w <= 55) || (w >= 63 && w <= 76) || (w >= 82 && w <= 86) || (w >= 88 && w <= 90) || w >= 92; }

@interface VLast : NSObject
@property(strong) id<MTLDevice> dev;
@property(strong) id<MTLCommandQueue> queue;
@end
@implementation VLast {
  @public
    NSArray<id<MTLComputePipelineState>>* psos;
    id<MTLBuffer> bufs[NSLOTS][NBUF2];
    char wrapped[NBUF2];
    // (what `vlast_buf` gives back, without a word to Objective-C)
    void* at[NSLOTS][NBUF2];
    size_t len[NSLOTS][NBUF2];
    id<MTLCommandBuffer> pending[NSLOTS];
}
@end

// How many groups of 32 a run has: a number, or where a kernel before it has written it down (0xFF: at that byte of buffer 26;
// 0xFE: of the buffer in the byte after it)
static inline int is_told(uint32_t n) { return n >> 25 == 0x7F; }
static id<MTLBuffer> told_of(VLast* g, int slot, uint32_t n) {
    int w = n >> 24 == 0xFF ? 26 : n >> 16 & 0xFF;
    return g->bufs[shared_buf2(w) ? 0 : slot][w];
}
static uint32_t told(VLast* g, int slot, uint32_t n) { return is_told(n) ? *(const uint32_t*)((const char*)told_of(g, slot, n).contents + (n & 0xFFFF)) : n; }

// `entries`: the kernels' names, in the order they run, with commas between
static NSMutableArray* twins;
void* vlast_open(const char* src, const char* entries, char* err, size_t errlen) {
    static NSArray<id<MTLComputePipelineState>>* kept = nil;
    static id<MTLDevice> dev = nil;
    @autoreleasepool {
        @synchronized([VLast class]) {
            if (!kept) {
                dev = MTLCreateSystemDefaultDevice();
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
                const char* few = getenv("VLAST_TP");
                opts.preprocessorMacros = @{@"TP" : [NSNumber numberWithInt:few ? atoi(few) : 2], @"LEFT" : @1};
                id<MTLLibrary> lib2 = [dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:opts error:&e];
                if (!lib2) {
                    put_err(err, errlen, e ? [e description] : @"compile failed");
                    return NULL;
                }
                // (NAME%: whole games in waves, `wave.metal`)
                opts.preprocessorMacros = @{@"TP" : @8, @"WAVE" : @1};
                id<MTLLibrary> lib3 = [dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:opts error:&e];
                if (!lib3) {
                    put_err(err, errlen, e ? [e description] : @"compile failed");
                    return NULL;
                }
                NSMutableArray* all = [NSMutableArray new];
                for (NSString* name in [[NSString stringWithUTF8String:entries] componentsSeparatedByString:@","]) {
                    id<MTLFunction> fn = [name hasSuffix:@"@"] ? [lib2 newFunctionWithName:[name substringToIndex:name.length - 1]] : [name hasSuffix:@"%"] ? [lib3 newFunctionWithName:[name substringToIndex:name.length - 1]] : [lib newFunctionWithName:name];
                    NSRange cut = [name rangeOfString:@"#"];
                    if (cut.length) {
                        if (!getenv("VLAST_TRY")) {
                            [all addObject:all.firstObject];
                            continue;
                        }
                        opts.preprocessorMacros = @{@"TP" : @2, @"LEFT" : @1, @"STOP" : [name substringFromIndex:cut.location + 1]};
                        fn = [[dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:opts error:&e] newFunctionWithName:[name substringToIndex:cut.location]];
                    }
                    id<MTLComputePipelineState> pso = fn ? [dev newComputePipelineStateWithFunction:fn error:&e] : nil;
                    if (getenv("VLAST_PSO")) fprintf(stderr, "%s: %lu threads a group\n", name.UTF8String, (unsigned long)pso.maxTotalThreadsPerThreadgroup);
                    if (!pso) {
                        put_err(err, errlen, e ? [e description] : [@"no kernel " stringByAppendingString:name]);
                        return NULL;
                    }
                    [all addObject:pso];
                }
                kept = all;
                // (VLAST_TWIN=FILE:KERNEL%,KERNEL%: those as that source has them too, to run beside the real ones: `one_by_one`)
                const char* two = getenv("VLAST_TWIN");
                if (two) {
                    NSString* t = [NSString stringWithUTF8String:two];
                    NSRange cut = [t rangeOfString:@":" options:NSBackwardsSearch];
                    opts.preprocessorMacros = @{@"TP" : @8, @"WAVE" : @1};
                    id<MTLLibrary> lib4 = [dev newLibraryWithSource:[NSString stringWithContentsOfFile:[t substringToIndex:cut.location] encoding:NSUTF8StringEncoding error:&e] options:opts error:&e];
                    if (!lib4) {
                        put_err(err, errlen, e ? [e description] : @"compile failed");
                        return NULL;
                    }
                    NSArray* names = [[t substringFromIndex:cut.location + 1] componentsSeparatedByString:@","];
                    twins = [NSMutableArray new];
                    for (NSString* name in [[NSString stringWithUTF8String:entries] componentsSeparatedByString:@","]) {
                        id pso = [names containsObject:name] ? [dev newComputePipelineStateWithFunction:[lib4 newFunctionWithName:[name substringToIndex:name.length - 1]] error:&e] : nil;
                        [twins addObject:pso ? pso : (id)[NSNull null]];
                    }
                }
            }
        }
        VLast* g = [VLast new];
        g.dev = dev;
        g.queue = [dev newCommandQueue];
        g->psos = kept;
        return (__bridge_retained void*)g;
    }
}

void vlast_close(void* p) {
    if (!p) return;
    VLast* g = (__bridge_transfer VLast*)p;
    for (int s = 0; s < NSLOTS; s++) {
        if (g->pending[s]) [g->pending[s] waitUntilCompleted];
    }
    // (what was made without a pool around it hangs on to this thread's until it ends)
    @autoreleasepool {
        for (int s = 0; s < NSLOTS; s++) for (int w = 0; w < NBUF2; w++) g->bufs[s][w] = nil;
    }
    g = nil;
}

// What all buffers may take together: 58% of the Mac's memory, 10 GB of 16 (VLAST_MOST_GB: less than that). Buffers for more than there is
// stay in the GPU's hands even when the program is stopped, and nothing else on that Mac has any memory until it is started again.
static size_t most_memory(void) {
    static size_t most = 0;
    if (!most) {
        size_t limit = (size_t)([NSProcessInfo processInfo].physicalMemory * 0.58);
        const char* less = getenv("VLAST_MOST_GB");
        const double gb = less ? atof(less) : 0;
        most = gb > 0 && gb * 1e9 < limit ? (size_t)(gb * 1e9) : limit;
    }
    return most;
}

void* vlast_buf(void* p, int slot, int which, size_t bytes) {
    __unsafe_unretained VLast* g = (__bridge __unsafe_unretained VLast*)p;
    if (slot < 0 || slot >= NSLOTS || which < 0 || which >= NBUF2) return NULL;
    if (shared_buf2(which)) slot = 0;
    if (bytes < 16) bytes = 16;
    if (g->len[slot][which] >= bytes) return g->at[slot][which];
    id<MTLBuffer> b = g->bufs[slot][which];
    if (!b || b.length < bytes) {
        size_t cap = b ? b.length : 0;
        size_t want = cap * 2 > bytes ? cap * 2 : bytes;
        const size_t there = g.dev.currentAllocatedSize, most = most_memory();
        if (there + want > most) want = bytes;
        if (there + want > most) {
            fprintf(stderr, "buffer %d: %.2f GB more on top of %.2f GB is over the limit of %.2f GB for this Mac: give the solver less room\n", which, want * 1e-9, there * 1e-9, most * 1e-9);
            return NULL;
        }
        id<MTLBuffer> nb;
        @autoreleasepool { nb = [g.dev newBufferWithLength:want options:MTLResourceStorageModeShared]; }
        if (!nb) return NULL;
        // (what a trip on its way still writes there would be lost)
        if (b && shared_buf2(which)) {
            for (int s = 0; s < NSLOTS; s++) if (g->pending[s]) [g->pending[s] waitUntilCompleted];
        }
        if (b) memcpy(nb.contents, b.contents, b.length);
        g->bufs[slot][which] = nb;
        b = nb;
    }
    g->len[slot][which] = b.length;
    return g->at[slot][which] = b.contents;
}

// Bytes of each buffer, all slots together (the caller's own memory is not among them).
void vlast_bytes(void* p, uint64_t* out) {
    VLast* g = (__bridge VLast*)p;
    for (int w = 0; w < NBUF2; w++) {
        out[w] = 0;
        for (int s = 0; s < (shared_buf2(w) ? 1 : NSLOTS); s++) if (g->bufs[s][w] && !g->wrapped[w]) out[w] += g->bufs[s][w].length;
    }
}

// Memory of the caller's as a shared buffer (whole pages; it must outlive the queue).
int vlast_wrap(void* p, int which, void* at, size_t bytes) {
    VLast* g = (__bridge VLast*)p;
    if (which < 0 || which >= NBUF2 || !shared_buf2(which)) return -1;
    id<MTLBuffer> b = [g.dev newBufferWithBytesNoCopy:at length:bytes options:MTLResourceStorageModeShared deallocator:nil];
    if (!b) return -2;
    g->bufs[0][which] = b;
    g->wrapped[which] = 1;
    g->len[0][which] = 0;
    return 0;
}

// With VLAST_PROF set: each kernel of some batches as a batch of its own, and how long each took in all.
static double prof_ms[NKERNELS];
static uint64_t prof_runs[NKERNELS];
static uint64_t prof_items[NKERNELS];   // (one by one only: threads, or groups where a kernel before it says how many)
void vlast_prof(double* ms, uint64_t* runs) {
    memcpy(ms, prof_ms, sizeof prof_ms);
    memcpy(runs, prof_runs, sizeof prof_runs);
}
// VLAST_DUMP=NUMBER:LEAST:SKIP:FOLDER,..., with VLAST_PROF: every buffer as it is before the first
// run of that kernel with so many groups of 32 (or threads), after SKIP of them, one file each.
static void dump(VLast* g, int slot, id<MTLBuffer> __strong* at, uint32_t which, uint32_t n) {
    static int asked = -1, done[8];
    static unsigned number[8], least[8], skip[8];
    static char all[8][512];
    if (asked < 0) {
        asked = 0;
        const char* e = getenv("VLAST_DUMP");
        while (e && asked < 8 && sscanf(e, "%u:%u:%u:%500[^,]", &number[asked], &least[asked], &skip[asked], all[asked]) == 4) {
            asked++;
            e = strchr(e, ',');
            if (e) e++;
        }
    }
    int i = 0;
    while (i < asked && (done[i] || which != number[i])) i++;
    if (i == asked) return;
    uint32_t has = told(g, slot, n);
    if (has < least[i] || skip[i]-- > 0) return;
    done[i] = 1;
    const char* to = all[i];
    char name[600];
    for (int w = 0; w < 31; w++) {
        snprintf(name, sizeof name, "%s/b%02d.bin", to, w);
        FILE* f = fopen(name, "wb");
        if (!f) return;
        fwrite(at[w].contents, 1, at[w].length, f);
        fclose(f);
    }
    snprintf(name, sizeof name, "%s/what.txt", to);
    FILE* f = fopen(name, "w");
    if (!f) return;
    fprintf(f, "%u %u %u\n", which, n, has);
    fclose(f);
    fprintf(stderr, "dumped kernel %u, %u\n", which, has);
}
// VLAST_TAKE=LEAST:SKIP:FOLDER,..., with VLAST_PROF: all that the last ticks of a trip work on, as it is before
// the first of their kernels (`miss_groups`) in a trip with so many misses, for `accel/src/replay.m`.
static void take(VLast* g, int slot, id<MTLBuffer> __strong* at, const uint32_t* what, int runs, NSUInteger miss, NSUInteger fill) {
    static int asked = -1, done[8];
    static unsigned least[8], skip[8];
    static char all[8][512];
    if (asked < 0) {
        asked = 0;
        const char* e = getenv("VLAST_TAKE");
        while (e && asked < 8 && sscanf(e, "%u:%u:%500[^,]", &least[asked], &skip[asked], all[asked]) == 3) {
            asked++;
            e = strchr(e, ',');
            if (e) e++;
        }
    }
    if (what[0] != miss) return;
    int i = 0;
    uint32_t has = *(const uint32_t*)at[26].contents;
    while (i < asked && done[i]) i++;
    if (i == asked || has < least[i] || skip[i]-- > 0) return;
    done[i] = 1;
    char name[600];
    snprintf(name, sizeof name, "%s/what.txt", all[i]);
    FILE* f = fopen(name, "w");
    if (!f) return;
    char need[NBUF2 + 1000] = {0};
    for (int w = 0; w < 31; w++) {
        for (int b = 0; b < NBUF2; b++) {
            if (g->bufs[shared_buf2(b) ? 0 : slot][b] == at[w]) {
                fprintf(f, "%u %d\n", 1u << 31 | w, b);
                need[b] = 1;
                break;
            }
        }
    }
    for (int k = 0; k < runs; k++) {
        fprintf(f, "%u %u\n", what[2 * k], what[2 * k + 1]);
        if (what[2 * k] >> 31) need[what[2 * k + 1]] = 1;
        if (what[2 * k] == fill) break;
    }
    fclose(f);
    for (int b = 0; b < NBUF2; b++) {
        id<MTLBuffer> m = need[b] ? g->bufs[shared_buf2(b) ? 0 : slot][b] : nil;
        if (!m) continue;
        snprintf(name, sizeof name, "%s/b%02d.bin", all[i], b);
        f = fopen(name, "wb");
        if (!f) return;
        // (what is nothing at the end is left out: its length goes first)
        const uint64_t* v = m.contents;
        uint64_t len = m.length, n = len / 8;
        while (n > 0 && v[n - 1] == 0) n--;
        fwrite(&len, 8, 1, f);
        fwrite(v, 8, n, f);
        fclose(f);
    }
    fprintf(stderr, "took a trip with %u misses\n", has);
}
static int one_by_one(void* p, int slot, const uint32_t* what, int runs) {
    VLast* g = (__bridge VLast*)p;
    id<MTLBuffer> at[31];
    for (int w = 0; w < 31; w++) {
        int s = shared_buf2(w) ? 0 : slot;
        if (!g->bufs[s][w]) vlast_buf(p, slot, w, 16);
        at[w] = g->bufs[s][w];
    }
    for (int k = 0; k < runs; k++) {
        uint32_t which = what[2 * k], n = what[2 * k + 1];
        if (n == 0) continue;
        if (which >> 31) {
            int s = shared_buf2(n) ? 0 : slot;
            if (!g->bufs[s][n]) vlast_buf(p, slot, n, 16);
            at[which & 0xFF] = g->bufs[s][n];
            continue;
        }
        dump(g, slot, at, which, n);
        take(g, slot, at, what + 2 * k, runs - k, 9, 27);
        // (a twin: the real one, the twin, the real one again, all on the same; and is what they leave at places 8 and 9 the same?)
        const int two = twins && twins[which] != [NSNull null];
        double took[3] = {0};
        void* left[2] = {0};
        size_t many[2] = {0};
        id<MTLCommandBuffer> cb = nil;
        for (int t = two ? 0 : 2; t < 3; t++) {
            cb = [g.queue commandBuffer];
            id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
            for (int w = 0; w < 31; w++) [enc setBuffer:at[w] offset:0 atIndex:w];
            id<MTLComputePipelineState> pso = t == 1 ? twins[which] : g->psos[which];
            [enc setComputePipelineState:pso];
            if (is_told(n)) {
                [enc dispatchThreadgroupsWithIndirectBuffer:told_of(g, slot, n) indirectBufferOffset:n & 0xFFFF threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
            } else {
                NSUInteger tg = pso.maxTotalThreadsPerThreadgroup < 64 ? pso.maxTotalThreadsPerThreadgroup : 64;
                [enc dispatchThreads:MTLSizeMake(n, 1, 1) threadsPerThreadgroup:MTLSizeMake(tg, 1, 1)];
            }
            [enc endEncoding];
            [cb commit];
            [cb waitUntilCompleted];
            took[t] = (cb.GPUEndTime - cb.GPUStartTime) * 1000.0;
            if (!two || t == 0) continue;
            for (int k = 0; k < 2; k++) {
                if (t == 1) {
                    many[k] = MIN(at[8 + k].length, (size_t)told(g, slot, n) * (k ? 128 : 32));
                    left[k] = malloc(many[k]);
                    memcpy(left[k], at[8 + k].contents, many[k]);
                } else {
                    unsigned other = 0;
                    const uint32_t *a = left[k], *b = at[8 + k].contents;
                    for (size_t i = 0; i < many[k] / 4; i++) other += a[i] != b[i];
                    free(left[k]);
                    if (k == 0) fprintf(stderr, "TWIN %u %u %u %.4f %.4f %u", which, *(const uint32_t*)at[25].contents, told(g, slot, n), took[1], took[2], other);
                    else fprintf(stderr, " %u\n", other);
                }
            }
        }
        prof_ms[which % NKERNELS] += (cb.GPUEndTime - cb.GPUStartTime) * 1000.0;
        prof_runs[which % NKERNELS]++;
        prof_items[which % NKERNELS] += told(g, slot, n);
        // (VLAST_EACH=NUMBER: every run of that one)
        static int each = -2;
        if (each == -2) each = getenv("VLAST_EACH") ? atoi(getenv("VLAST_EACH")) : -1;
        if ((int)which == each) fprintf(stderr, "EACH %u %.3f\n", told(g, slot, n), (cb.GPUEndTime - cb.GPUStartTime) * 1000.0);
        // (VLAST_RUNS: every run of each, with the layer it is of)
        static int runs_too = -1;
        if (runs_too < 0) runs_too = getenv("VLAST_RUNS") != NULL;
        if (runs_too) fprintf(stderr, "RUN %u %u %u %.4f\n", which, *(const uint32_t*)at[25].contents, told(g, slot, n), (cb.GPUEndTime - cb.GPUStartTime) * 1000.0);
        g->pending[slot] = cb;
    }
    // (so far, now and then: of a run that is stopped there is no end)
    static int batches = 0;
    static int often = 0;
    if (often == 0) often = atoi(getenv("VLAST_PROF")) >= 32 ? 20 : 200;
    if (++batches % often == 0) {
        fprintf(stderr, "PROF %d", batches);
        for (int k = 0; k < NKERNELS; k++) if (prof_runs[k]) fprintf(stderr, " %d:%.1f:%llu:%llu", k, prof_ms[k], prof_runs[k], prof_items[k]);
        fprintf(stderr, "\n");
    }
    return 0;
}

// The same in one batch, by the GPU's own clock at both ends of each kernel. As a batch of its own a kernel that has
// nothing to do, or little, still shows 40 to 250 us: what it takes to start one, which a trip pays once.
static int by_clock(void* p, int slot, const uint32_t* what, int runs) {
    VLast* g = (__bridge VLast*)p;
    static id<MTLCounterSampleBuffer> marks = nil;
    enum { MARKS = 4096 };
    if (!marks) {
        for (id<MTLCounterSet> c in g.dev.counterSets) {
            if (![c.name isEqualToString:MTLCommonCounterSetTimestamp]) continue;
            MTLCounterSampleBufferDescriptor* d = [MTLCounterSampleBufferDescriptor new];
            d.counterSet = c;
            d.storageMode = MTLStorageModeShared;
            d.sampleCount = MARKS;
            marks = [g.dev newCounterSampleBufferWithDescriptor:d error:nil];
        }
        if (!marks) return one_by_one(p, slot, what, runs);
    }
    id<MTLBuffer> at[31];
    for (int w = 0; w < 31; w++) {
        int s = shared_buf2(w) ? 0 : slot;
        if (!g->bufs[s][w]) vlast_buf(p, slot, w, 16);
        at[w] = g->bufs[s][w];
    }
    static uint32_t of[MARKS / 2];
    for (int from = 0; from < runs;) {
        id<MTLCommandBuffer> cb = [g.queue commandBuffer];
        int m = 0, k = from;
        for (; k < runs && m < MARKS; k++) {
            uint32_t which = what[2 * k], n = what[2 * k + 1];
            if (n == 0) continue;
            if (which >> 31) {
                int s = shared_buf2(n) ? 0 : slot;
                if (!g->bufs[s][n]) vlast_buf(p, slot, n, 16);
                at[which & 0xFF] = g->bufs[s][n];
                continue;
            }
            MTLComputePassDescriptor* d = [MTLComputePassDescriptor computePassDescriptor];
            d.sampleBufferAttachments[0].sampleBuffer = marks;
            d.sampleBufferAttachments[0].startOfEncoderSampleIndex = m;
            d.sampleBufferAttachments[0].endOfEncoderSampleIndex = m + 1;
            of[m / 2] = which;
            m += 2;
            id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoderWithDescriptor:d];
            for (int w = 0; w < 31; w++) [enc setBuffer:at[w] offset:0 atIndex:w];
            id<MTLComputePipelineState> pso = g->psos[which];
            [enc setComputePipelineState:pso];
            if (is_told(n)) {
                [enc dispatchThreadgroupsWithIndirectBuffer:told_of(g, slot, n) indirectBufferOffset:n & 0xFFFF threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
            } else {
                NSUInteger tg = pso.maxTotalThreadsPerThreadgroup < 64 ? pso.maxTotalThreadsPerThreadgroup : 64;
                [enc dispatchThreads:MTLSizeMake(n, 1, 1) threadsPerThreadgroup:MTLSizeMake(tg, 1, 1)];
            }
            [enc endEncoding];
        }
        from = k;
        [cb commit];
        [cb waitUntilCompleted];
        g->pending[slot] = cb;
        NSData* got = [marks resolveCounterRange:NSMakeRange(0, m)];
        const MTLCounterResultTimestamp* c = got.bytes;
        static uint64_t newest = 0;
        uint64_t before = 0;
        for (int i = 0; i < m; i += 2) {
            uint64_t a = c[i].timestamp, b = c[i + 1].timestamp;
            prof_runs[of[i / 2] % NKERNELS]++;
            // (one of no groups leaves the times of a batch before, or none)
            if (a <= newest || b + 1 < 2 || b < a || a + 1 < 2) continue;
            newest = b;
            // (from the end of the one before: they wait for each other)
            prof_ms[of[i / 2] % NKERNELS] += (double)(b - (before ? before : a)) * 1e-6;
            before = b;
        }
    }
    static int batches = 0;
    if (++batches % 20 == 0) {
        fprintf(stderr, "PROF %d", batches);
        for (int k = 0; k < NKERNELS; k++) if (prof_runs[k]) fprintf(stderr, " %d:%.1f:%llu", k, prof_ms[k], prof_runs[k]);
        fprintf(stderr, "\n");
    }
    return 0;
}

// Runs `runs` kernels one after another, each given as its number and its threads; returns at once.
int vlast_commit(void* p, int slot, const uint32_t* what, int runs) {
    VLast* g = (__bridge VLast*)p;
    if (slot < 0 || slot >= NSLOTS || g->pending[slot]) return -1;
    // (VLAST_PROF=16: one batch in 16, with nothing beside it)
    static int prof = -1, nth = 0;
    if (prof < 0) prof = getenv("VLAST_PROF") ? atoi(getenv("VLAST_PROF")) : 0;
    @autoreleasepool {
        if (prof > 0 && ++nth % prof == 0) {
            for (int s = 0; s < NSLOTS; s++) if (g->pending[s]) [g->pending[s] waitUntilCompleted];
            static int alone = -1;
            if (alone < 0) alone = getenv("VLAST_ALONE") || getenv("VLAST_DUMP") || getenv("VLAST_TAKE") || getenv("VLAST_EACH") || getenv("VLAST_RUNS") || getenv("VLAST_TWIN");
            return (alone ? one_by_one : by_clock)(p, slot, what, runs);
        }
        id<MTLCommandBuffer> cb = [g.queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
        for (int w = 0; w < 31; w++) {
            int s = shared_buf2(w) ? 0 : slot;
            if (!g->bufs[s][w]) vlast_buf(p, slot, w, 16);
            [enc setBuffer:g->bufs[s][w] offset:0 atIndex:w];
        }
        for (int k = 0; k < runs; k++) {
            uint32_t which = what[2 * k], n = what[2 * k + 1];
            if (n == 0) continue;
            // (from here on another buffer in this place)
            if (which >> 31) {
                int s = shared_buf2(n) ? 0 : slot;
                if (!g->bufs[s][n]) vlast_buf(p, slot, n, 16);
                [enc setBuffer:g->bufs[s][n] offset:0 atIndex:which & 0xFF];
                continue;
            }
            id<MTLComputePipelineState> pso = g->psos[which];
            [enc setComputePipelineState:pso];
            // (as many groups of 32 as a kernel before it has written down)
            if (is_told(n)) {
                [enc dispatchThreadgroupsWithIndirectBuffer:told_of(g, slot, n) indirectBufferOffset:n & 0xFFFF threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
                continue;
            }
            NSUInteger tg = pso.maxTotalThreadsPerThreadgroup < 64 ? pso.maxTotalThreadsPerThreadgroup : 64;
            [enc dispatchThreads:MTLSizeMake(n, 1, 1) threadsPerThreadgroup:MTLSizeMake(tg, 1, 1)];
        }
        [enc endEncoding];
        [cb commit];
        g->pending[slot] = cb;
    }
    return 0;
}

int vlast_ready(void* p, int slot) {
    VLast* g = (__bridge VLast*)p;
    id<MTLCommandBuffer> cb = g->pending[slot];
    return !cb || cb.status == MTLCommandBufferStatusCompleted || cb.status == MTLCommandBufferStatusError;
}

int vlast_wait(void* p, int slot, double* gpu_ms) {
    VLast* g = (__bridge VLast*)p;
    if (slot < 0 || slot >= NSLOTS) return -1;
    id<MTLCommandBuffer> cb = g->pending[slot];
    if (gpu_ms) *gpu_ms = 0;
    if (!cb) return 0;
    [cb waitUntilCompleted];
    g->pending[slot] = nil;
    if (gpu_ms) *gpu_ms = (cb.GPUEndTime - cb.GPUStartTime) * 1000.0;
    return cb.status == MTLCommandBufferStatusCompleted ? 0 : (int)cb.status + 100;
}
