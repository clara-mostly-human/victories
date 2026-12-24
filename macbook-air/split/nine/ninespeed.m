// ninespeed SECONDS THREADS MODEL...: boards a second of compiled models with one input `x` and one output `out`, in half floats, through memory of Core Video, as nine.m does it.
// Every model in turn, two rounds, the second the other way round.
#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>
#include <pthread.h>
#include <stdatomic.h>
#define PER 4
typedef struct { MLModel* m; NSMutableArray* in; NSMutableArray* o; int views; } M;
static _Atomic int stop; static _Atomic uint64_t runs, ns; static M* cur; static double worst;
static CVPixelBufferRef plane(int w, int h) { CVPixelBufferRef b = NULL; CVPixelBufferCreate(NULL, w, h, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)@{(id)kCVPixelBufferIOSurfacePropertiesKey : @{}}, &b); return b; }
static void* serve(void* p) {
    long t = (long)p; pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    for (int i = 0; !atomic_load(&stop); i++) @autoreleasepool {
        NSError* e = nil; int k = (int)((t * 2 + (i & 1)) % PER); uint64_t a = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        if (![cur->m predictionFromFeatures:cur->in[k] options:cur->o[k] error:&e]) { fprintf(stderr, "%s\n", e.description.UTF8String); exit(1); }
        atomic_fetch_add(&ns, clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - a); atomic_fetch_add(&runs, 1);
    }
    return NULL;
}
int main(int n, char** v) { @autoreleasepool {
    double secs = atof(v[1]); int th = atoi(v[2]); int c = n - 3; M* ms = calloc(c, sizeof(M)); srandom(1);
    for (int i = 0; i < c; i++) {
        NSError* e = nil; MLModelConfiguration* g = [MLModelConfiguration new]; g.computeUnits = MLComputeUnitsCPUAndNeuralEngine;
        ms[i].m = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:@(v[i + 3])] configuration:g error:&e];
        if (!ms[i].m) { fprintf(stderr, "%s: %s\n", v[i + 3], e.description.UTF8String); return 1; }
        NSArray* si = ms[i].m.modelDescription.inputDescriptionsByName[@"x"].multiArrayConstraint.shape; NSArray* so = ms[i].m.modelDescription.outputDescriptionsByName[@"out"].multiArrayConstraint.shape;
        int four = si.count == 4, views = four ? [si[2] intValue] * [si[3] intValue] : [si[0] intValue], in = [si[1] intValue], out = [so[1] intValue]; ms[i].views = views; ms[i].in = [NSMutableArray new]; ms[i].o = [NSMutableArray new];
        for (int k = 0; k < PER; k++) {
            CVPixelBufferRef x = four ? plane([si[3] intValue], in * [si[2] intValue]) : plane(in, views), y = four ? plane([so[3] intValue], out * [so[2] intValue]) : plane(out, views);
            CVPixelBufferLockBaseAddress(x, 0); size_t row = CVPixelBufferGetBytesPerRow(x) / 2; _Float16* f = CVPixelBufferGetBaseAddress(x);
            int hh = (int)CVPixelBufferGetHeight(x), ww = (int)CVPixelBufferGetWidth(x);
            for (int b = 0; b < hh; b++) for (int j = 0; j < ww; j++) f[b * row + j] = (random() % 8 == 0) ? (_Float16)(1 + random() % 3) * 0.5f : 0;
            CVPixelBufferUnlockBaseAddress(x, 0);
            MLMultiArray* xa = [[MLMultiArray alloc] initWithPixelBuffer:x shape:si]; MLMultiArray* ya = [[MLMultiArray alloc] initWithPixelBuffer:y shape:so];
            [ms[i].in addObject:[[MLDictionaryFeatureProvider alloc] initWithDictionary:@{@"x" : xa} error:&e]]; MLPredictionOptions* o = [MLPredictionOptions new]; o.outputBackings = @{@"out" : ya}; [ms[i].o addObject:o];
        }
        for (int k = 0; k < 8; k++) [ms[i].m predictionFromFeatures:ms[i].in[k % PER] options:ms[i].o[k % PER] error:&e];
    }
    for (int r = 0; r < 2; r++) for (int q = 0; q < c; q++) {
        int i = r ? c - 1 - q : q; cur = &ms[i]; atomic_store(&stop, 0); atomic_store(&runs, 0); atomic_store(&ns, 0); pthread_t t[8]; uint64_t a = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        for (long k = 0; k < th; k++) pthread_create(&t[k], NULL, serve, (void*)k);
        usleep(secs * 1e6); atomic_store(&stop, 1); for (int k = 0; k < th; k++) pthread_join(t[k], NULL);
        double s = (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - a) * 1e-9;
        printf("round %d %-44s %6.2f million boards a second, %4.0f us a call, %d boards each\n", r, strrchr(v[i + 3], '/') + 1, runs * ms[i].views / s * 1e-6, ns * 1e-3 / runs, ms[i].views);
    }
} return 0; }
