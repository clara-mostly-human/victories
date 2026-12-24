// Where the cost of a hand-over lies, and what is left of it when the batch is already with the GPU and only waits for a word.
// a ROUNDS WORK
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
extern int thread_selfcounts(uint32_t kind, uint64_t* to, size_t size);
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }
static uint64_t cyc(void) { uint64_t b[2]; thread_selfcounts(1, b, 16); return b[1]; }
#define NB 20
#define AHEAD 8
static const char* SRC =
"#include <metal_stdlib>\nusing namespace metal;\n"
"#define ARGS device uint* b0 [[buffer(0)]], device uint* b1 [[buffer(1)]], device uint* b2 [[buffer(2)]], device uint* b3 [[buffer(3)]], device uint* b4 [[buffer(4)]], device uint* b5 [[buffer(5)]], constant uint& value [[buffer(30)]], uint i [[thread_position_in_grid]]\n"
"kernel void k0(ARGS) { uint x = b0[i]; for (uint k = 0; k < value; k++) x = x * 1664525 + b1[(x >> 8) & 4095]; b0[i] = x + 1; if (i == 0) b5[0]++; }\n"
"kernel void k1(ARGS) { b1[i & 4095] += b0[i]; if (i == 0) b5[1]++; }\n"
"kernel void k2(ARGS) { b2[i] += b1[i & 4095]; if (i == 0) b5[2]++; }\n"
"kernel void k3(ARGS) { b3[i] += b2[i]; if (i == 0) b5[3]++; }\n"
"kernel void k4(ARGS) { b4[i] += b3[i]; if (i == 0) b5[4]++; }\n"
"kernel void k5(ARGS) { b0[i] += b4[i]; if (i == 0) b5[5]++; }\n";
static id<MTLDevice> dev; static id<MTLCommandQueue> q; static id<MTLComputePipelineState> K[6]; static id<MTLBuffer> B[NB], val; static id<MTLSharedEvent> go, done;
static _Atomic uint64_t made, given, want_stop; static uint32_t work;
static uint64_t T[4], P[5];
// batch number r (from 1 on), in place r % AHEAD; `armed`: it waits for the core's word, and its counts lie in memory
static void make(uint64_t r, bool armed) { @autoreleasepool {
    int s = r % AHEAD; uint64_t a = cyc();
    id<MTLCommandBuffer> cb = [q commandBufferWithUnretainedReferences]; uint64_t p0 = cyc(); P[0] += p0 - a;
    if (armed) [cb encodeWaitForEvent:go value:r];
    id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder]; uint64_t p1 = cyc(); P[1] += p1 - p0;
    for (int i = 0; i < NB; i++) [c setBuffer:B[i] offset:0 atIndex:i];
    [c setBuffer:val offset:256 * s atIndex:30];
    uint64_t p2 = cyc(); P[2] += p2 - p1;
    for (int i = 0; i < 6; i++) {
        [c setComputePipelineState:K[i]];
        if (armed) [c dispatchThreadgroupsWithIndirectBuffer:val indirectBufferOffset:256 * s + 64 + 12 * i threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
        else [c dispatchThreadgroups:MTLSizeMake(8 + i, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
    }
    uint64_t p3 = cyc(); P[3] += p3 - p2;
    [c endEncoding];
    uint64_t b = cyc(); P[4] += b - p3;
    [cb encodeSignalEvent:done value:r];
    uint64_t d = cyc();
    [cb commit];
    uint64_t e = cyc();
    T[0] += b - a; T[1] += d - b; T[2] += e - d;
} T[3] += 0; }
static void counts(uint64_t r) { uint32_t* v = (uint32_t*)((char*)val.contents + 256 * (r % AHEAD)); v[0] = work; for (int i = 0; i < 6; i++) { v[16 + 3 * i] = 8 + i; v[17 + 3 * i] = v[18 + 3 * i] = 1; } }
static void* helper(void* x) {
    pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
    while (!atomic_load(&want_stop)) {
        uint64_t m = atomic_load(&made), g = done.signaledValue;
        if (m < g + AHEAD - 1) { make(m + 1, true); atomic_store(&made, m + 1); } else usleep(20);
    }
    return NULL;
}
int main(int argc, char** argv) { @autoreleasepool {
    int rounds = argc > 1 ? atoi(argv[1]) : 2000; work = argc > 2 ? atoi(argv[2]) : 200;
    dev = MTLCreateSystemDefaultDevice(); NSError* e = nil;
    MTLCompileOptions* o = [MTLCompileOptions new]; o.languageVersion = MTLLanguageVersion4_0;
    id<MTLLibrary> lib = [dev newLibraryWithSource:[NSString stringWithUTF8String:SRC] options:o error:&e];
    for (int i = 0; i < 6; i++) K[i] = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:[NSString stringWithFormat:@"k%d", i]] error:&e];
    for (int rep = 0; rep < 1; rep++) for (int way = 0; way < 2; way++) for (int out = 1; out < 4; out++) { @autoreleasepool {
        q = [dev newCommandQueue]; go = [dev newSharedEvent]; done = [dev newSharedEvent];
        id<MTLResidencySet> set = [dev newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e];
        for (int i = 0; i < NB; i++) { B[i] = [dev newBufferWithLength:1 << 20 options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeTracked]; [set addAllocation:B[i]]; }
        val = [dev newBufferWithLength:4096 options:MTLResourceStorageModeShared | MTLResourceHazardTrackingModeUntracked]; [set addAllocation:val];
        [set commit]; [set requestResidency]; [q addResidencySet:set];
        memset(T, 0, sizeof T); memset(P, 0, sizeof P); atomic_store(&made, 0); atomic_store(&want_stop, 0);
        pthread_t th; if (way == 1) pthread_create(&th, NULL, helper, NULL);
        uint64_t word = 0, late = 0; double t0 = now(), first = 0; bool lost = false; double trip = 0;
        for (uint64_t r = 1; r <= (uint64_t)rounds && !lost; r++) {
            double from = now();
            while (r > (uint64_t)out && done.signaledValue < r - out) { for (int k = 0; k < 20; k++) __asm__ volatile("yield"); if (now() - from > 2) { lost = true; break; } }
            if (way == 1) while (atomic_load(&made) < r) { late++; for (int k = 0; k < 20; k++) __asm__ volatile("yield"); if (now() - from > 2) { lost = true; break; } }
            if (lost) break;
            counts(r);
            double g = now(); uint64_t a = cyc();
            if (way == 1) go.signaledValue = r; else make(r, false);
            word += cyc() - a;
            if (out == 1) { while (done.signaledValue < r) if (now() - g > 2) { lost = true; break; } trip += now() - g; }
        }
        double all = now() - t0;
        if (way == 1) { atomic_store(&want_stop, 1); pthread_join(th, NULL); go.signaledValue = 1ull << 40; }
        double from = now(); while (done.signaledValue < (way == 1 ? atomic_load(&made) : (uint64_t)rounds) && now() - from < 2) {}
        uint32_t* did = B[5].contents;
        printf("%s, %d out: the core %6.0f cycles a batch; writing it down %6.0f, the event %5.0f, commit %6.0f; %5.1f us a batch in all, trip %5.1f us; late %llu; steps done %u %u of %d%s\n", way ? "armed by a helper" : "as it is         ", out, (double)word / rounds, (double)T[0] / rounds, (double)T[1] / rounds, (double)T[2] / rounds, all / rounds * 1e6, trip / rounds * 1e6, late, did[0], did[5], rounds, lost ? " LOST" : "");
        printf("      command buffer %.0f, encoder %.0f, %d buffers %.0f, six steps %.0f, end %.0f\n", (double)P[0] / rounds, (double)P[1] / rounds, NB + 1, (double)P[2] / rounds, (double)P[3] / rounds, (double)P[4] / rounds);
        fflush(stdout);
    } }
    return 0;
} }
