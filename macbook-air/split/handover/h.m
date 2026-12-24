// What one hand-over of six steps costs the core, five ways. h ROUNDS(batches a way) WORK
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
extern int thread_selfcounts(uint32_t kind, uint64_t* to, size_t size);
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) * 1e-9; }
#define NB 20
static const char* SRC =
"#include <metal_stdlib>\nusing namespace metal;\n"
"#define ARGS device uint* b0 [[buffer(0)]], device uint* b1 [[buffer(1)]], device uint* b2 [[buffer(2)]], device uint* b3 [[buffer(3)]], device uint* b4 [[buffer(4)]], device uint* b5 [[buffer(5)]], constant uint& value [[buffer(30)]], uint i [[thread_position_in_grid]]\n"
"kernel void k0(ARGS) { uint x = b0[i]; for (uint k = 0; k < value; k++) x = x * 1664525 + b1[(x >> 8) & 4095]; b0[i] = x + 1; if (i == 0) b5[0]++; }\n"
"kernel void k1(ARGS) { b1[i & 4095] += b0[i]; if (i == 0) b5[1]++; }\n"
"kernel void k2(ARGS) { b2[i] += b1[i & 4095]; if (i == 0) b5[2]++; }\n"
"kernel void k3(ARGS) { b3[i] += b2[i]; if (i == 0) b5[3]++; }\n"
"kernel void k4(ARGS) { b4[i] += b3[i]; if (i == 0) b5[4]++; }\n"
"kernel void k5(ARGS) { b0[i] += b4[i]; if (i == 0) b5[5]++; }\n";
static id<MTL4CommandAllocator> al[2]; static id<MTL4CommandBuffer> cb4[2]; static id<MTL4ArgumentTable> tab[2]; static id<MTLIndirectCommandBuffer> ic[2];
static id<MTLComputePipelineState> K[6], KI[6];
int main(int argc, char** argv) { @autoreleasepool {
    int rounds = argc > 1 ? atoi(argv[1]) : 2000; uint32_t work = argc > 2 ? atoi(argv[2]) : 200;
    id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
    NSError* e = nil;
    MTLCompileOptions* o = [MTLCompileOptions new]; o.languageVersion = MTLLanguageVersion4_0;
    id<MTLLibrary> lib = [dev newLibraryWithSource:[NSString stringWithUTF8String:SRC] options:o error:&e];
    if (!lib) { printf("%s\n", e.description.UTF8String); return 1; }
    for (int i = 0; i < 6; i++) {
        id<MTLFunction> f = [lib newFunctionWithName:[NSString stringWithFormat:@"k%d", i]];
        K[i] = [dev newComputePipelineStateWithFunction:f error:&e];
        MTLComputePipelineDescriptor* d = [MTLComputePipelineDescriptor new]; d.computeFunction = f; d.supportIndirectCommandBuffers = YES;
        KI[i] = [dev newComputePipelineStateWithDescriptor:d options:0 reflection:nil error:&e];
        if (!KI[i]) { printf("%s\n", e.description.UTF8String); return 1; }
    }
    const char* NAME[] = {"0 as it is: tracked, a call for each buffer", "1 tracked, buffers in one call", "2 untracked and a fence, buffers in one call", "3 Metal 4, argument table", "4 Metal 4, committed again, counts from a buffer", "5 untracked, fence, list of commands made once (ICB)", "6 Metal 4, list of commands made once (ICB)"};
    for (int rep = 0; rep < 2; rep++) for (int way = 0; way < 7; way++) { if (way == 4) continue; @autoreleasepool {
        bool m4 = way == 3 || way == 4 || way == 6, icb = way == 5 || way == 6;
        id<MTLCommandQueue> q = [dev newCommandQueue];
        id<MTL4CommandQueue> q4 = [dev newMTL4CommandQueue];
        id<MTLResidencySet> set = [dev newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&e];
        id<MTLBuffer> B[NB]; id<MTLBuffer> bs[NB]; NSUInteger off[NB] = {0};
        for (int i = 0; i < NB; i++) { B[i] = [dev newBufferWithLength:1 << 20 options:MTLResourceStorageModeShared | (way < 2 ? MTLResourceHazardTrackingModeTracked : MTLResourceHazardTrackingModeUntracked)]; bs[i] = B[i]; [set addAllocation:B[i]]; }
        id<MTLBuffer> val = [dev newBufferWithLength:4096 options:MTLResourceStorageModeShared]; [set addAllocation:val];
        [set commit]; [set requestResidency]; [q addResidencySet:set]; [q4 addResidencySet:set];
        id<MTLSharedEvent> ev[2] = {[dev newSharedEvent], [dev newSharedEvent]}; uint64_t sent[2] = {0, 0};
        id<MTLFence> fence = [dev newFence];
        const char* fault = NULL;
        for (int s = 0; s < 2; s++) {
            al[s] = [dev newCommandAllocator]; cb4[s] = [dev newCommandBuffer];
            MTL4ArgumentTableDescriptor* d = [MTL4ArgumentTableDescriptor new]; d.maxBufferBindCount = 31;
            tab[s] = [dev newArgumentTableWithDescriptor:d error:&e];
            for (int i = 0; i < NB; i++) [tab[s] setAddress:B[i].gpuAddress atIndex:i];
            [tab[s] setAddress:val.gpuAddress + 256 * s atIndex:30];
            *(uint32_t*)((char*)val.contents + 256 * s) = work;
            uint32_t* cnt = (uint32_t*)((char*)val.contents + 256 * s + 64);
            for (int i = 0; i < 6; i++) { cnt[3 * i] = 8 + i; cnt[3 * i + 1] = cnt[3 * i + 2] = 1; }
            if (icb) {
                MTLIndirectCommandBufferDescriptor* id = [MTLIndirectCommandBufferDescriptor new];
                id.commandTypes = MTLIndirectCommandTypeConcurrentDispatch; id.inheritBuffers = NO; id.inheritPipelineState = NO; id.maxKernelBufferBindCount = 31;
                ic[s] = [dev newIndirectCommandBufferWithDescriptor:id maxCommandCount:6 options:MTLResourceStorageModeShared];
                [set addAllocation:ic[s]]; [set commit];
                for (int i = 0; i < 6; i++) {
                    __typeof__([ic[s] indirectComputeCommandAtIndex:i]) c = [ic[s] indirectComputeCommandAtIndex:i];
                    [c setComputePipelineState:KI[i]];
                    for (int b = 0; b < NB; b++) [c setKernelBuffer:B[b] offset:0 atIndex:b];
                    [c setKernelBuffer:val offset:256 * s atIndex:30];
                    [c concurrentDispatchThreadgroups:MTLSizeMake(8 + i, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
                    [c setBarrier];
                }
            }
        }
        MTLStages D = MTLStageDispatch;
        void (^enc4)(int, bool) = ^(int s, bool from) {
            [al[s] reset];
            [cb4[s] beginCommandBufferWithAllocator:al[s]];
            id<MTL4ComputeCommandEncoder> c = [cb4[s] computeCommandEncoder];
            [c barrierAfterQueueStages:D beforeStages:D visibilityOptions:MTL4VisibilityOptionDevice];
            [c setArgumentTable:tab[s]];
            if (icb) [c executeCommandsInBuffer:ic[s] withRange:NSMakeRange(0, 6)];
            else for (int i = 0; i < 6; i++) {
                if (i) [c barrierAfterEncoderStages:D beforeEncoderStages:D visibilityOptions:MTL4VisibilityOptionDevice];
                [c setComputePipelineState:K[i]];
                if (from) [c dispatchThreadgroupsWithIndirectBuffer:val.gpuAddress + 256 * s + 64 + 12 * i threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
                else [c dispatchThreadgroups:MTLSizeMake(8 + i, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
            }
            [c endEncoding];
            [cb4[s] endCommandBuffer];
        };
        if (way == 4) for (int s = 0; s < 2; s++) enc4(s, true);
        id<MTLCommandBuffer> outs[2] = {nil, nil};
        uint64_t c0[2], c1[2], go = 0, goi = 0, back = 0; double tgo = 0, t0 = now(); int polls = 0; uint64_t backc = 0;
        for (int r = 0; r < rounds && !fault; r++) {
            int s = r & 1;
            if (r >= 2) {  // the one before in this place comes back
                double from = now();
                while (ev[s].signaledValue < sent[s]) { polls++; for (int k = 0; k < 200; k++) __asm__ volatile("yield"); if (now() - from > 2) { fault = "no answer"; break; } }
                thread_selfcounts(1, c0, 16);
                @autoreleasepool { (void)ev[s].signaledValue; if (!m4 && outs[s].status == MTLCommandBufferStatusError) fault = outs[s].error.description.UTF8String; outs[s] = nil; }
                thread_selfcounts(1, c1, 16); back += c1[1] - c0[1]; backc++;
            }
            double g0 = now(); thread_selfcounts(1, c0, 16);
            @autoreleasepool {
                if (m4) {
                    if (way != 4) enc4(s, false);
                    id<MTL4CommandBuffer> one[1] = {cb4[s]};
                    [q4 commit:one count:1];
                    [q4 signalEvent:ev[s] value:++sent[s]];
                } else {
                    id<MTLCommandBuffer> cb = [q commandBufferWithUnretainedReferences];
                    id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder];
                    if (way >= 2) [c waitForFence:fence];
                    if (icb) [c executeCommandsInBuffer:ic[s] withRange:NSMakeRange(0, 6)];
                    else {
                        if (way == 0) for (int i = 0; i < NB; i++) [c setBuffer:B[i] offset:0 atIndex:i];
                        else [c setBuffers:bs offsets:off withRange:NSMakeRange(0, NB)];
                        [c setBytes:&work length:4 atIndex:30];
                        for (int i = 0; i < 6; i++) { [c setComputePipelineState:K[i]]; [c dispatchThreadgroups:MTLSizeMake(8 + i, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; }
                    }
                    if (way >= 2) [c updateFence:fence];
                    [c endEncoding];
                    [cb encodeSignalEvent:ev[s] value:++sent[s]];
                    [cb commit];
                    outs[s] = cb;
                }
            }
            thread_selfcounts(1, c1, 16); tgo += now() - g0; go += c1[1] - c0[1]; goi += c1[0] - c0[0];
        }
        double all = now() - t0;
        for (int s = 0; s < 2; s++) { double from = now(); while (!fault && ev[s].signaledValue < sent[s] && now() - from < 2) {} }
        uint32_t* did = B[5].contents;
        printf("%-52s %6.0f cycles, %6.0f instructions, %5.1f us a hand-over; %4.0f cycles to take back; %5.1f us a batch in all; steps done %u %u %u %u %u %u of %d%s%s\n", NAME[way], (double)go / rounds, (double)goi / rounds, tgo / rounds * 1e6, (double)back / (backc ? backc : 1), all / rounds * 1e6, did[0], did[1], did[2], did[3], did[4], did[5], rounds, fault ? " FAULT " : "", fault ? fault : "");
        fflush(stdout);
    } }
    return 0;
} }
