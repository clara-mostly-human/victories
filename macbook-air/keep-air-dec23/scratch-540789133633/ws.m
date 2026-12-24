#import <Metal/Metal.h>
int main(void){@autoreleasepool{id<MTLDevice> d=MTLCreateSystemDefaultDevice();printf("%s recommendedMaxWorkingSetSize %llu maxBufferLength %llu\n",d.name.UTF8String,d.recommendedMaxWorkingSetSize,(unsigned long long)d.maxBufferLength);}}
