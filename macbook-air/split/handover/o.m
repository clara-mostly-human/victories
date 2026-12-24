// o SECONDS HOLD: does a batch that waits (HOLD 1) in one program hold up another program's work? Prints microseconds a batch of the other's.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <unistd.h>
#include <sys/wait.h>
#include <signal.h>
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }
static id<MTLCommandBuffer> make(id<MTLCommandQueue> q, id<MTLComputePipelineState> K, id<MTLBuffer> b, id<MTLSharedEvent> go, uint64_t v, int n) {
    id<MTLCommandBuffer> cb = [q commandBuffer]; if (go) [cb encodeWaitForEvent:go value:v];
    id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder]; [c setBuffer:b offset:0 atIndex:0]; [c setComputePipelineState:K]; [c dispatchThreadgroups:MTLSizeMake(n, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; [c endEncoding]; [cb commit]; return cb;
}
int main(int argc, char** argv) {
    double secs = atof(argv[1]); int hold = atoi(argv[2]);
    pid_t kid = 0; int up[2]; pipe(up);
    if (hold == 1 && (kid = fork()) == 0) { dup2(up[1], 1); execl(argv[0], argv[0], argv[1], "-1", NULL); _exit(1); }
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> q = [dev newCommandQueue]; NSError* e = nil;
        id<MTLLibrary> lib = [dev newLibraryWithSource:@"kernel void k(device uint* a [[buffer(0)]], uint i [[thread_position_in_grid]]) { uint x = a[i]; for (int k = 0; k < 400; k++) x = x * 1664525 + 7; a[i] = x; }" options:nil error:&e];
        id<MTLComputePipelineState> K = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"k"] error:&e];
        id<MTLBuffer> b = [dev newBufferWithLength:1 << 20 options:MTLResourceStorageModeShared];
        if (hold == -1) {  // twelve wait, the word comes every 3 seconds
            id<MTLSharedEvent> go = [dev newSharedEvent]; uint64_t r = 0; double t0 = now(); printf("x\n"); fflush(stdout); int broke = 0;
            while (now() - t0 < secs + 1) { id<MTLCommandBuffer> last = nil; for (int i = 0; i < 12; i++) last = make(q, K, b, go, r + 1, 8); usleep(3000000); go.signaledValue = ++r; [last waitUntilCompleted]; broke += last.status != MTLCommandBufferStatusCompleted; }
            fprintf(stderr, "(the one that waits: %llu rounds, %d broke)\n", r, broke); return 0;
        }
        if (hold == 1) { char c; read(up[0], &c, 1); usleep(200000); }
        double t0 = now(); int n = 0; double worst = 0, sum = 0;
        while (now() - t0 < secs) { double a = now(); id<MTLCommandBuffer> cb = make(q, K, b, nil, 0, 4096); [cb waitUntilCompleted]; double d = now() - a; sum += cb.GPUEndTime - cb.GPUStartTime; if (d > worst) worst = d; n++; if (cb.error) { printf("%s\n", cb.error.description.UTF8String); break; } }
        printf("waiting beside it: %d; %d batches, %.0f us each, %.0f of them on the GPU, the longest %.1f ms\n", hold, n, (now() - t0) / n * 1e6, sum / n * 1e6, worst * 1e3); fflush(stdout);
        if (kid) waitpid(kid, NULL, 0);
    }
    return 0;
}
