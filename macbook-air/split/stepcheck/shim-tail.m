// ---- (test copy) one kernel over shared buffers, waited for
static id<MTLDevice> st_dev; static id<MTLCommandQueue> st_queue; static id<MTLLibrary> st_lib; static NSMutableDictionary* st_pipes; static id<MTLBuffer> st_buf[31];
int st_open(const char* src) { @autoreleasepool {
    st_dev = MTLCreateSystemDefaultDevice(); st_queue = [st_dev newCommandQueue]; st_pipes = [NSMutableDictionary new];
    MTLCompileOptions* o = [MTLCompileOptions new]; o.languageVersion = MTLLanguageVersion4_0; NSError* e = nil; if (getenv("STEPS_SAFE")) { o.mathMode = MTLMathModeSafe; o.mathFloatingPointFunctions = MTLMathFloatingPointFunctionsPrecise; }
    st_lib = [st_dev newLibraryWithSource:[NSString stringWithUTF8String:src] options:o error:&e];
    if (!st_lib) fprintf(stderr, "%s\n", e.localizedDescription.UTF8String);
    return st_lib != nil; } }
void* st_buffer(int slot, size_t bytes) { st_buf[slot] = [st_dev newBufferWithLength:(bytes + 255) & ~(size_t)255 options:MTLResourceStorageModeShared]; return st_buf[slot].contents; }
double st_run(const char* name, unsigned groups) { @autoreleasepool {
    NSString* n = @(name); id<MTLComputePipelineState> p = st_pipes[n]; NSError* e = nil;
    if (!p) { p = [st_dev newComputePipelineStateWithFunction:[st_lib newFunctionWithName:n] error:&e]; if (!p) { fprintf(stderr, "%s: %s\n", name, e.localizedDescription.UTF8String); return -1; } st_pipes[n] = p; }
    id<MTLCommandBuffer> cb = [st_queue commandBuffer]; id<MTLComputeCommandEncoder> c = [cb computeCommandEncoder];
    for (int i = 0; i < 31; i++) if (st_buf[i]) [c setBuffer:st_buf[i] offset:0 atIndex:i];
    [c setComputePipelineState:p]; [c dispatchThreadgroups:MTLSizeMake(groups, 1, 1) threadsPerThreadgroup:MTLSizeMake(32, 1, 1)];
    [c endEncoding]; [cb commit]; [cb waitUntilCompleted];
    if (cb.error) { fprintf(stderr, "%s: %s\n", name, cb.error.localizedDescription.UTF8String); return -1; }
    return cb.GPUEndTime - cb.GPUStartTime; } }
