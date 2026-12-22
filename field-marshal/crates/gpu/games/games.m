// games SOURCE.metal KERNEL M N STEPS COPIES FILE KIND R [MOVES]: solves the noted games of a kind and tick on the GPU,
// COPIES times over, and prints games a second and how far apart the proven bounds are.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#include <time.h>
typedef struct { uint32_t at; uint16_t m, n; float low, top; } Game;
typedef struct { float lo, hi; uint32_t steps, pad; } Told;
static int by_size(const void* a, const void* b) { const Game *x = a, *y = b; int p = x->m * x->n, q = y->m * y->n; return p != q ? p - q : x->m - y->m; }
static int by_num(const void* a, const void* b) { double x = *(double*)a, y = *(double*)b; return x < y ? -1 : x > y; }
int main(int argc, char** argv) {
    @autoreleasepool {
        int M = atoi(argv[3]), N = atoi(argv[4]), steps = atoi(argv[5]), copies = atoi(argv[6]), kind = atoi(argv[8]), r = atoi(argv[9]);
        FILE* f = fopen(argv[7], "rb"); fseek(f, 0, SEEK_END); size_t len = ftell(f); rewind(f);
        char* all = malloc(len); fread(all, 1, len, f); fclose(f);
        Game* g = malloc(sizeof(Game) << 20); float* c = malloc(len / 2 + 64); size_t n = 0, at = 0, seen = 0;
        for (size_t p = 0; p + 16 <= len;) {
            uint32_t* h = (uint32_t*)(all + p); size_t k = (size_t)h[2] * h[3]; p += 16;
            if (p + 8 * k > len) break;
            double* v = (double*)(all + p); p += 8 * k;
            if ((int)h[0] != kind || (r && (int)h[1] != r)) continue;
            // (those that need mixing: floor below ceiling)
            double lo = -1e9, hi = 1e9;
            for (uint32_t i = 0; i < h[2]; i++) { double w = 1e9; for (uint32_t j = 0; j < h[3]; j++) w = fmin(w, v[i * h[3] + j]); lo = fmax(lo, w); }
            for (uint32_t j = 0; j < h[3]; j++) { double w = -1e9; for (uint32_t i = 0; i < h[2]; i++) w = fmax(w, v[i * h[3] + j]); hi = fmin(hi, w); }
            if (hi - lo < 1e-9) continue;
            seen++;
            if ((int)h[2] > M || (int)h[3] > N || (int)h[2] * (int)h[3] < (getenv("OVER") ? atoi(getenv("OVER")) : 0)) continue;
            if (at + k > (size_t)atoi(getenv("CELLS") ?: "200000000")) break;
            g[n] = (Game){(uint32_t)at, h[2], h[3], INFINITY, -INFINITY};
            for (size_t q = 0; q < k; q++) { float w = c[at++] = (float)v[q]; g[n].low = fminf(g[n].low, w); g[n].top = fmaxf(g[n].top, w); }
            n++;
        }
        if (n == 0) { printf("none of %zu fit\n", seen); return 0; }
        size_t total = n * copies; Game* big = malloc(total * sizeof(Game));
        // (each copy has cells of its own; order: by size, then by chance, so that a group of 32 holds different games)
        float* own = malloc(at * copies * 4 + 64); srand48(7);
        for (int k = 0; k < copies; k++) { memcpy(own + k * at, c, at * 4); for (size_t i = 0; i < n; i++) { big[k * n + i] = g[i]; big[k * n + i].at += k * at; } }
        c = own; at *= copies;
        for (size_t i = total - 1; i > 0; i--) { size_t j = lrand48() % (i + 1); Game x = big[i]; big[i] = big[j]; big[j] = x; }
        if (!getenv("ANY")) mergesort(big, total, sizeof(Game), by_size);
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> queue = [dev newCommandQueue]; NSError* e = nil;
        MTLCompileOptions* o = [MTLCompileOptions new]; o.mathMode = MTLMathModeSafe; BOOL mx = strstr(argv[2], "matrix") != NULL; if (mx) o.languageVersion = MTLLanguageVersion4_0;
        BOOL wide = getenv("WIDE") != NULL;
        NSMutableDictionary* macros = [@{@"S" : @(M), @"M" : @(M), @"N" : @(N), @"STEPS" : @(steps), @"W" : @(getenv("W") ? atoi(getenv("W")) : 1), @"K" : @(getenv("K") ? atoi(getenv("K")) : 16), @"NUDGE" : @(getenv("NUDGE") ? getenv("NUDGE") : "0.0f")} mutableCopy];
        if (wide) macros[@"WIDE"] = @1;
        if (getenv("REFINE")) macros[@"REFINE"] = @(atoi(getenv("REFINE")));
        o.preprocessorMacros = macros;
        id<MTLLibrary> lib = [dev newLibraryWithSource:[NSString stringWithContentsOfFile:@(argv[1]) encoding:NSUTF8StringEncoding error:nil] options:o error:&e];
        if (!lib) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
        id<MTLComputePipelineState> pso = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@(argv[2])] error:&e];
        if (!pso) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
        id<MTLBuffer> bg = [dev newBufferWithBytes:big length:total * sizeof(Game) options:0], bc = [dev newBufferWithBytes:c length:at * 4 + 64 options:0],
                      bt = [dev newBufferWithLength:total * sizeof(Told) options:0];
        // (for the matrix hardware the tables are laid out S by S first; that is not in the time)
        id<MTLBuffer> bm = mx ? [dev newBufferWithLength:total * 4 * M * M options:0] : nil;
        if (mx) {
            id<MTLComputePipelineState> lay = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"lay_out"] error:&e];
            id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
            [enc setComputePipelineState:lay]; [enc setBuffer:bg offset:0 atIndex:0]; [enc setBuffer:bc offset:0 atIndex:1]; [enc setBuffer:bm offset:0 atIndex:4];
            [enc dispatchThreads:MTLSizeMake(M * M, total, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
            [enc endEncoding]; [cb commit]; [cb waitUntilCompleted];
        }
        double ms[9]; uint32_t reps = 1;
        for (int k = 0; k < 9; k++) {
            id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
            [enc setComputePipelineState:pso]; [enc setBuffer:bg offset:0 atIndex:0]; [enc setBuffer:bc offset:0 atIndex:1]; [enc setBuffer:bt offset:0 atIndex:2]; [enc setBytes:&reps length:4 atIndex:3]; if (mx) [enc setBuffer:bm offset:0 atIndex:4];
            if ((mx || wide || strstr(argv[2], "by_group"))) [enc dispatchThreadgroups:MTLSizeMake(total, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
            else [enc dispatchThreads:MTLSizeMake(total, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
            [enc endEncoding]; [cb commit]; [cb waitUntilCompleted];
            if (cb.status != MTLCommandBufferStatusCompleted) { fprintf(stderr, "failed: %s\n", cb.error.description.UTF8String); return 1; }
            ms[k] = 1000 * (cb.GPUEndTime - cb.GPUStartTime);
        }
        qsort(ms, 9, 8, by_num);
        Told* t = bt.contents; double* gap = malloc(8 * total), sum = 0; size_t in[4] = {0}, bad = 0; uint32_t most = 0;
        for (size_t k = 0; k < total; k++) { double v = (double)t[k].hi - t[k].lo; if (!(v >= 0)) { bad++; v = 1e9; } gap[k] = v; in[0] += v <= 1; in[1] += v <= .1; in[2] += v <= .01; in[3] += v <= .001; sum += t[k].steps; most = MAX(most, t[k].steps); }
        double* gap_ = malloc(8 * total); memcpy(gap_, gap, 8 * total); qsort(gap, total, 8, by_num);
        if (getenv("GAPS")) {   // (of each game, in the order of the file)
            size_t one = at / copies; float* w = calloc(n, 4); uint32_t* first = malloc(4 * one); for (size_t i = 0; i < n; i++) first[g[i].at] = (uint32_t)i;
            for (size_t k = 0; k < total; k++) { uint32_t i = first[big[k].at % one]; float v = (float)gap_[k]; if (v > w[i]) w[i] = v; }
            FILE* x = fopen(getenv("GAPS"), "wb"); fwrite(w, 4, n, x); fclose(x);
        }
        // (EXACT=FILE: the worths `games_cpu` found in 64-bit numbers; every one has to lie between the bounds)
        if (getenv("EXACT")) {
            FILE* x = fopen(getenv("EXACT"), "rb"); double* v = malloc(8 * n); size_t got = fread(v, 8, n, x), out = 0; fclose(x); double far = 0;
            size_t one = at / copies; uint32_t* first = malloc(4 * one); for (size_t i = 0; i < n; i++) first[g[i].at] = (uint32_t)i;
            for (size_t k = 0; k < total; k++) { double w = v[first[big[k].at % one]]; double d = fmax(t[k].lo - w, w - t[k].hi); if (d > 1e-9) out++; far = fmax(far, d); }
            printf("  %zu exact worths: %zu of %zu outside their bounds, by %.1e at most\n", got, out, total, far);
        }
        printf("kind %d r %d: %zu of %zu fit, %zu solved; %.2f ms (%.2f to %.2f): %.2f M games/s; steps %.1f, most %u; gap half %.1e 99%% %.1e worst %.1e; within 1: %.4f 0.1: %.4f 0.01: %.4f 0.001: %.4f; %zu without bounds\n",
               kind, r, n, seen, total, ms[4], ms[0], ms[8], total / ms[4] / 1000, sum / total, most, gap[total / 2], gap[total * 99 / 100], gap[total - 1], in[0] / (double)total, in[1] / (double)total, in[2] / (double)total, in[3] / (double)total, bad);
    }
    return 0;
}
