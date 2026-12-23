// The parts of Core Video that nine.m uses, for reading it without a Mac (`check.sh`).
#pragma once
#import <Foundation/Foundation.h>

typedef struct __CVBuffer* CVPixelBufferRef;
typedef const struct __CFString* CFStringRef;
typedef const struct __CFDictionary* CFDictionaryRef;
extern const CFStringRef kCVPixelBufferIOSurfacePropertiesKey;
enum { kCVPixelFormatType_OneComponent16Half = 'L00h' };
int CVPixelBufferCreate(void* a, size_t w, size_t h, uint32_t format, CFDictionaryRef o, CVPixelBufferRef* b);
int CVPixelBufferLockBaseAddress(CVPixelBufferRef b, uint64_t flags);
size_t CVPixelBufferGetBytesPerRow(CVPixelBufferRef b);
size_t CVPixelBufferGetHeight(CVPixelBufferRef b);
void* CVPixelBufferGetBaseAddress(CVPixelBufferRef b);
