// The Neural Engine for batches that the processor's cores make (cores.rs): planes of `views` boards each, in memory that no graphics chip knows of. Whoever asks
// waits for the answer, off the core.
#import <Foundation/Foundation.h>
#import <CoreML/CoreML.h>
#import <CoreVideo/CoreVideo.h>
#include <stdio.h>

#define PLACES_MOST 32

@interface Rows : NSObject {
@public
    NSMutableArray<MLModel*>* models;             // a map each
    int places;
    CVPixelBufferRef x[PLACES_MOST], y[PLACES_MOST];
    id<MLFeatureProvider> in[PLACES_MOST];
    MLPredictionOptions* o[PLACES_MOST];
}
@end
@implementation Rows
@end
static CVPixelBufferRef plane(int w, int h) {
    CVPixelBufferRef b = NULL;
    NSDictionary* o = @{(id)kCVPixelBufferIOSurfacePropertiesKey : @{}};
    if (CVPixelBufferCreate(NULL, w, h, kCVPixelFormatType_OneComponent16Half, (__bridge CFDictionaryRef)o, &b)) return NULL;
    CVPixelBufferLockBaseAddress(b, 0);
    return b;
}
// `paths`: a compiled model for each map, with one input `x` (views x in) and one output `out` (views x out) in half floats. NULL when something is not to be had; the reason is on stderr.
void* gm_rows(const char** paths, int maps, int in, int out, int views, int places) {
    @autoreleasepool {
        Rows* a = [Rows new];
        a->places = places < PLACES_MOST ? places : PLACES_MOST;
        a->models = [NSMutableArray new];
        MLModelConfiguration* c = [MLModelConfiguration new];
        c.computeUnits = MLComputeUnitsCPUAndNeuralEngine;
        NSError* e = nil;
        for (int k = 0; k < maps; k++) {
            MLModel* m = [MLModel modelWithContentsOfURL:[NSURL fileURLWithPath:@(paths[k])] configuration:c error:&e];
            if (!m) {
                fprintf(stderr, "neural engine: %s: %s\n", paths[k], e.description.UTF8String);
                return NULL;
            }
            [a->models addObject:m];
        }
        for (int i = 0; i < a->places; i++) {
            a->x[i] = plane(in, views);
            a->y[i] = plane(out, views);
            if (!a->x[i] || !a->y[i]) {
                fprintf(stderr, "neural engine: no memory for its boards\n");
                return NULL;
            }
            MLMultiArray* x = [[MLMultiArray alloc] initWithPixelBuffer:a->x[i] shape:@[ @(views), @(in) ]];
            MLMultiArray* y = [[MLMultiArray alloc] initWithPixelBuffer:a->y[i] shape:@[ @(views), @(out) ]];
            a->in[i] = [[MLDictionaryFeatureProvider alloc] initWithDictionary:@{@"x" : x} error:&e];
            a->o[i] = [MLPredictionOptions new];
            a->o[i].outputBackings = @{@"out" : y};
        }
        // (the first run of a model takes long)
        for (int k = 0; k < maps; k++)
            for (int i = 0; i < a->places; i++)
                if (![a->models[k] predictionFromFeatures:a->in[i] options:a->o[i] error:&e]) {
                    fprintf(stderr, "neural engine: %s: %s\n", paths[k], e.description.UTF8String);
                    return NULL;
                }
        return (__bridge_retained void*)a;
    }
}
void gm_rows_close(void* q) { Rows* a = (__bridge_transfer Rows*)q; a = nil; }
// a place's memory, in or out, and the half floats from one board to the next there
void* gm_rows_ptr(void* q, int place, int side) { Rows* a = (__bridge Rows*)q; return CVPixelBufferGetBaseAddress(side ? a->y[place] : a->x[place]); }
int gm_rows_row(void* q, int side) { Rows* a = (__bridge Rows*)q; return (int)(CVPixelBufferGetBytesPerRow(side ? a->y[0] : a->x[0]) / 2); }
// The network of map `map` reads place `place`. 0: it could not.
int gm_rows_run(void* q, int map, int place) {
    Rows* a = (__bridge Rows*)q;
    @autoreleasepool {
        NSError* e = nil;
        if ([a->models[map] predictionFromFeatures:a->in[place] options:a->o[place] error:&e]) return 1;
        fprintf(stderr, "neural engine: %s\n", e.description.UTF8String);
        return 0;
    }
}
