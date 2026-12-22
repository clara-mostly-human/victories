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
@property(readonly) T lastObject;
- (void)addObject:(T)o;
- (void)removeObjectAtIndex:(NSUInteger)i;
- (void)removeAllObjects;
- (T)objectAtIndexedSubscript:(NSUInteger)i;
- (NSUInteger)countByEnumeratingWithState:(NSFastEnumerationState*)s objects:(id __unsafe_unretained[])b count:(NSUInteger)n;
@end
#define CLOCK_UPTIME_RAW 8
#ifndef __APPLE__
uint64_t clock_gettime_nsec_np(int c);
#endif
// (for the thread that writes hand-overs down)
#include <pthread.h>
@protocol OS_dispatch_semaphore
@end
typedef id<OS_dispatch_semaphore> dispatch_semaphore_t;
#define DISPATCH_TIME_FOREVER (~0ull)
#define DISPATCH_TIME_NOW 0ull
#define NSEC_PER_SEC 1000000000ull
uint64_t dispatch_time(uint64_t from, int64_t ns);
dispatch_semaphore_t dispatch_semaphore_create(long v);
long dispatch_semaphore_wait(dispatch_semaphore_t s, uint64_t until);
long dispatch_semaphore_signal(dispatch_semaphore_t s);
#ifndef __APPLE__
enum { QOS_CLASS_USER_INITIATED = 0x19 };
int pthread_setname_np(const char* name);
int pthread_set_qos_class_self_np(unsigned c, int r);
#endif
