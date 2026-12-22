// wave2 SRCDIR WAVE.TXT REPS CASE...: a wave of last ticks from nothing but states (rows.metal), by the list in WAVE.TXT.
// CASE: a saved round (out/take/k5: checked against its answers) or dump:FOLDER:TAKE (states.bin, world_x.bin, ways.bin; rules of TAKE where it has none).
// env ROUND=stands a round, ROUNDS=rounds, PARTS=1 a time for each kernel, MACROS=NAME=V,...
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
static id<MTLDevice> dev; static id<MTLCommandQueue> queue; static id<MTLLibrary> lib;
typedef struct { char name[32]; int from, off; uint32_t n; int nb; int place[24]; int buf[24]; double ms; } Step;
static Step st[64]; static int ns, r0, r1; static NSMutableArray* names; static NSMutableDictionary<NSString*, id<MTLBuffer>>* B; static NSMutableArray* psos;
static id<MTLBuffer> room(size_t n) { id<MTLBuffer> b = [dev newBufferWithLength:n options:MTLResourceStorageModeShared]; if (!b) { fprintf(stderr, "no room %zu\n", n); exit(1); } memset(b.contents, 0, n); return b; }
static int name_of(NSString* s) { NSUInteger k = [names indexOfObject:s]; if (k == NSNotFound) { [names addObject:s]; k = names.count - 1; } return (int)k; }
static int cmp(const void* a, const void* b) { double x = *(double*)a, y = *(double*)b; return x < y ? -1 : x > y; }
static double med(double* v, int n) { qsort(v, n, 8, cmp); return v[n / 2]; }
static id<MTLBuffer> file(NSString* p, size_t head) { NSData* d = [NSData dataWithContentsOfFile:p options:NSDataReadingMappedIfSafe error:nil]; if (!d) return nil; id<MTLBuffer> b = room(d.length - head + 64); memcpy(b.contents, (const char*)d.bytes + head, d.length - head); return b; }
static void put(id<MTLComputeCommandEncoder> enc, int i) {
    Step* s = &st[i]; [enc setComputePipelineState:psos[i]];
    for (int k = 0; k < s->nb; k++) { id<MTLBuffer> b = B[names[s->buf[k]]]; if (!b) { fprintf(stderr, "no buffer %s\n", [names[s->buf[k]] UTF8String]); exit(1); } [enc setBuffer:b offset:0 atIndex:s->place[k]]; }
    if (s->from == 0) [enc dispatchThreads:MTLSizeMake(s->n, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
    else [enc dispatchThreadgroupsWithIndirectBuffer:B[s->from == 1 ? @"wave" : @"trip"] indirectBufferOffset:s->off threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
}
int main(int argc, char** argv) { @autoreleasepool {
    dev = MTLCreateSystemDefaultDevice(); queue = [dev newCommandQueue]; names = [NSMutableArray new]; psos = [NSMutableArray new];
    NSMutableString* src = [NSMutableString new]; NSString* d = @(argv[1]);
    for (NSString* f in @[@"step", @"last", @"cells", @"chain", @"stand", @"sides", @"ones", @"stands", @"mixed", @"duo", @"trio", @"twos", @"rows"]) [src appendString:[NSString stringWithContentsOfFile:[NSString stringWithFormat:@"%@/%@.metal", d, f] encoding:NSUTF8StringEncoding error:nil]];
    [src appendString:@"\nkernel void bench_world(device const GNode* nodes [[buffer(16)]], device const GLine* lines [[buffer(18)]], device const uint* cell_line [[buffer(19)]], device const GMiss* misses [[buffer(27)]], device uint* world_x [[buffer(8)]], constant uint& all [[buffer(9)]], uint m [[thread_position_in_grid]]) { world_x[m] = nodes[lines[cell_line[misses[m].cell]].node].world_x; }\n"];
    MTLCompileOptions* o = [MTLCompileOptions new]; o.mathMode = MTLMathModeSafe;
    NSMutableDictionary* mac = [@{@"TP" : @2, @"LEFT" : @1} mutableCopy];
    if (getenv("MACROS")) for (NSString* p in [@(getenv("MACROS")) componentsSeparatedByString:@","]) { NSArray* q = [p componentsSeparatedByString:@"="]; mac[q[0]] = [q[1] containsString:@"f"] ? (id)[q[1] stringByReplacingOccurrencesOfString:@";" withString:@","] : @([q[1] intValue]); }
    o.preprocessorMacros = mac; NSError* e = nil;
    lib = [dev newLibraryWithSource:src options:o error:&e]; if (!lib) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
    for (NSString* l in [[NSString stringWithContentsOfFile:@(argv[2]) encoding:NSUTF8StringEncoding error:nil] componentsSeparatedByString:@"\n"]) {
        if (!l.length || [l hasPrefix:@"#"]) continue; if ([l hasPrefix:@"wave_rest"] && !mac[@"PLANS"]) continue;
        if ([l isEqual:@"ROUND"]) { r0 = ns; continue; } if ([l isEqual:@"END"]) { r1 = ns; continue; }
        NSArray<NSString*>* w = [l componentsSeparatedByString:@" "]; Step* s = &st[ns++]; strcpy(s->name, w[0].UTF8String);
        s->from = [w[1] hasPrefix:@"W+"] ? 1 : [w[1] hasPrefix:@"T+"] ? 2 : 0; s->off = s->from ? [[w[1] substringFromIndex:2] intValue] : 0; s->n = s->from ? 0 : [w[1] intValue];
        for (NSUInteger k = 2; k < w.count; k++) { NSArray<NSString*>* q = [w[k] componentsSeparatedByString:@"="]; s->place[s->nb] = q[0].intValue; s->buf[s->nb++] = name_of(q[1]); }
        id<MTLComputePipelineState> p = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:w[0]] error:&e]; if (!p) { fprintf(stderr, "%s: %s\n", s->name, e.description.UTF8String); return 1; } [psos addObject:p];
    }
    int reps = atoi(argv[3]), R = getenv("ROUND") ? atoi(getenv("ROUND")) : 1024, rounds = getenv("ROUNDS") ? atoi(getenv("ROUNDS")) : 8; bool parts = getenv("PARTS") != NULL;
    for (int t = 4; t < argc; t++) @autoreleasepool {
        B = [NSMutableDictionary new]; NSArray<NSString*>* q = [@(argv[t]) componentsSeparatedByString:@":"]; bool dump = [q[0] isEqual:@"dump"]; NSString* take = dump ? q[2] : q[0];
        uint32_t where[31] = {0}, x, y; FILE* f = fopen([take stringByAppendingString:@"/what.txt"].UTF8String, "r"); if (!f) { fprintf(stderr, "no take\n"); return 1; }
        for (int k = 0; k < 31 && fscanf(f, "%u %u", &x, &y) == 2; k++) { if (!(x >> 31)) break; where[x & 0xFF] = y; } fclose(f);
        id<MTLBuffer> (^got)(int) = ^id<MTLBuffer>(int w) { id<MTLBuffer> b = nil; if (dump) b = file([NSString stringWithFormat:@"%@/b%02d.bin", q[1], w], 0); return b ? b : file([NSString stringWithFormat:@"%@/b%02d.bin", take, w], 8); };
        NSArray* fixed = @[@"rules", @0, @"walls", @1, @"blocked", @2, @"los", @3, @"sweeps", @5];
        for (NSUInteger k = 0; k < fixed.count; k += 2) { int w = [fixed[k + 1] intValue]; B[fixed[k]] = got(where[w]); }
        B[@"aims"] = got(47);
        uint32_t N = 0; id<MTLBuffer> misses = nil;
        if (dump) {
            B[@"states"] = file([q[1] stringByAppendingString:@"/states.bin"], 0); B[@"world_x"] = file([q[1] stringByAppendingString:@"/world_x.bin"], 0); B[@"ways"] = file([q[1] stringByAppendingString:@"/ways.bin"], 0);
            N = (uint32_t)((B[@"world_x"].length - 64) / 4);
            if (!B[@"ways"]) {
                B[@"ways"] = room(36ul * 16 * N); id<MTLBuffer> in = room(4 * N), nodes = room(32ul * N); for (uint32_t i = 0; i < N; i++) { ((uint32_t*)in.contents)[i] = i | 1u << 31; ((uint32_t*)nodes.contents)[8 * i] = ((uint32_t*)B[@"world_x"].contents)[i]; }
                id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder]; [enc setComputePipelineState:[dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"duo_ways"] error:nil]];
                [enc setBuffer:B[@"rules"] offset:0 atIndex:0]; [enc setBuffer:B[@"walls"] offset:0 atIndex:1]; [enc setBuffer:in offset:0 atIndex:8]; [enc setBuffer:B[@"ways"] offset:0 atIndex:9]; [enc setBuffer:nodes offset:0 atIndex:16]; [enc setBuffer:got(where[21]) offset:0 atIndex:21]; [enc setBuffer:got(where[24]) offset:0 atIndex:24]; [enc setBuffer:B[@"states"] offset:0 atIndex:28];
                [enc dispatchThreads:MTLSizeMake(N, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; [enc endEncoding]; [cb commit]; [cb waitUntilCompleted]; printf("ways made here in %.2f ms\n", 1000 * (cb.GPUEndTime - cb.GPUStartTime));
            } B[@"which"] = room(4 * N); for (uint32_t i = 0; i < N; i++) ((uint32_t*)B[@"which"].contents)[i] = i;
        } else {
            B[@"states"] = got(where[4]); B[@"ways"] = got(where[6]); misses = got(where[27]); const uint8_t* M = misses.contents; uint32_t all = ((uint32_t*)got(26).contents)[21]; const uint64_t* K = NULL;
            B[@"world_x"] = room(4 * all + 64); id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
            [enc setComputePipelineState:[dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"bench_world"] error:nil]];
            for (int w = 16; w < 28; w++) if (w == 16 || w == 18 || w == 19 || w == 27) [enc setBuffer:w == 27 ? misses : got(where[w]) offset:0 atIndex:w]; [enc setBuffer:B[@"world_x"] offset:0 atIndex:8]; [enc dispatchThreads:MTLSizeMake(all, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; [enc endEncoding]; [cb commit]; [cb waitUntilCompleted];
            B[@"which"] = file([take stringByAppendingString:@"/which.bin"], 0); N = (uint32_t)((B[@"which"].length - 64) / 4); (void)M; (void)K;
        }
        if (getenv("ONLY")) { ((uint32_t*)B[@"which"].contents)[0] = atoi(getenv("ONLY")); N = 1; }
        id<MTLBuffer> cpu = dump ? file([q[1] stringByAppendingString:@"/worth.bin"], 0) : nil;
        id<MTLBuffer> ref = dump ? nil : file([take stringByAppendingString:@"/ref.bin"], 0);
        uint32_t pairs = R * 34 * 34, any = R * 68, need = 2 * R, want_slots = 1 << 18, ask_slots = 1; while (ask_slots < 6 * (uint32_t)R) ask_slots *= 2;
        #define ROOM(name, n) B[@name] = room(n)
        ROOM("bodies", 8ul << 23); { id<MTLBuffer> b = B[@"bodies"]; (void)b; } B[@"bodies"] = room(20ul << 21); ROOM("turns", 8ul << 24); ROOM("sides", 32ul << 18); ROOM("heads", 32); ROOM("stands", 32ul << 18); ROOM("stand_ends", 8ul << 25); ROOM("plain", 4ul << 25); ROOM("plain_at", 4ul << 18); ROOM("plain_n", 8); ROOM("known", 16ul << 21);
        ROOM("wave", 256); ROOM("trip", 384); ROOM("want_tab", 4 * want_slots); ROOM("want", 4ul << 17); ROOM("dressed", 1472ul * R); ROOM("nodes", 32 * R); ROOM("lines", 32 * R); ROOM("cell_line", 4 * R); ROOM("game_miss", 4 * R); ROOM("misses", 64 * R); ROOM("needs", 32 * need); ROOM("keys", 8 * R); ROOM("made", 32 * R); ROOM("need_of", 8 * R); ROOM("asked", 4 * ask_slots);
        ROOM("pairs", 4ul * (pairs + 32)); ROOM("body_stand", 4 * (any + 32)); ROOM("alone", 16 * any); ROOM("hard", 4ul * pairs); ROOM("found", 4 * need * 17); ROOM("shots", 8ul * need * 17 * 64); ROOM("fresh", 128ul * N * 2); ROOM("open", 128ul * N * 2); ROOM("wide", 128ul * N * 2); ROOM("waits", 16 * N); { uint32_t top = 0; for (uint32_t i = 0; i < N; i++) if (((uint32_t*)B[@"which"].contents)[i] >= top) top = ((uint32_t*)B[@"which"].contents)[i] + 1; ROOM("goes", 4ul * top + 64); for (uint32_t i = 0; i < N; i++) { uint32_t m = ((uint32_t*)B[@"which"].contents)[i]; ((uint32_t*)B[@"goes"].contents)[m] = i << 3 | (getenv("PIC") ? atoi(getenv("PIC")) : 0); } ROOM("rest", 456ul * N); } ROOM("window", 8 * (B[@"world_x"].length / 4)); ROOM("late", 4 * N); ROOM("later", 4 * N); ROOM("tiny", 160ul * N); ROOM("plans", 30ul * (B[@"known"].length / 16)); { float* wd = B[@"window"].contents; for (size_t i = 0; i < B[@"window"].length / 8; i++) { int all = !getenv("BOUNDS") || (atoi(getenv("BOUNDS")) > 0 && i % atoi(getenv("BOUNDS")) == 0); wd[2 * i] = all ? -INFINITY : INFINITY; wd[2 * i + 1] = INFINITY; } } ROOM("worth", 8 * N); ROOM("whys", 4 * N);
        uint32_t* H = B[@"heads"].contents; void (^start)(bool) = ^(bool cold) {
            uint32_t* w = B[@"wave"].contents, * T = B[@"trip"].contents; memset(w, 0, 256); memset(T, 0, 384);
            w[0] = N; w[1] = w[2] = w[3] = N; w[4] = (1 << 21) - 1; w[22] = 1 << 17; w[25] = want_slots - 1; T[22] = pairs; T[23] = any; T[25] = (1 << 18) - 1; T[38] = need; T[39] = ask_slots - 1;
            if (cold) { for (NSString* k in @[@"sides", @"stands", @"plain_at", @"known"]) memset(B[k].contents, 0, B[k].length); memset(H, 0, 32); H[3] = 1 << 21; H[4] = 1 << 24; H[7] = 1 << 25; ((uint32_t*)B[@"plain_n"].contents)[0] = 0; ((uint32_t*)B[@"plain_n"].contents)[1] = 1 << 25; }
        };
        start(true); uint32_t* T = B[@"trip"].contents; if (getenv("SAY")) for (int i = 0; i < 45; i++) printf("%d:%u ", i, T[i]);
        double cold[64], warm[64]; for (int i = 0; i < ns; i++) st[i].ms = 0;
        for (int rep = 0; rep < 2 * reps; rep++) @autoreleasepool {
            bool c = rep < reps; start(c); id<MTLCommandBuffer> cb = nil; double ms = 0;
            if (parts && rep == reps - 1) {
                for (int i = 0, r = 0; i < ns; i++) { if (i == r1 && ++r < rounds) i = r0; cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder]; put(enc, i); [enc endEncoding]; [cb commit]; [cb waitUntilCompleted]; st[i].ms += 1000 * (cb.GPUEndTime - cb.GPUStartTime); ms += 1000 * (cb.GPUEndTime - cb.GPUStartTime); if (cb.status != MTLCommandBufferStatusCompleted) { fprintf(stderr, "%s failed: %s\n", st[i].name, cb.error.description.UTF8String); return 1; } }
            } else {
                cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
                for (int i = 0, r = 0; i < ns; i++) { if (i == r1 && ++r < rounds) i = r0; put(enc, i); }
                [enc endEncoding]; [cb commit]; [cb waitUntilCompleted]; ms = 1000 * (cb.GPUEndTime - cb.GPUStartTime); if (cb.status != MTLCommandBufferStatusCompleted) { fprintf(stderr, "failed: %s\n", cb.error.description.UTF8String); return 1; }
            }
            (c ? cold : warm)[c ? rep : rep - reps] = ms;
            const uint32_t* w = B[@"wave"].contents;
            if (rep == reps - 1 || rep == 2 * reps - 1) {
                const uint32_t* wy = B[@"whys"].contents; const float* v = B[@"worth"].contents; uint32_t no = 0, sums[32] = {0}, exact = 0, bad = 0, no_ref = 0, loose = 0; double off = 0, gap = 0;
                for (uint32_t i = 0; i < N; i++) {
                    if (wy[i]) { no++; for (int b = 0; b < 32; b++) sums[b] += wy[i] >> b & 1; continue; }
                    float lo = v[2 * i], hi = v[2 * i + 1]; exact += lo == hi; if (hi - lo > gap) gap = hi - lo; loose += hi - lo > 1e-3;
                    if (cpu) { double z = ((float*)cpu.contents)[i]; z = z < lo ? lo - z : z > hi ? z - hi : 0; if (z > 2e-5) { bad++; if (z > off) off = z; } continue; }
                    if (!ref) continue;
                    const uint8_t* m = (const uint8_t*)ref.contents + 64ul * ((uint32_t*)B[@"which"].contents)[i]; const uint8_t* own = m; { uint32_t rep; memcpy(&rep, m + 56, 4); m = (const uint8_t*)ref.contents + 64ul * rep; } int32_t here; uint16_t what; int16_t val; double side; memcpy(&here, own + 52, 4); memcpy(&what, m + 60, 2); memcpy(&val, m + 62, 2); memcpy(&side, m + 32, 8);
                    if (what != 1 && what != 4) { no_ref++; continue; }
                    double z = what == 1 ? val + here : side + here; z = z < lo ? lo - z : z > hi ? z - hi : 0; if (z > 1e-6) { bad++; if (getenv("SAY") && c && bad < 25) { uint32_t mi = ((uint32_t*)B[@"which"].contents)[i]; const int32_t* S = (const int32_t*)((char*)B[@"states"].contents + 1472ul * mi); printf("  miss %u: today %s %.3f, here %.3f %.3f; world %x tick %d shots %d areas %d\n", mi, what == 1 ? "sure" : "mix", what == 1 ? val + (double)here : side + here, lo, hi, ((uint32_t*)B[@"world_x"].contents)[mi], S[4], S[5], S[6]); for (int k = 0; k < 2; k++) { const int32_t* F = S + 14 + 17 * k; printf("     at %d,%d hp %d state %d cd %d %d attacks %d %d %d %d power %d\n", F[0], F[1], F[2], F[3], F[5], F[6], F[8], F[9], F[10], F[11], F[16]); } } if (z > off) off = z; }
                }
                printf("%s %s: %u last ticks in %.3f ms = %.1f M/s; stands made %u (done %u), stands there %u, lists %u, bodies %u, turns %u, pairs %u, plain words %u; new games %u, need a mix %u and %u (%u tiny); exact %u, worst %.2g, looser %u; flagged %u", argv[t], c ? "from nothing" : "again", N, med(c ? cold : warm, reps - (c && parts)), N / med(c ? cold : warm, reps - (c && parts)) / 1000, w[21], w[23], H[6], H[2], H[0], H[1], H[5], ((uint32_t*)B[@"plain_n"].contents)[0], w[5], w[6], w[7], w[34], exact, gap, loose, no);
                for (int b = 0; b < 32; b++) if (sums[b]) printf(" bit %d: %u", b, sums[b]);
                if (ref || cpu) printf("; against today's: %u outside by up to %.3g, %u without", bad, off, no_ref); printf("\n");
                if (c && getenv("OUT")) for (NSString* k in @[@"worth", @"whys", @"fresh", @"waits", @"plans", @"stands", @"bodies"]) [[NSData dataWithBytesNoCopy:B[k].contents length:B[k].length freeWhenDone:NO] writeToFile:[NSString stringWithFormat:@"%s/%@.raw", getenv("OUT"), k] atomically:NO];
                if (c && getenv("OUT")) for (NSString* k in @[@"open", @"turns", @"stand_ends", @"plain", @"wave", @"known", @"rest"]) [[NSData dataWithBytesNoCopy:B[k].contents length:B[k].length freeWhenDone:NO] writeToFile:[NSString stringWithFormat:@"%s/%@.raw", getenv("OUT"), k] atomically:NO];
                if (c && getenv("LIKE")) { const uint32_t* A = B[@"waits"].contents, * wh = B[@"which"].contents; uint32_t k = 0; int64_t shown = 0; while (wh[k] != (uint32_t)atoi(getenv("LIKE"))) k++; const uint32_t* K = B[@"known"].contents; const uint32_t* F = B[@"fresh"].contents; for (uint32_t i = 0; i < w[5]; i++) if (F[39 * i] == A[3 * k]) { printf("  fresh %u:", i); for (int j = 0; j < 39; j++) printf(" %x", F[39 * i + j]); printf("\n"); } for (uint32_t i = 0; i < N && shown < 12; i++) if (A[3 * i] == A[3 * k]) { shown++; const int32_t* S = (const int32_t*)((char*)B[@"states"].contents + 1472ul * wh[i]); printf("  like: %u key %x %x shift %d w %x shots %d:", wh[i], K[4 * A[3 * k]], A[3 * i + 1], (int)A[3 * i + 2], ((uint32_t*)B[@"world_x"].contents)[wh[i]], S[5]); for (int j = 0; j < 2; j++) { const int32_t* G = S + 14 + 17 * j; printf(" at %d,%d hp %d st %d cd %d %d at %d %d %d", G[0], G[1], G[2], G[3], G[5], G[6], G[8], G[9], G[10]); } printf("\n"); } }
                if (c && getenv("ONLY")) { const uint32_t* F = B[@"fresh"].contents; printf("  fresh:"); for (int i = 0; i < 39; i++) printf(" %08x", F[i]); const uint32_t* pl = B[@"plain"].contents; printf("\n  plain:"); for (uint32_t i = 0; i < 180; i++) printf(" %x", pl[F[14] + i]); printf("\n"); }
                if (c && parts) { for (int i = 0; i < ns; i++) printf("  %-13s %.3f\n", st[i].name, st[i].ms); }
            }
        }
    }
} return 0; }
