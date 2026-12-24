// replay SRCDIR_A SRCDIR_B REPS TAKE...: the last ticks of trips taken with VLAST_TAKE, with the kernels of two source folders in turn.
// SRCDIR/run.txt: the kernels in order as `chain` has them ("NAME N" or "@PLACE BUFFER"), written by replay_list.py; the kernels are compiled as last.rs does.
// Prints each kernel's median ms with A and B, all in one batch too, and checks that both leave the same answers.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { char name[64]; uint32_t which, n, tag; id<MTLComputePipelineState> __unsafe_unretained pso; } Run;
typedef struct { Run r[200]; int n; NSMutableArray* keep; } Side;
static id<MTLDevice> dev;
static id<MTLCommandQueue> queue;
static Side side[2];
static void load(const char* dir, int which) {
    #define s side[which]
    s.keep = [NSMutableArray new];
    NSString* d = [NSString stringWithUTF8String:dir];
    NSMutableString* src = [NSMutableString new];
    for (NSString* f in @[@"step", @"last", @"cells", @"chain", @"stand", @"sides", @"ones", @"stands", @"mixed", @"duo", @"trio", @"twos"]) {
        NSString* t = [NSString stringWithContentsOfFile:[NSString stringWithFormat:@"%@/%@.metal", d, f] encoding:NSUTF8StringEncoding error:nil];
        if (!t && [f hasPrefix:@"stand"]) continue;
        if (!t) { fprintf(stderr, "no %s in %s\n", f.UTF8String, dir); exit(1); }
        [src appendString:t];
    }
    NSError* e = nil;
    MTLCompileOptions* o = [MTLCompileOptions new];
    o.mathMode = MTLMathModeSafe;
    o.preprocessorMacros = @{@"TP" : @2, @"LEFT" : @1};
    id<MTLLibrary> lib = [dev newLibraryWithSource:src options:o error:&e];
    if (!lib) { fprintf(stderr, "%s\n", e.description.UTF8String); exit(1); }
    FILE* f = fopen([d stringByAppendingString:@"/run.txt"].UTF8String, "r");
    if (!f) { fprintf(stderr, "no run.txt in %s\n", dir); exit(1); }
    char a[64]; unsigned n;
    while (fscanf(f, "%63s %u", a, &n) == 2) {
        Run* r = &s.r[s.n++];
        strcpy(r->name, a); r->n = n;
        if (a[0] == '@') { r->which = 1u << 31 | atoi(a + 1); continue; }
        id<MTLComputePipelineState> p = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:[NSString stringWithUTF8String:a]] error:&e];
        if (!p) { fprintf(stderr, "%s: %s\n", a, e.description.UTF8String); exit(1); }
        [s.keep addObject:p]; r->pso = p;
        if (getenv("PSO")) printf("%s: %lu threads, %lu bytes a group\n", a, (unsigned long)p.maxTotalThreadsPerThreadgroup, (unsigned long)p.staticThreadgroupMemoryLength);
    }
    fclose(f);
    #undef s
}
// (each kernel in an encoder of its own, all in one command buffer, with the GPU's clock at both ends of each)
static id<MTLCounterSampleBuffer> marks;
static void open_marks(void) {
    for (id<MTLCounterSet> c in dev.counterSets) if ([c.name isEqualToString:MTLCommonCounterSetTimestamp]) {
        MTLCounterSampleBufferDescriptor* d = [MTLCounterSampleBufferDescriptor new];
        d.counterSet = c; d.storageMode = MTLStorageModeShared; d.sampleCount = 4096;
        NSError* e = nil;
        marks = [dev newCounterSampleBufferWithDescriptor:d error:&e];
        if (!marks) { fprintf(stderr, "%s\n", e.description.UTF8String); exit(1); }
    }
    if (!marks || ![dev supportsCounterSampling:MTLCounterSamplingPointAtStageBoundary]) { fprintf(stderr, "no clock to read\n"); exit(1); }
}
static id<MTLBuffer> buf[96];
static void* first[96];
static uint32_t start[31];
static void put(id<MTLComputeCommandEncoder> enc, id<MTLBuffer> __strong* at, Run* r) {
    for (int w = 0; w < 31; w++) if (at[w]) [enc setBuffer:at[w] offset:0 atIndex:w];
    [enc setComputePipelineState:r->pso];
    if (r->n >> 24 == 0xFF) {
        [enc dispatchThreadgroupsWithIndirectBuffer:buf[26] indirectBufferOffset:r->n & 0xFFFF threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
    } else {
        NSUInteger tg = r->pso.maxTotalThreadsPerThreadgroup < 64 ? r->pso.maxTotalThreadsPerThreadgroup : 64;
        [enc dispatchThreads:MTLSizeMake(r->n, 1, 1) threadsPerThreadgroup:MTLSizeMake(tg, 1, 1)];
    }
}
static int cmp(const void* a, const void* b) { double x = *(double*)a, y = *(double*)b; return x < y ? -1 : x > y; }
static double med(double* v, int n) { qsort(v, n, 8, cmp); return v[n / 2]; }
int main(int argc, char** argv) {
    @autoreleasepool {
        dev = MTLCreateSystemDefaultDevice(); queue = [dev newCommandQueue];
        open_marks(); load(argv[1], 0); load(argv[2], 1);
        int reps = atoi(argv[3]);
        for (int t = 4; t < argc; t++) {
            static uint32_t where[31]; uint32_t a, b; char name[600];
            snprintf(name, sizeof name, "%s/what.txt", argv[t]);
            FILE* f = fopen(name, "r"); if (!f) { fprintf(stderr, "no %s\n", name); return 1; }
            for (int k = 0; k < 31 && fscanf(f, "%u %u", &a, &b) == 2; k++) { if (!(a >> 31)) break; where[a & 0xFF] = b; }
            fclose(f);
            for (int w = 0; w < 96; w++) {
                buf[w] = nil; free(first[w]); first[w] = NULL;
                snprintf(name, sizeof name, "%s/b%02d.bin", argv[t], w);
                f = fopen(name, "rb"); if (!f) continue;
                uint64_t len; if (fread(&len, 8, 1, f) != 1) return 1;
                buf[w] = [dev newBufferWithLength:len options:MTLResourceStorageModeShared];
                fread(buf[w].contents, 1, len, f); fclose(f);
                if (len < (70u << 20)) { first[w] = malloc(len); memcpy(first[w], buf[w].contents, len); }
            }
            uint32_t misses = *(uint32_t*)buf[26].contents;
            for (int s = 0; s < 2; s++) for (int k = 0; k < side[s].n; k++) if (!strcmp(side[s].r[k].name, "line_clear")) side[s].r[k].n = ((uint32_t*)buf[26].contents)[side[s].r[k].n == 1 || side[s].r[k].tag == 1 ? (side[s].r[k].tag = 1, 26) : (side[s].r[k].tag = 2, 39)] + 1;
            static double ms[2][200][64], whole[2][64];  static uint32_t groups[2][200];
            void* answers[2] = {0, 0};
            // (put back by the GPU itself, and all rounds in a row: with a pause between them its clock falls to a quarter)
            static int back[8] = {20, 22, 26, 27, 31, 40, 46, 93}, ans = 20;
            if (getenv("BACK")) { char* e = getenv("BACK"); for (int i = 0; i < 8; i++) { back[i] = *e ? (int)strtol(e, &e, 10) : 95; if (*e == ',') e++; } }
            if (getenv("ANS")) ans = atoi(getenv("ANS"));
            id<MTLBuffer> kept[8];
            for (int i = 0; i < 8; i++) kept[i] = first[back[i]] ? [dev newBufferWithBytes:first[back[i]] length:buf[back[i]].length options:MTLResourceStorageModeShared] : nil;
            int runs = 0; for (int k = 0; k < side[0].n; k++) runs += side[0].r[k].pso != nil;
            int runs1 = 0; for (int k = 0; k < side[1].n; k++) runs1 += side[1].r[k].pso != nil;
            int most = 4096 / (2 * (runs + runs1)); if (reps > most) reps = most; if (reps > 60) reps = 60;
            for (int one = 0; one < 2; one++) for (int go = 0; go < 2; go++) @autoreleasepool {
                // (the first time through only wakes it up)
                id<MTLCommandBuffer> cbs[130]; int m = 0;
                for (int rep = 0; rep < reps; rep++) for (int q = 0; q < 2; q++) {
                    int s = (rep & 1) ? 1 - q : q;
                    id<MTLCommandBuffer> pre = [queue commandBuffer];
                    id<MTLBlitCommandEncoder> bl = [pre blitCommandEncoder];
                    for (int i = 0; i < 8; i++) if (kept[i]) [bl copyFromBuffer:kept[i] sourceOffset:0 toBuffer:buf[back[i]] destinationOffset:0 size:kept[i].length];
                    [bl endEncoding]; [pre commit];
                    id<MTLCommandBuffer> cb = [queue commandBuffer]; cbs[2 * rep + s] = cb;
                    id<MTLBuffer> at[31];
                    for (int w = 0; w < 31; w++) at[w] = buf[where[w]];
                    id<MTLComputeCommandEncoder> enc = one ? [cb computeCommandEncoder] : nil;
                    for (int k = 0; k < side[s].n; k++) {
                        Run* r = &side[s].r[k];
                        if (r->which >> 31) { at[r->which & 0xFF] = buf[r->n]; continue; }
                        if (one) { put(enc, at, r); continue; }
                        MTLComputePassDescriptor* d = [MTLComputePassDescriptor computePassDescriptor];
                        d.sampleBufferAttachments[0].sampleBuffer = marks;
                        d.sampleBufferAttachments[0].startOfEncoderSampleIndex = m++;
                        d.sampleBufferAttachments[0].endOfEncoderSampleIndex = m++;
                        enc = [cb computeCommandEncoderWithDescriptor:d];
                        put(enc, at, r); [enc endEncoding]; enc = nil;
                    }
                    if (enc) [enc endEncoding];
                    [cb commit];
                    if (go == 0 && rep == 0 && one == 0) {
                        [cb waitUntilCompleted];
                        for (int k = 0; k < side[s].n; k++) { Run* r = &side[s].r[k]; groups[s][k] = r->n >> 24 == 0xFF ? *(uint32_t*)((char*)buf[26].contents + (r->n & 0xFFFF)) : r->n; }
                        answers[s] = malloc(buf[ans].length); memcpy(answers[s], buf[ans].contents, buf[ans].length);
                    }
                }
                [cbs[2 * reps - 2] waitUntilCompleted]; [cbs[2 * reps - 1] waitUntilCompleted];
                if (go == 0) continue;
                NSData* got = one ? nil : [marks resolveCounterRange:NSMakeRange(0, m)];
                const MTLCounterResultTimestamp* c = got.bytes; m = 0;
                for (int rep = 0; rep < reps; rep++) for (int q = 0; q < 2; q++) {
                    int s = (rep & 1) ? 1 - q : q; id<MTLCommandBuffer> cb = cbs[2 * rep + s];
                    if (cb.status != MTLCommandBufferStatusCompleted) { fprintf(stderr, "failed: %s\n", cb.error.description.UTF8String); return 1; }
                    if (one) { whole[s][rep] = (cb.GPUEndTime - cb.GPUStartTime) * 1000; continue; }
                    uint64_t before = c[m].timestamp;
                    for (int k = 0; k < side[s].n; k++) {
                        if (side[s].r[k].which >> 31) continue;
                        uint64_t end = c[m + 1].timestamp; m += 2;
                        // (one of no groups has no time)
                        ms[s][k][rep] = end + 1 == 0 || end == 0 ? 0 : (double)(end - before) * 1e-6;
                        if (!(end + 1 == 0 || end == 0)) before = end;
                    }
                }
            }
            uint32_t* c = buf[26].contents;
            printf("%s: %u misses, %u last ticks, %u pairs, %u turns, %u mixed, %u lists, %u hard, %u stands\n", argv[t], misses, c[5], c[6], c[8], c[27], c[31], c[40], c[92]);
            double sum[2] = {0, 0};
            for (int s = 0; s < 2; s++) for (int k = 0; k < side[s].n; k++) if (side[s].r[k].pso) { ms[s][k][0] = med(ms[s][k], reps); sum[s] += ms[s][k][0]; }
            for (int s = 0; s < 2; s++) for (int k = 0; k < side[s].n; k++) if (side[s].r[k].pso) {
                int o = -1; for (int j = 0; j < side[1 - s].n; j++) if (!strcmp(side[1 - s].r[j].name, side[s].r[k].name)) { o = j; break; }
                if (s == 1 && o >= 0) continue;
                double x = ms[s][k][0], y = o >= 0 ? ms[1 - s][o][0] : 0;
                if (x > 0.004 || y > 0.004) printf("  %-16s %6u  %7.1f us  %7.1f us\n", side[s].r[k].name, groups[s][k], 1000 * (s ? y : x), 1000 * (s ? x : y));
            }
            printf("  sum %.1f %.1f us; in one batch %.1f %.1f us\n", 1000 * sum[0], 1000 * sum[1], 1000 * med(whole[0], reps), 1000 * med(whole[1], reps));
            uint32_t n = 0, bad = 0; uint64_t* p = answers[0], * r = answers[1];
            for (size_t i = 0; i < buf[ans].length / 8; i++) { n += p[i] != ((uint64_t*)first[ans])[i]; bad += p[i] != r[i]; }
            printf("  cells: %u words written, %u differ\n", n, bad);
        }
    }
    return 0;
}
