// The parts of Core ML that nine.m uses, for reading it without a Mac (`check.sh`).
#pragma once
#import <Foundation/Foundation.h>
#import <CoreVideo/CoreVideo.h>

typedef enum { MLComputeUnitsCPUAndNeuralEngine = 3 } MLComputeUnits;
@protocol MLFeatureProvider
@end
@interface MLModelConfiguration : NSObject
@property MLComputeUnits computeUnits;
@end
@interface MLPredictionOptions : NSObject
@property(copy) NSDictionary* outputBackings;
@end
@interface MLModel : NSObject
+ (instancetype)modelWithContentsOfURL:(NSURL*)url configuration:(MLModelConfiguration*)c error:(NSError**)e;
- (id<MLFeatureProvider>)predictionFromFeatures:(id<MLFeatureProvider>)in options:(MLPredictionOptions*)o error:(NSError**)e;
@end
@interface MLMultiArray : NSObject
- (instancetype)initWithPixelBuffer:(CVPixelBufferRef)b shape:(NSArray<NSNumber*>*)shape;
@end
@interface MLDictionaryFeatureProvider : NSObject <MLFeatureProvider>
- (instancetype)initWithDictionary:(NSDictionary*)d error:(NSError**)e;
@end
