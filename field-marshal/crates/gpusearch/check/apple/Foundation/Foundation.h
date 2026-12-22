// As much of Apple's headers as shim.m uses, so that clang can read it where there is no Mac.
#pragma once
#define nil ((id)0)
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class)) @interface NSObject
+ (instancetype)new;
@end
@interface NSString : NSObject
+ (instancetype)stringWithUTF8String:(const char*)s;
@property(readonly) const char* UTF8String;
@end
@interface NSObject (Words)
@property(readonly, copy) NSString* description;
@end
@interface NSError : NSObject
@end
typedef struct { unsigned long state; id __unsafe_unretained* itemsPtr; unsigned long* mutationsPtr; unsigned long extra[5]; } NSFastEnumerationState;
@interface NSMutableArray<T> : NSObject
@property(readonly) NSUInteger count;
- (void)addObject:(T)o;
- (void)removeObjectAtIndex:(NSUInteger)i;
- (void)removeAllObjects;
- (T)objectAtIndexedSubscript:(NSUInteger)i;
- (NSUInteger)countByEnumeratingWithState:(NSFastEnumerationState*)s objects:(id __unsafe_unretained[])b count:(NSUInteger)n;
@end
#define CLOCK_UPTIME_RAW 8
uint64_t clock_gettime_nsec_np(int c);
