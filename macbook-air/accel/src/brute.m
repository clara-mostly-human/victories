// brute SRCDIR FOLDER STATE...: every turn of both with every aim, played out in full by the kernel `pairs`; writes out/raw/brute_STATE.i16 (theirs by ours) and .txt
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
static id<MTLDevice> dev;
#define WH 69
static id<MTLBuffer> file(NSString* p) { NSData* d = [NSData dataWithContentsOfFile:p]; return d ? [dev newBufferWithBytes:d.bytes length:d.length options:0] : nil; }
int main(int argc, char** argv) { @autoreleasepool {
    dev = MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> queue = [dev newCommandQueue]; NSError* e = nil;
    NSString* src = [NSString stringWithContentsOfFile:[@(argv[1]) stringByAppendingString:@"/step.metal"] encoding:NSUTF8StringEncoding error:nil];
    MTLCompileOptions* o = [MTLCompileOptions new]; o.mathMode = MTLMathModeSafe; o.preprocessorMacros = @{@"TP" : @16, @"LEFT" : @1};
    id<MTLLibrary> lib = [dev newLibraryWithSource:src options:o error:&e]; if (!lib) { fprintf(stderr, "%s\n", e.description.UTF8String); return 1; }
    id<MTLComputePipelineState> p = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"pairs"] error:&e];
    NSString* d = @(argv[2]); id<MTLBuffer> st = file([d stringByAppendingString:@"/states.bin"]), wx = file([d stringByAppendingString:@"/world_x.bin"]);
    for (int a = 3; a < argc; a++) {
        uint32_t s = atoi(argv[a]), w = ((uint32_t*)wx.contents)[s], x = w >> 8 & 1; const int32_t* S = (const int32_t*)((char*)st.contents + 1472ul * s);
        if (getenv("NOSHOTS")) ((int32_t*)S)[5] = 0;
        static uint32_t t[2][200000]; int n[2] = {0, 0}; const int32_t* R = (const int32_t*)file([d stringByAppendingString:@"/b00.bin"]).contents; int na = R[5];
        for (int z = 0; z < 2; z++) {
            const int32_t* F = S + 14 + 17 * (z == 0 ? x : 1 - x); uint32_t body[40]; int nb = 0; body[nb++] = 0;
            if (F[5] <= 0) for (int k = 0; k < 8; k++) body[nb++] = 2 + k; if (F[6] <= 0) for (int k = 0; k < 8; k++) body[nb++] = (2 + k) << 4;
            for (int b = 0; b < nb; b++) { t[z][n[z]++] = body[b];
                for (int k = 0; k < na; k++) { int kind = R[6 + k]; if (F[8 + k] > 0) continue; if (kind == 2) { t[z][n[z]++] = body[b] | (2 | k << 3) << 8; continue; } if (kind != 0) { printf("(attack %d kind %d left out)\n", k, kind); continue; }
                    for (int ty = 0; ty < R[WH + 1] && ty < 64; ty++) for (int tx = 0; tx < 64; tx++) if (tx < R[WH]) t[z][n[z]++] = body[b] | (uint32_t)(4 | k << 3 | (tx + 64) << 6 | (ty + 64) << 14) << 8; } }
        }
        printf("state %u: w %d h %d, attacks %d kinds %d %d %d %d gun %d; turns %d %d\n", s, R[WH], R[WH + 1], na, R[6], R[7], R[8], R[9], R[WH + 5 + 24 + 2], n[0], n[1]);
        uint32_t N = n[0] * n[1]; id<MTLBuffer> rq = [dev newBufferWithLength:16ul * N options:0], out = [dev newBufferWithLength:56ul * N options:0], sum = [dev newBufferWithLength:16ul * N options:0], os = [dev newBufferWithLength:4096 options:0], fl = [dev newBufferWithLength:1 << 20 options:0]; uint32_t* q = rq.contents;
        for (int j = 0; j < n[1]; j++) for (int i = 0; i < n[0]; i++) { uint32_t* r = q + 4 * ((size_t)j * n[0] + i); r[0] = s; r[1 + x] = t[0][i]; r[2 - x] = t[1][j]; r[3] = x << 8 | (w & 127) << 9 | 1 << 16; }
        uint32_t mode = 0; id<MTLCommandBuffer> cb = [queue commandBuffer]; id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder]; [enc setComputePipelineState:p];
        const char* at[] = {"/b00.bin", "/b01.bin", "/b02.bin", "/b03.bin"}; for (int k = 0; k < 4; k++) [enc setBuffer:file([d stringByAppendingString:@(at[k])]) offset:0 atIndex:k];
        [enc setBuffer:st offset:0 atIndex:4]; [enc setBuffer:rq offset:0 atIndex:5]; [enc setBuffer:out offset:0 atIndex:6]; [enc setBuffer:os offset:0 atIndex:7]; [enc setBuffer:sum offset:0 atIndex:8]; [enc setBytes:&N length:4 atIndex:9]; [enc setBytes:&mode length:4 atIndex:10]; [enc setBuffer:file([d stringByAppendingString:@"/b05.bin"]) offset:0 atIndex:11]; [enc setBuffer:fl offset:0 atIndex:12];
        [enc dispatchThreads:MTLSizeMake(N, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)]; [enc endEncoding]; [cb commit]; [cb waitUntilCompleted];
        const uint32_t* u = out.contents; uint32_t fg = 0; NSMutableData* m = [NSMutableData dataWithLength:2ul * N]; int16_t* M = m.mutableBytes;
        for (uint32_t i = 0; i < N; i++) { fg |= u[14 * i + 5]; M[i] = (int16_t)(int32_t)u[14 * i + 4]; }
        [m writeToFile:[NSString stringWithFormat:@"/Users/me/Projects/victris/accel/out/raw/brute_%u.i16", s] atomically:NO];
        NSMutableString* l = [NSMutableString stringWithFormat:@"%d %d %d %d\n", n[0], n[1], S[14 + 17 * x + 2], S[14 + 17 * (1 - x) + 2]]; for (int z = 0; z < 2; z++) { for (int i = 0; i < n[z]; i++) [l appendFormat:@"%u ", t[z][i]]; [l appendString:@"\n"]; } [l writeToFile:[NSString stringWithFormat:@"/Users/me/Projects/victris/accel/out/raw/brute_%u.txt", s] atomically:NO encoding:NSUTF8StringEncoding error:nil];
        printf("%u pairs in %.1f ms, flags %x, status %ld\n", N, 1000 * (cb.GPUEndTime - cb.GPUStartTime), fg, (long)cb.status);
    }
} return 0; }
