// wave SRCDIR REPS COPIES TAKE...: a saved round's last ticks as one wave (rows.metal), checked against and timed beside today's kernels.
// SRCDIR/run.txt as for replay.m. env LANE_GROUP=N threads a group; MACROS=NAME=V,...
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#define GOPEN 156ul
typedef struct { char name[64]; uint32_t n; int place; id<MTLComputePipelineState> __unsafe_unretained pso; } Run;
static id<MTLDevice> dev; static id<MTLCommandQueue> queue; static id<MTLLibrary> lib; static NSMutableArray* keep;
static Run r[200]; static int nr;
static id<MTLBuffer> buf[96], first[96];
static uint32_t where[31];
static id<MTLComputePipelineState> pso(const char* a) {
    NSError* e = nil;
    id<MTLComputePipelineState> p = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:[NSString stringWithUTF8String:a]] error:&e];
    if (!p) { fprintf(stderr, "%s: %s\n", a, e.description.UTF8String); exit(1); }
    [keep addObject:p]; return p;
}
static id<MTLBuffer> room(size_t n) { id<MTLBuffer> b = [dev newBufferWithLength:n options:MTLResourceStorageModeShared]; memset(b.contents, 0, n); return b; }
static int cmp(const void* a, const void* b) { double x = *(double*)a, y = *(double*)b; return x < y ? -1 : x > y; }
static double med(double* v, int n) { qsort(v, n, 8, cmp); return v[n / 2]; }
int main(int argc, char** argv) { @autoreleasepool {
    dev = MTLCreateSystemDefaultDevice(); queue = [dev newCommandQueue]; keep = [NSMutableArray new];
    NSMutableString* src = [NSMutableString new]; NSString* d = [NSString stringWithUTF8String:argv[1]];
    for (NSString* f in @[@"step", @"last", @"cells", @"chain", @"stand", @"sides", @"ones", @"stands", @"mixed", @"duo", @"trio", @"twos", @"rows"]) {
        NSString* t = [NSString stringWithContentsOfFile:[NSString stringWithFormat:@"%@/%@.metal", d, f] encoding:NSUTF8StringEncoding error:nil];
        if (!t) { fprintf(stderr, "no %s\n", f.UTF8String); return 1; }
        [src appendString:t];
    }
    [src appendString:@"\nkernel void bench_world(device const GNode* nodes [[buffer(16)]], device const GLine* lines [[buffer(18)]], device const uint* cell_line [[buffer(19)]], device const uint* game_miss [[buffer(22)]], device const GMiss* misses [[buffer(27)]], device uint* world_x [[buffer(8)]], uint gid [[thread_position_in_grid]]) { uint m = game_miss[gid]; world_x[m] = nodes[lines[cell_line[misses[m].cell]].node].world_x; }\n"];
    MTLCompileOptions* o = [MTLCompileOptions new]; o.mathMode = MTLMathModeSafe;
    NSMutableDictionary* mac = [@{@"TP" : @2, @"LEFT" : @1} mutableCopy];
    if (getenv("MACROS")) for (NSString* p in [[NSString stringWithUTF8String:getenv("MACROS")] componentsSeparatedByString:@","]) { NSArray* q = [p componentsSeparatedByString:@"="]; mac[q[0]] = [q[1] containsString:@"f"] ? (id)[q[1] stringByReplacingOccurrencesOfString:@";" withString:@","] : @([q[1] intValue]); }
    o.preprocessorMacros = mac; NSError* e = nil;
    lib = [dev newLibraryWithSource:src options:o error:&e]; if (!lib) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
    char a[64]; unsigned n; FILE* f = fopen([d stringByAppendingString:@"/run.txt"].UTF8String, "r");
    while (fscanf(f, "%63s %u", a, &n) == 2) { Run* k = &r[nr++]; strcpy(k->name, a); k->n = n; k->place = a[0] == '@' ? atoi(a + 1) : -1; if (a[0] != '@') k->pso = pso(a); }
    fclose(f);
    id<MTLComputePipelineState> world = pso("bench_world"), plainp = pso("plain_make"), grp = pso("wave_groups"), begin = pso("wave_begin");
    id<MTLComputePipelineState> step[5] = {pso("wave_look"), pso("wave_sure"), pso("wave_mix"), nil, pso("wave_tell")}; const int go_by[5] = {36, 48, 60, 72, 36};
    int reps = atoi(argv[2]), copies = atoi(argv[3]);
    for (int t = 4; t < argc; t++) @autoreleasepool {
        char name[600]; uint32_t x, y;
        snprintf(name, sizeof name, "%s/what.txt", argv[t]); f = fopen(name, "r"); if (!f) { fprintf(stderr, "no %s\n", name); return 1; }
        for (int k = 0; k < 31 && fscanf(f, "%u %u", &x, &y) == 2; k++) { if (!(x >> 31)) break; where[x & 0xFF] = y; } fclose(f);
        for (int w = 0; w < 96; w++) {
            buf[w] = nil; snprintf(name, sizeof name, "%s/b%02d.bin", argv[t], w); f = fopen(name, "rb"); if (!f) continue;
            uint64_t len; if (fread(&len, 8, 1, f) != 1) return 1; buf[w] = room(len); fread(buf[w].contents, 1, len, f); fclose(f);
        }
        // today's kernels: twice, so that every stand is there the second time; then the answers, and what they took
        id<MTLBuffer> at[31]; double old = 0, old_play = 0; int from = -1;
        for (int k = 0; k < nr; k++) if (!strcmp(r[k].name, "ones_play")) from = k;
        static int back[] = {20, 22, 26, 27, 31, 40, 46};
        id<MTLBuffer> kept[7]; for (int i = 0; i < 7; i++) { kept[i] = buf[back[i]] ? room(buf[back[i]].length) : nil; if (kept[i]) memcpy(kept[i].contents, buf[back[i]].contents, kept[i].length); }
        double all[16], play[16];
        for (int go = 0; go < 10; go++) {
            for (int i = 0; i < 7; i++) if (kept[i] && (go == 0 || (back[i] != 31 && back[i] != 46))) memcpy(buf[back[i]].contents, kept[i].contents, kept[i].length);   // (what is known of sides and stands stays, and what is taken of their room)
            for (int w = 0; w < 31; w++) at[w] = buf[where[w]];
            id<MTLCommandBuffer> cb[2];
            for (int part = 0; part < 2; part++) {
                cb[part] = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb[part] computeCommandEncoder];
                for (int k = part ? from : 0; k < (part ? nr : from); k++) {
                    if (r[k].place >= 0) { at[r[k].place] = buf[r[k].n]; continue; }
                    if (!strcmp(r[k].name, "line_clear")) { static int second; second = strcmp(r[k - 1].name, "@13") || r[k - 1].n == 41; r[k].n = ((uint32_t*)kept[2].contents)[second ? 39 : 26] + 1; }
                    for (int w = 0; w < 31; w++) if (at[w]) [enc setBuffer:at[w] offset:0 atIndex:w];
                    [enc setComputePipelineState:r[k].pso];
                    if (r[k].n >> 24 == 0xFF) [enc dispatchThreadgroupsWithIndirectBuffer:buf[26] indirectBufferOffset:r[k].n & 0xFFFF threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
                    else [enc dispatchThreads:MTLSizeMake(r[k].n, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
                }
                [enc endEncoding]; [cb[part] commit];
            }
            [cb[1] waitUntilCompleted];
            { static uint8_t* was; const uint8_t* now = buf[where[27]].contents; const uint32_t* gm = at[22].contents; uint32_t k1 = ((uint32_t*)buf[26].contents)[5];
              if (go == 0) { was = realloc(was, 64ul << 15); } else if (getenv("SAY")) { uint32_t dif = 0, zero = 0, back = 0; for (uint32_t i = 0; i < k1; i++) { const uint8_t* p = was + 64ul * gm[i], * q = now + 64ul * gm[i]; uint16_t wh; memcpy(&wh, q + 60, 2); back += wh == 3; if (memcmp(p + 60, q + 60, 4) || (wh == 4 && memcmp(p + 32, q + 32, 8))) dif++; int32_t here; double side; memcpy(&here, q + 52, 4); memcpy(&side, q + 32, 8); if (wh == 4 && side + here == 0) { zero++; int32_t lh[2]; memcpy(lh, q + 40, 8); const int32_t* S = (const int32_t*)((char*)buf[where[4]].contents + 1472ul * gm[i]); if (go < 4) printf("    zero: game %u miss %u floor %d ceiling %d here %d hp %d %d ticks %d zone %d\n", i, gm[i], lh[1] + here, here - lh[0], here, S[16], S[33], S[4], S[8]); } } printf("  go %d: %u last ticks, %u answers other than last time, %u mixed that come to 0, %u back, %u mixed; cb %ld %ld\n", go, k1, dif, zero, back, ((uint32_t*)buf[26].contents)[27], (long)cb[0].status, (long)cb[1].status); }
              memcpy(was, now, 64ul << 15); }
            all[go] = 1000 * (cb[1].GPUEndTime - cb[0].GPUStartTime); play[go] = 1000 * (cb[1].GPUEndTime - cb[1].GPUStartTime);
        }
        old = med(all + 2, 8); old_play = med(play + 2, 8);
        uint32_t* c = buf[26].contents; uint32_t ones = c[5], mixed = c[27];
        if (getenv("REF")) { snprintf(name, sizeof name, "%s/ref.bin", argv[t]); f = fopen(name, "wb"); fwrite(buf[where[27]].contents, 64, c[21], f); fclose(f); snprintf(name, sizeof name, "%s/which.bin", argv[t]); f = fopen(name, "wb"); fwrite(at[22].contents, 4, ones, f); fclose(f); printf("%u misses, %u ones\n", c[0], ones); continue; }
        const uint32_t* game_miss = at[22].contents;
        id<MTLBuffer> world_x = room(4 * buf[where[4]].length / 1472 + 64);
        { id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
          for (int w = 0; w < 31; w++) if (at[w]) [enc setBuffer:at[w] offset:0 atIndex:w];
          [enc setBuffer:world_x offset:0 atIndex:8]; [enc setComputePipelineState:world]; [enc dispatchThreads:MTLSizeMake(ones, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
          [enc endEncoding]; [cb commit]; [cb waitUntilCompleted]; }
        uint32_t N = ones * copies;
        id<MTLBuffer> which = room(4 * N), worth = room(8 * N), whys = room(4 * N), cap = room(128), cap0 = room(128), fresh = room(GOPEN * N), open = room(GOPEN * N), wide = room(GOPEN * N), known = room(16ul << 21), asked = room(12 * N);
        uint32_t* wi = which.contents; for (uint32_t i = 0; i < N; i++) wi[i] = game_miss[i % ones];
        srand48(1); for (uint32_t i = N - 1; i > 0; i--) { uint32_t j = drand48() * (i + 1), v = wi[i]; wi[i] = wi[j]; wi[j] = v; }
        uint32_t* cp = cap0.contents; cp[0] = N; cp[1] = cp[2] = cp[3] = N; cp[4] = (1 << 21) - 1;
        id<MTLBuffer> plain = room(256ul << 20), plain_at = room(4ul << 18), n_plain = room(16); ((uint32_t*)n_plain.contents)[1] = 64 << 20;
        { id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
          [enc setBuffer:buf[93] offset:0 atIndex:11]; [enc setBuffer:buf[94] offset:0 atIndex:10]; [enc setBuffer:plain offset:0 atIndex:17]; [enc setBuffer:plain_at offset:0 atIndex:18]; [enc setBuffer:n_plain offset:0 atIndex:19]; [enc setBuffer:at[9] offset:0 atIndex:9];
          [enc setComputePipelineState:plainp]; [enc dispatchThreads:MTLSizeMake(1 << 18, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; [enc endEncoding]; [cb commit]; [cb waitUntilCompleted];
          if (t == 4) printf("%u words of plain stands, made in %.3f ms\n", *(uint32_t*)n_plain.contents, 1000 * (cb.GPUEndTime - cb.GPUStartTime)); }
        // warm 0: nothing known before each go; 1: all of it known
        for (int warm = 0; warm < 2; warm++) {
        static double ms[7][256];
        for (int one = 0; one < 2; one++) for (int rep = 0; rep < reps + 3; rep++) @autoreleasepool {
            id<MTLCommandBuffer> cb[7]; int q = 0;
            cb[6] = [queue commandBuffer]; id<MTLBlitCommandEncoder> bl = [cb[6] blitCommandEncoder]; [bl copyFromBuffer:cap0 sourceOffset:0 toBuffer:cap destinationOffset:0 size:128]; if (!warm) [bl fillBuffer:known range:NSMakeRange(0, known.length) value:0]; [bl endEncoding]; [cb[6] commit];
            id<MTLComputeCommandEncoder> enc = nil;
            for (int part = 0; part < 5; part++) {
                if (!step[part]) continue;
                if (!one || part == 0) { cb[q] = [queue commandBuffer]; enc = [cb[q] computeCommandEncoder];
                    for (int w = 0; w < 31; w++) if (at[w]) [enc setBuffer:at[w] offset:0 atIndex:w];
                    id<MTLBuffer> put[31] = {[2] = worth, [5] = whys, [7] = which, [8] = world_x, [10] = buf[94], [11] = buf[93], [12] = fresh, [13] = open, [14] = known, [15] = cap, [16] = asked, [17] = plain, [18] = plain_at, [19] = wide};
                    for (int w = 0; w < 31; w++) if (put[w]) [enc setBuffer:put[w] offset:0 atIndex:w]; }
                if (part < 4) { [enc setComputePipelineState:part ? grp : begin]; [enc dispatchThreads:MTLSizeMake(1, 1, 1) threadsPerThreadgroup:MTLSizeMake(1, 1, 1)]; }
                [enc setComputePipelineState:step[part]]; [enc dispatchThreadgroupsWithIndirectBuffer:cap indirectBufferOffset:go_by[part] threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
                if (!one || part == 4) { [enc endEncoding]; [cb[q] commit]; q++; }
            }
            for (int i = 0; i < q; i++) { [cb[i] waitUntilCompleted]; if (cb[i].status != MTLCommandBufferStatusCompleted) { fprintf(stderr, "failed %s\n", cb[i].error.description.UTF8String); return 1; } if (rep >= 3) ms[one ? 5 : i == 3 ? 4 : i][rep - 3] = 1000 * (cb[i].GPUEndTime - cb[i].GPUStartTime); }
        }
        // against today's answers
        const uint8_t* ms_ = buf[where[27]].contents; const float* w = worth.contents; const uint32_t* wy = whys.contents; uint32_t* cc = cap.contents;
        uint32_t no_ref = 0, no = 0, sure_n = 0, bad = 0, loose = 0, sums[32] = {0}; double off = 0, gap = 0;
        for (uint32_t i = 0; i < N; i++) {
            const uint8_t* q = ms_ + 64ul * wi[i]; int32_t here; uint16_t what; int16_t val; double side; memcpy(&here, q + 52, 4); memcpy(&what, q + 60, 2); memcpy(&val, q + 62, 2); memcpy(&side, q + 32, 8);
            if (what != 1 && what != 4) { no_ref++; continue; }
            double v = what == 1 ? val + here : side + here;
            if (wy[i]) { no++; for (int b = 0; b < 32; b++) sums[b] += wy[i] >> b & 1; if (!(wy[i] & 64)) continue; }
            float lo = w[2 * i], hi = w[2 * i + 1]; sure_n += lo == hi;
            if (hi - lo > 1e-3) { loose++; if (getenv("SAY")) printf("    loose: game %u miss %u: today %.4f, here %.5f %.5f\n", i, wi[i], v, lo, hi); } else if (hi - lo > gap) gap = hi - lo;
            double z = v < lo ? lo - v : v > hi ? v - hi : 0; if (z > 1e-6) { if (bad < 8 && getenv("SAY")) { const int32_t* S = (const int32_t*)((char*)buf[where[4]].contents + 1472ul * wi[i]); printf("    game %u miss %u: today %d %.4f, here %.4f %.4f; tick %d shots %d areas %d zone %d res %d; hp %d %d inv %d %d at %d,%d %d,%d out %d %d world %x\n", i, wi[i], what, v, lo, hi, S[4], S[5], S[6], S[8], S[9], S[16], S[33], S[27], S[44], S[14], S[15], S[31], S[32], S[26], S[43], ((uint32_t*)world_x.contents)[wi[i]]); } bad++; if (z > off) off = z; }
        }
        double m[6]; for (int i = 0; i < 6; i++) m[i] = med(ms[i], reps);
        if (!warm) printf("%s: %u last ticks (%u mixed today); today %.3f ms in all, %.3f of it to play and solve them: %.2f and %.2f M/s\n", argv[t], ones, mixed, old, old_play, ones / old / 1000, ones / old_play / 1000);
        printf("  %s, %u: %.3f ms (look %.3f, sure %.3f, mix %.3f, wide %.3f, tell %.3f): %.2f M/s; new %u, not sure at once %u, wide %u; exact %u; flagged %u, looser than 0.001 %u, worst of the others %.2g; no answer today %u; outside our bounds %u by up to %.3g\n",
            warm ? "all known" : "none known", N, m[5], m[0], m[1], m[2], m[3], m[4], N / m[5] / 1000, cc[5], cc[6], cc[7], sure_n, no, loose, gap, no_ref, bad, off);
        if (getenv("SAY")) { const uint32_t* q = known.contents; uint32_t h[16] = {0}; double g = 0; int c = 0; for (uint32_t i = 0; i < 1u << 21; i++) if (q[4 * i]) { float lo, hi; memcpy(&lo, q + 4 * i + 2, 4); memcpy(&hi, q + 4 * i + 3, 4); if (lo > hi) h[(int)(-hi) & 15]++; else if (hi > lo) { g += hi - lo; c++; } } printf("  unsolved by how:"); for (int b = 0; b < 16; b++) if (h[b]) printf(" %d: %u", b, h[b]); printf("; %d with a mix, bounds %.2g apart on average\n", c, c ? g / c : 0); }
        if (no) { printf("  why:"); for (int b = 0; b < 32; b++) if (sums[b]) printf(" bit %d %u", b, sums[b]); printf("\n"); }
        }
    }
} return 0; }
