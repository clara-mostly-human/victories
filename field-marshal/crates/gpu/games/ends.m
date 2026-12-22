// ends SRCDIR FOLDER(states.bin GState, b*.bin) REQS OUT: plays pairs of turns (GReq a pair) and writes where both end: x, y of fighter 0 and 1, a byte each
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
static id<MTLDevice> dev;
static id<MTLBuffer> file(NSString* p) { NSData* d = [NSData dataWithContentsOfFile:p]; if (!d.length) { fprintf(stderr, "no %s\n", p.UTF8String); exit(1); } return [dev newBufferWithBytes:d.bytes length:d.length options:0]; }
int main(int argc, char** argv) { @autoreleasepool {
    dev = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> queue = [dev newCommandQueue]; NSError* e = nil;
    NSString* src = [NSString stringWithContentsOfFile:[@(argv[1]) stringByAppendingString:@"/step.metal"] encoding:NSUTF8StringEncoding error:nil];
    MTLCompileOptions* o = [MTLCompileOptions new]; o.mathMode = MTLMathModeSafe; o.preprocessorMacros = @{@"TP" : @16, @"LEFT" : @1};
    id<MTLLibrary> lib = [dev newLibraryWithSource:src options:o error:&e]; if (!lib) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
    id<MTLComputePipelineState> p = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"pairs"] error:&e]; if (!p) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
    NSString* d = @(argv[2]); id<MTLBuffer> st = file([d stringByAppendingString:@"/states.bin"]), all = file(@(argv[3])); size_t n = all.length / 16, part = 1 << 18; NSMutableData* out = [NSMutableData dataWithLength:4 * n]; int8_t* w = out.mutableBytes; NSMutableData* outp = [NSMutableData dataWithLength:2 * n]; int8_t* pw = outp.mutableBytes;
    id<MTLBuffer> os = [dev newBufferWithLength:1472ul * part options:0], res = [dev newBufferWithLength:56ul * part options:0], sum = [dev newBufferWithLength:16ul * part options:0], fl = [dev newBufferWithLength:(st.length / 1472 + 1) * 16 * 104 options:0]; uint32_t mode = 1, bad = 0; id<MTLBuffer> bs[4]; const char* at[] = {"/b00.bin", "/b01.bin", "/b02.bin", "/b03.bin"}; for (int k = 0; k < 4; k++) bs[k] = file([d stringByAppendingString:@(at[k])]); id<MTLBuffer> b5 = file([d stringByAppendingString:@"/b05.bin"]); double ms = 0;
    for (size_t from = 0; from < n; from += part) @autoreleasepool {
        uint32_t N = (uint32_t)MIN(part, n - from); id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder]; [enc setComputePipelineState:p];
        for (int k = 0; k < 4; k++) [enc setBuffer:bs[k] offset:0 atIndex:k];
        [enc setBuffer:st offset:0 atIndex:4]; [enc setBuffer:all offset:16 * from atIndex:5]; [enc setBuffer:res offset:0 atIndex:6]; [enc setBuffer:os offset:0 atIndex:7]; [enc setBuffer:sum offset:0 atIndex:8]; [enc setBytes:&N length:4 atIndex:9]; [enc setBytes:&mode length:4 atIndex:10]; [enc setBuffer:b5 offset:0 atIndex:11]; [enc setBuffer:fl offset:0 atIndex:12];
        [enc dispatchThreads:MTLSizeMake(N, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; [enc endEncoding]; [cb commit]; [cb waitUntilCompleted]; ms += 1000 * (cb.GPUEndTime - cb.GPUStartTime); if (cb.status != 4) { fprintf(stderr, "%s\n", cb.error.description.UTF8String); return 1; }
        for (uint32_t i = 0; i < N; i++) { const int32_t* s = (const int32_t*)((char*)os.contents + 1472ul * i); int8_t* q = w + 4 * (from + i); if (((uint32_t*)res.contents)[14 * i + 5]) bad++; q[0] = s[14]; q[1] = s[15]; q[2] = s[31]; q[3] = s[32]; pw[2 * (from + i)] = s[30] != INT32_MIN; pw[2 * (from + i) + 1] = s[47] != INT32_MIN; }
    }
    [out writeToFile:@(argv[4]) atomically:NO]; [outp writeToFile:[@(argv[4]) stringByAppendingString:@".pow"] atomically:NO]; printf("%zu pairs in %.1f ms, %u the port can't\n", n, ms, bad);
} return 0; }
