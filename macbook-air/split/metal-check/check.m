// check FILE.metal...: compiles each as the search does (Metal 4.0, from source) and builds a pipeline of every kernel; errors in full
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
int main(int c, char** v) { @autoreleasepool {
    id<MTLDevice> d = MTLCreateSystemDefaultDevice(); int bad = 0;
    for (int i = 1; i < c; i++) {
        NSString* s = [NSString stringWithContentsOfFile:@(v[i]) encoding:NSUTF8StringEncoding error:nil];
        MTLCompileOptions* o = [MTLCompileOptions new]; o.languageVersion = MTLLanguageVersion4_0;
        NSError* e = nil; CFTimeInterval t = CFAbsoluteTimeGetCurrent();
        id<MTLLibrary> l = [d newLibraryWithSource:s options:o error:&e];
        printf("== %s: %s, %.1f s\n", v[i], l ? "compiles" : "DOES NOT COMPILE", CFAbsoluteTimeGetCurrent() - t);
        if (e) printf("%s\n", e.localizedDescription.UTF8String);
        if (!l) { bad = 1; continue; }
        for (NSString* n in [l.functionNames sortedArrayUsingSelector:@selector(compare:)]) {
            if (c > 2 || ![n hasPrefix:@"w_"]) continue;
            e = nil; t = CFAbsoluteTimeGetCurrent();
            id<MTLComputePipelineState> p = [d newComputePipelineStateWithFunction:[l newFunctionWithName:n] error:&e];
            if (p) printf("%-10s pipeline in %.2f s; SIMD group %lu, at most %lu threads a group, %lu bytes of threadgroup memory\n", n.UTF8String, CFAbsoluteTimeGetCurrent() - t, p.threadExecutionWidth, p.maxTotalThreadsPerThreadgroup, p.staticThreadgroupMemoryLength);
            else { bad = 1; printf("%-10s NO PIPELINE: %s\n", n.UTF8String, e.localizedDescription.UTF8String); }
        }
    }
    return bad; } }
